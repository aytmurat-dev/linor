import { errorText } from "@linor/ui-kit";
import { fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { beforeEach, expect, test, vi } from "vitest";
import type { PcUpdate, UpdateStatus } from "../api";
import { useStore } from "../store";
import { pcUpdate, updateStatus } from "../testing";
import { UpdateTab } from "./UpdateTab";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));
vi.mock("@tauri-apps/plugin-dialog", () => ({
  open: vi.fn(() => Promise.resolve("C:\\new.lnrpkg")),
  save: vi.fn(),
}));
const { invoke } = await import("@tauri-apps/api/core");

let status: UpdateStatus;
let loading: () => Promise<unknown>;

beforeEach(() => {
  loading = () => Promise.resolve();
  useStore.setState({ rooms: [{ room_id: "r1", name: "9-xona", active: 1, classes: [], online: 0, busy: null }], notice: null });
  vi.mocked(invoke).mockReset().mockImplementation((command) => {
    if (command === "update_status") return Promise.resolve(status);
    return command === "update_load_package" ? loading() : Promise.resolve();
  });
});

const button = (name: string) => screen.getByRole("button", { name });
async function show(over: Partial<UpdateStatus>) {
  status = updateStatus(over);
  render(<UpdateTab />);
  await screen.findByRole("button", { name: "Hammasiga" });
}

test("one computer is tried before the others", async () => {
  await show({ pcs: [pcUpdate(), pcUpdate({ agent_pk: "a2", pc_name: "PC-02", state: "offline" })] });
  expect(screen.getByText("Paket versiyasi: 0.3.1")).toBeInTheDocument();
  expect(screen.getByText(/12\.0 MB/)).toBeInTheDocument();
  expect(button("Avval bitta kompyuterda sinash")).toBeDisabled();
  expect(button("Hammasiga")).toBeDisabled();
  expect(screen.getByRole("checkbox")).toBeDisabled();
  expect(screen.getByRole("radio", { name: /PC-02/ })).toBeDisabled();
  fireEvent.click(screen.getByRole("radio", { name: /PC-01/ }));
  fireEvent.click(button("Avval bitta kompyuterda sinash"));
  await waitFor(() => expect(invoke).toHaveBeenCalledWith("update_push", { targets: ["a1"] }));
});

test("a tested package goes to all", async () => {
  await show({ tested: true });
  fireEvent.click(button("Hammasiga"));
  expect(invoke).not.toHaveBeenCalledWith("update_push", expect.anything());
  fireEvent.click(within(screen.getByRole("dialog")).getByRole("button", { name: "Hammasiga" }));
  await waitFor(() => expect(invoke).toHaveBeenCalledWith("update_push", { targets: "all" }));
  await waitFor(() => expect(screen.getByRole("checkbox")).toBeEnabled());
  fireEvent.click(screen.getByRole("checkbox"));
  await waitFor(() => expect(invoke).toHaveBeenCalledWith("update_auto_set", { on: true }));
});

test.each<[Partial<PcUpdate>, string]>([
  [{ state: "current" }, "Yangi"],
  [{ state: "outdated" }, "Eskirgan"],
  [{ state: "sending", percent: 40 }, "Yuborilmoqda: 40%"],
  [{ state: "waiting" }, "Xona bo'shashini kutmoqda"],
  [{ state: "offline" }, "Oflayn"],
  [{ state: "rolled_back" }, "Qaytarilgan (nosoz paket)"],
  [{ state: "error", error: "update_no_space" }, "Xato: Kompyuter diskida joy yetarli emas."],
])("state %o", async (pc, text) => {
  await show({ pcs: [pcUpdate(pc)] });
  expect(screen.getByText(text)).toBeInTheDocument();
});

test("a delivery can be stopped", async () => {
  await show({ tested: true, pcs: [pcUpdate({ state: "sending", percent: 40 })] });
  fireEvent.click(button("Yuborishni to'xtatish"));
  await waitFor(() => expect(invoke).toHaveBeenCalledWith("update_stop"));
});

test("an old launcher needs the installer", async () => {
  await show({ pcs: [pcUpdate({ state: "error", error: "update_need_setup" })] });
  expect(screen.getByText(/qayta ishga tushirish kerak/)).toBeInTheDocument();
});

test("a broken package is announced", async () => {
  await show({ rolled_back: true, pcs: [pcUpdate({ state: "rolled_back" })] });
  expect(screen.getByRole("alert")).toHaveTextContent("PC-01 eski versiyaga qaytdi");
  expect(button("Hammasiga")).toBeDisabled();
  const name = "Bu kompyuterlarsiz davom etish";
  fireEvent.click(button(name));
  expect(invoke).not.toHaveBeenCalledWith("update_go_on");
  fireEvent.click(screen.getAllByRole("button", { name }).at(-1)!);
  await waitFor(() => expect(invoke).toHaveBeenCalledWith("update_go_on"));
});

test.each([
  ["update_rule_2", /yangilanish paketi emas/],
  ["update_rule_3", /reliz kaliti/],
  ["update_rule_4", /boshqa dastur/],
  ["update_rule_7", /ro'yxatiga mos emas/],
  ["update_rule_8", /kerakli dasturlardan biri/],
  ["update_rule_9", /hajmi ruxsat etilganidan/],
])("a package refused with %s", async (code, text) => {
  expect(errorText(code)).not.toBe(errorText("internal"));
  await show({ package: null, pcs: [] });
  loading = () => Promise.reject(Object.assign(new Error(), { code, params: {} }));
  fireEvent.click(button("Paketni tanlash"));
  await waitFor(() => expect(useStore.getState().notice?.text).toMatch(text));
  expect(invoke).toHaveBeenCalledWith("update_load_package", { path: "C:\\new.lnrpkg" });
});
