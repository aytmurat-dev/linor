import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { expect, test, vi } from "vitest";
import { useStore } from "../store";
import { status } from "../testing";
import { Wizard } from "./Wizard";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));
vi.mock("@tauri-apps/plugin-dialog", () => ({ save: vi.fn(), open: vi.fn() }));
const { invoke } = await import("@tauri-apps/api/core");
const { open, save } = await import("@tauri-apps/plugin-dialog");

const type = (label: string, value: string) =>
  fireEvent.change(screen.getByLabelText(label), { target: { value } });
const next = () => screen.getByRole("button", { name: "Keyingi" });

test("forms are checked and the backup cannot be skipped", async () => {
  vi.mocked(invoke).mockImplementation((cmd) => {
    if (cmd === "room_list") return Promise.resolve([]);
    if (cmd === "settings_get") return Promise.resolve({ lang: "uz-Latn", my_name: "Ustoz" });
    if (cmd === "app_status") return Promise.resolve({ configured: true });
    return Promise.resolve(undefined);
  });
  render(<Wizard onDone={vi.fn()} />);
  fireEvent.click(screen.getByRole("button", { name: /Yangi tashkilot/ }));
  expect(next()).toBeDisabled();
  type("Tashkilot nomi", "Maktab");
  type("Ismingiz", "Ustoz");
  type("Boshqaruv paroli", "short");
  type("Parolni takrorlang", "short");
  expect(next()).toBeDisabled();
  type("Boshqaruv paroli", "password1");
  expect(screen.getByText("Parollar bir xil emas.")).toBeInTheDocument();
  expect(next()).toBeDisabled();
  type("Parolni takrorlang", "password1");
  expect(next()).toBeEnabled();
  fireEvent.click(next());

  await screen.findByText("Tashkilot kalitining zaxirasi");
  expect(next()).toBeDisabled();
  const saveBackup = screen.getByRole("button", { name: "Zaxira faylini saqlash" });
  // The dialog was cancelled: nothing is saved.
  vi.mocked(save).mockResolvedValueOnce(null);
  fireEvent.click(saveBackup);
  await waitFor(() => expect(save).toHaveBeenCalledTimes(1));
  expect(next()).toBeDisabled();
  vi.mocked(save).mockResolvedValueOnce("E:\\b.lnrkey");
  fireEvent.click(saveBackup);
  await waitFor(() => expect(next()).toBeEnabled());
  expect(invoke).toHaveBeenCalledWith("backup_export", { path: "E:\\b.lnrkey" });
  fireEvent.click(next());
  expect(await screen.findByLabelText("Xona nomi")).toBeInTheDocument();
  expect(next()).toBeDisabled();
});

test("the error of a refused password goes away with its step", async () => {
  vi.mocked(invoke).mockReset();
  vi.mocked(invoke).mockResolvedValue(undefined);
  vi.mocked(invoke).mockRejectedValueOnce({ code: "easy_password", params: {} });
  useStore.setState({ status: null, notice: null, failure: null });
  render(<Wizard onDone={vi.fn()} />);
  fireEvent.click(screen.getByRole("button", { name: /Yangi tashkilot/ }));
  type("Tashkilot nomi", "Maktab");
  type("Ismingiz", "Ustoz");
  type("Boshqaruv paroli", "12345678");
  type("Parolni takrorlang", "12345678");
  fireEvent.click(next());
  await waitFor(() => expect(useStore.getState().notice?.text).toMatch(/juda oson/));
  await waitFor(() => expect(next()).toBeEnabled());
  fireEvent.click(next());
  await screen.findByText("Tashkilot kalitining zaxirasi");
  expect(useStore.getState()).toMatchObject({ notice: null, failure: null });
});

test("joining with a permit goes on after a restart", async () => {
  vi.mocked(invoke).mockReset();
  vi.mocked(invoke).mockResolvedValue(undefined);
  useStore.setState({ status: status({ configured: false, access: "none" }) });
  const done = vi.fn();
  const first = render(<Wizard onDone={done} />);
  fireEvent.click(screen.getByRole("button", { name: /Ruxsatnoma bilan/ }));
  type("Ismingiz", "Karim");
  vi.mocked(save).mockResolvedValueOnce("E:\\Karim.lnrteacher");
  fireEvent.click(screen.getByRole("button", { name: "So'rov faylini saqlash" }));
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
  fireEvent.click(screen.getByRole("button", { name: /Zaxiradan tiklash/ }));
  vi.mocked(open).mockResolvedValueOnce("E:\\b.lnrkey");
  fireEvent.click(screen.getByRole("button", { name: "Faylni tanlash" }));
  await screen.findByDisplayValue("E:\\b.lnrkey");
  type("Boshqaruv paroli", "password1");
  type("Ismingiz", "Ustoz");
  fireEvent.click(screen.getByRole("button", { name: "Zaxiradan tiklash" }));
  fireEvent.click(await screen.findByRole("button", { name: /yo'qolgan/ }));
  await waitFor(() => expect(done).toHaveBeenCalled());
  expect(invoke).toHaveBeenCalledWith("permit_revoke", { serial: "p1" });
});
