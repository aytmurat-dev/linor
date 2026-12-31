import { fireEvent, render, screen } from "@testing-library/react";
import { beforeEach, expect, test, vi } from "vitest";
import type { OrgKeyInfo } from "../api";
import { useStore } from "../store";
import { status } from "../testing";
import { BackupTab } from "./BackupTab";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));
vi.mock("@tauri-apps/plugin-dialog", () => ({ open: vi.fn(), save: vi.fn() }));
const { invoke } = await import("@tauri-apps/api/core");
const { open, save } = await import("@tauri-apps/plugin-dialog");

let info: OrgKeyInfo;
const key = (over: Partial<OrgKeyInfo> = {}): OrgKeyInfo => ({
  recovery: false,
  recovery_ms: null,
  left: [],
  backup: { saved_ms: null, policies: 0, permits: 0, changed: true },
  ...over,
});
let refusal: string | null;
beforeEach(() => {
  refusal = null;
  vi.mocked(invoke)
    .mockReset()
    .mockImplementation((name) => {
      if (name === "org_key_info") return Promise.resolve(info);
      if (refusal !== null && /recovery_create|org_rotate/.test(name))
        return Promise.reject(Object.assign(new Error(), { code: refusal, params: {} }));
      return Promise.resolve(null);
    });
});

const type = (label: string, value: string) =>
  fireEvent.change(screen.getByLabelText(label), { target: { value } });
const press = (name: string) => fireEvent.click(screen.getByRole("button", { name }));

test("the recovery key is made with a password of its own", async () => {
  info = key();
  render(<BackupTab />);
  fireEvent.click(await screen.findByRole("button", { name: "Tiklash kalitini yaratish" }));
  type("Tiklash kalitining paroli", "tiklash-kaliti-7");
  expect(screen.getByRole("button", { name: "Kalitni saqlash" })).toBeDisabled();
  type("Parolni takrorlang", "tiklash-kaliti-7");
  // Nothing happens when no file is chosen.
  vi.mocked(save).mockResolvedValueOnce(null).mockResolvedValue("E:/r.lnrrecovery");
  press("Kalitni saqlash");
  expect(await screen.findByRole("button", { name: "Kalitni saqlash" })).toBeEnabled();
  refusal = "same_password";
  press("Kalitni saqlash");
  expect(await screen.findByText(/boshqa parol/)).toBeVisible();
  refusal = null;
  info = key({ recovery: true });
  press("Kalitni saqlash");
  await screen.findByRole("button", { name: "Kalitni almashtirish" });
  expect(invoke).toHaveBeenCalledWith("recovery_create", {
    path: "E:/r.lnrrecovery",
    password: "tiklash-kaliti-7",
  });
});

test("the key is replaced, and the computers that have not heard of it are named", async () => {
  info = key({ recovery: true });
  vi.mocked(open).mockResolvedValue("E:/r.lnrrecovery");
  render(<BackupTab />);
  fireEvent.click(await screen.findByRole("button", { name: "Kalitni almashtirish" }));
  type("Tiklash kalitining paroli", "tiklash-kaliti-7");
  type("Yangi boshqaruv paroli", "behi-shaftoli-3");
  type("Yangi parolni takrorlang", "behi-shaftoli-3");
  info = key({ recovery: true, left: ["PC-01", "PC-02"] });
  press("Faylni tanlab almashtirish");
  expect(await screen.findByRole("status")).toHaveTextContent("PC-01, PC-02");
  expect(invoke).toHaveBeenCalledWith("org_rotate", {
    path: "E:/r.lnrrecovery",
    recoveryPassword: "tiklash-kaliti-7",
    password: "behi-shaftoli-3",
  });
  expect(screen.queryByRole("dialog")).toBeNull();
});

test("the state of the backup is told", async () => {
  const saved_ms = Date.now() - 3 * 86_400_000;
  info = key();
  const { unmount } = render(<BackupTab />);
  expect(await screen.findByText("Zaxira hali yo'q")).toBeInTheDocument();
  unmount();
  useStore.setState({ status: status({ backup_stale: true }) });
  info = key({ backup: { saved_ms, policies: 2, permits: 0, changed: true } });
  const second = render(<BackupTab />);
  expect(await screen.findByText("Zaxira 3 kunlik")).toBeInTheDocument();
  expect(screen.getByText(/2 ta xona qoidasi\. Yangisini saqlang/)).toBeInTheDocument();
  second.unmount();
  useStore.setState({ status: status() });
  render(<BackupTab />);
  expect(await screen.findByText("Zaxira yangi")).toBeInTheDocument();
});
