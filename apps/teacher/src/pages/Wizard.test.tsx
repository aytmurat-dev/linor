import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { expect, test, vi } from "vitest";
import { Wizard } from "./Wizard";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));
vi.mock("@tauri-apps/plugin-dialog", () => ({ save: vi.fn(), open: vi.fn() }));
const { invoke } = await import("@tauri-apps/api/core");
const { save } = await import("@tauri-apps/plugin-dialog");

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
