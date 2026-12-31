import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { expect, test, vi } from "vitest";
import { useStore } from "../store";
import { status } from "../testing";
import { Wizard } from "./Wizard";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));
vi.mock("@tauri-apps/api/webview", () => ({
  getCurrentWebview: () => ({ onDragDropEvent: () => Promise.resolve(() => undefined) }),
}));
vi.mock("@tauri-apps/plugin-dialog", () => ({ save: vi.fn(), open: vi.fn() }));
const { invoke } = await import("@tauri-apps/api/core");
const { open, save } = await import("@tauri-apps/plugin-dialog");

const type = (label: string, value: string) =>
  fireEvent.change(screen.getByLabelText(label), { target: { value } });
const next = () => screen.getByRole("button", { name: "Davom etish" });

test("forms are checked and the backup cannot be skipped", async () => {
  vi.mocked(invoke).mockImplementation((cmd) => {
    if (cmd === "room_create") return Promise.resolve("id");
    if (cmd === "room_list") return Promise.resolve([]);
    if (cmd === "settings_get") return Promise.resolve({ lang: "uz-Latn", my_name: "Ustoz" });
    if (cmd === "app_status") return Promise.resolve({ configured: true });
    return Promise.resolve(undefined);
  });
  const done = vi.fn();
  render(<Wizard onDone={done} />);
  fireEvent.click(screen.getByRole("button", { name: /Men administratorman/ }));
  expect(next()).toBeDisabled();
  type("Tashkilot nomi", "Maktab");
  type("Ismingiz", "Ustoz");
  type("Boshqaruv paroli", "short");
  type("Parolni takrorlang", "short");
  expect(screen.getByText("Parol kamida 8 belgi bo'lishi kerak.")).toBeInTheDocument();
  expect(next()).toBeDisabled();
  type("Boshqaruv paroli", "password1");
  expect(screen.getByText("Parollar bir xil emas.")).toBeInTheDocument();
  expect(next()).toBeDisabled();
  type("Parolni takrorlang", "password1");
  expect(next()).toBeEnabled();
  fireEvent.click(next());

  await screen.findByText("Kalitni flesh-diskka saqlang");
  expect(next()).toBeDisabled();
  const saveBackup = screen.getByRole("button", { name: "Faylni saqlash" });
  // The dialog was cancelled: nothing is saved.
  vi.mocked(save).mockResolvedValueOnce(null);
  fireEvent.click(saveBackup);
  await waitFor(() => expect(save).toHaveBeenCalledTimes(1));
  expect(next()).toBeDisabled();
  vi.mocked(save).mockResolvedValueOnce("E:\\b.lnrkey");
  fireEvent.click(saveBackup);
  await waitFor(() => expect(next()).toBeEnabled());
  expect(invoke).toHaveBeenCalledWith("backup_export", { path: "E:\\b.lnrkey" });
  expect(screen.getByText("E:\\b.lnrkey")).toBeInTheDocument();
  fireEvent.click(next());
  type("Xona nomi", " 9-xona ");
  expect(screen.queryByRole("button", { name: "Orqaga" })).toBeNull();
  fireEvent.click(screen.getByRole("button", { name: "Xona yaratish" }));
  // The package is the last step, and nobody has to save it now.
  expect(await screen.findByText("O'quvchi kompyuterlarini ulang")).toBeInTheDocument();
  expect(screen.getByRole("img", { name: "4-qadam, jami 4" })).toBeInTheDocument();
  vi.mocked(save).mockResolvedValueOnce("E:\\9.lnrroom");
  fireEvent.click(screen.getByRole("button", { name: /\.lnrroom$/ }));
  await waitFor(() => expect(invoke).toHaveBeenCalledWith("room_export", { roomId: "id", path: "E:\\9.lnrroom" }));
  fireEvent.click(screen.getByRole("button", { name: "Tayyor" }));
  expect(done).toHaveBeenCalled();
});

test("the error of a refused password goes away with its step", async () => {
  vi.mocked(invoke).mockReset();
  vi.mocked(invoke).mockResolvedValue(undefined);
  vi.mocked(invoke).mockRejectedValueOnce({ code: "easy_password", params: {} });
  useStore.setState({ status: null, notice: null, failure: null });
  render(<Wizard onDone={vi.fn()} />);
  fireEvent.click(screen.getByRole("button", { name: /Men administratorman/ }));
  type("Tashkilot nomi", "Maktab");
  type("Ismingiz", "Ustoz");
  type("Boshqaruv paroli", "12345678");
  type("Parolni takrorlang", "12345678");
  fireEvent.click(next());
  await waitFor(() => expect(useStore.getState().notice?.text).toMatch(/juda oson/));
  await waitFor(() => expect(next()).toBeEnabled());
  fireEvent.click(next());
  await screen.findByText("Kalitni flesh-diskka saqlang");
  // The step is cleaned up a moment after the next one is drawn.
  await waitFor(() => expect(useStore.getState()).toMatchObject({ notice: null, failure: null }));
});

test("joining with a permit goes on after a restart", async () => {
  vi.mocked(invoke).mockReset();
  vi.mocked(invoke).mockResolvedValue(undefined);
  useStore.setState({ status: status({ configured: false, access: "none" }) });
  const done = vi.fn();
  const first = render(<Wizard onDone={done} />);
  fireEvent.click(screen.getByRole("button", { name: /Men o'qituvchiman/ }));
  type("Ismingiz", "Karim");
  vi.mocked(save).mockResolvedValueOnce("E:\\Karim.lnrteacher");
  fireEvent.click(screen.getByRole("button", { name: "Faylni saqlash" }));
  expect(await screen.findByText("0a1b2c3d")).toBeInTheDocument();
  expect(invoke).toHaveBeenCalledWith("permit_ask", { name: "Karim", path: "E:\\Karim.lnrteacher" });
  first.unmount();

  useStore.setState({ status: status({ configured: false, access: "none", joining: true }) });
  render(<Wizard onDone={done} />);
  const load = screen.getByRole("button", { name: "Ruxsatnomani yuklash" });
  vi.mocked(open).mockResolvedValueOnce(null);
  fireEvent.click(load);
  await waitFor(() => expect(load).toBeEnabled());
  expect(done).not.toHaveBeenCalled();
  vi.mocked(open).mockResolvedValueOnce("E:\\k.lnrpermit");
  fireEvent.click(load);
  await waitFor(() => expect(done).toHaveBeenCalled());
  expect(invoke).toHaveBeenCalledWith("permit_join", { path: "E:\\k.lnrpermit" });
});

test("a restored organization forgets the lost computer", async () => {
  useStore.setState({ status: status({ configured: false, access: "none" }) });
  vi.mocked(invoke).mockReset();
  vi.mocked(invoke).mockImplementation((cmd) => Promise.resolve(cmd === "org_restore" ? "p1" : undefined));
  const done = vi.fn();
  render(<Wizard onDone={done} />);
  fireEvent.click(screen.getByRole("button", { name: /Zaxiram bor/ }));
  vi.mocked(open).mockResolvedValueOnce("E:\\b.lnrkey");
  fireEvent.click(screen.getByRole("button", { name: "Faylni tanlash" }));
  await screen.findByText("E:\\b.lnrkey");
  type("Boshqaruv paroli", "password1");
  type("Ismingiz", "Ustoz");
  // A wrong password is told at its own field.
  const works = vi.mocked(invoke).getMockImplementation()!;
  vi.mocked(invoke).mockImplementation((cmd) =>
    cmd === "org_restore" ? Promise.reject({ code: "wrong_password", params: {} }) : Promise.resolve(undefined),
  );
  fireEvent.click(screen.getByRole("button", { name: "Tiklash" }));
  expect(await screen.findByText(/^Parol noto'g'ri\. Zaxira saqlangan/)).toBeInTheDocument();
  vi.mocked(invoke).mockImplementation(works);
  fireEvent.click(screen.getByRole("button", { name: "Tiklash" }));
  fireEvent.click(await screen.findByRole("button", { name: "Ha, yo'qolgan" }));
  await waitFor(() => expect(done).toHaveBeenCalled());
  expect(invoke).toHaveBeenCalledWith("permit_revoke", { serial: "p1" });
});

test("the language is chosen before anything else", async () => {
  vi.mocked(invoke).mockReset().mockResolvedValue(undefined);
  useStore.setState({ status: status({ configured: false, access: "none" }), refresh: () => Promise.resolve() });
  render(<Wizard onDone={vi.fn()} />);
  type("Til", "ru");
  await waitFor(() =>
    expect(invoke).toHaveBeenCalledWith("settings_set", expect.objectContaining({ lang: "ru" })),
  );
});
