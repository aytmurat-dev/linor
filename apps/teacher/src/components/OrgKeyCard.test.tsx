import { fireEvent, render, screen } from "@testing-library/react";
import { beforeEach, expect, test, vi } from "vitest";
import type { OrgKeyInfo } from "../api";
import { OrgKeyCard } from "./OrgKeyCard";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));
vi.mock("@tauri-apps/plugin-dialog", () => ({ open: vi.fn(), save: vi.fn() }));
const { invoke } = await import("@tauri-apps/api/core");
const { open, save } = await import("@tauri-apps/plugin-dialog");

let info: OrgKeyInfo;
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
  info = { recovery: false, left: [] };
  render(<OrgKeyCard />);
  fireEvent.click(await screen.findByRole("button", { name: "Tiklash kalitini yaratish" }));
  type("Tiklash kalitining paroli", "tiklash-kaliti-7");
  expect(screen.getByRole("button", { name: "Saqlash" })).toBeDisabled();
  type("Parolni takrorlang", "tiklash-kaliti-7");
  // Nothing happens when no file is chosen.
  vi.mocked(save).mockResolvedValueOnce(null).mockResolvedValue("E:/r.lnrrecovery");
  press("Saqlash");
  expect(await screen.findByRole("button", { name: "Saqlash" })).toBeEnabled();
  refusal = "same_password";
  press("Saqlash");
  expect(await screen.findByText(/boshqa parol/)).toBeVisible();
  refusal = null;
  info = { recovery: true, left: [] };
  press("Saqlash");
  await screen.findByRole("button", { name: "Tashkilot kalitini almashtirish" });
  expect(invoke).toHaveBeenCalledWith("recovery_create", {
    path: "E:/r.lnrrecovery",
    password: "tiklash-kaliti-7",
  });
});

test("the key is replaced, and the computers that have not heard of it are named", async () => {
  info = { recovery: true, left: [] };
  vi.mocked(open).mockResolvedValue("E:/r.lnrrecovery");
  render(<OrgKeyCard />);
  fireEvent.click(await screen.findByRole("button", { name: "Tashkilot kalitini almashtirish" }));
  type("Tiklash kalitining paroli", "tiklash-kaliti-7");
  type("Boshqaruv bo'limining yangi paroli", "behi-shaftoli-3");
  type("Parolni takrorlang", "behi-shaftoli-3");
  info = { recovery: true, left: ["PC-01", "PC-02"] };
  press("Faylni tanlash va almashtirish");
  expect(await screen.findByRole("status")).toHaveTextContent("PC-01, PC-02");
  expect(invoke).toHaveBeenCalledWith("org_rotate", {
    path: "E:/r.lnrrecovery",
    recoveryPassword: "tiklash-kaliti-7",
    password: "behi-shaftoli-3",
  });
  expect(screen.queryByRole("dialog")).toBeNull();
});
