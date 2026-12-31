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
let drop: (paths: string[]) => void = () => undefined;
vi.mock("@tauri-apps/api/webview", () => ({
  getCurrentWebview: () => ({
    onDragDropEvent: (f: (event: object) => void) => {
      drop = (paths) => f({ payload: { type: "drop", paths } });
      return Promise.resolve(() => undefined);
    },
  }),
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
  await screen.findByRole("heading", { name: "Yangilash" });
}
const other = (over: Partial<PcUpdate>) => pcUpdate({ agent_pk: "a2", pc_name: "PC-02", ...over });

test("one computer is tried before the others", async () => {
  await show({ pcs: [pcUpdate(), other({ state: "offline" })] });
  expect(screen.getByText(/Linor 0\.3\.1, 12 MB/)).toBeInTheDocument();
  expect(button("Avval bitta kompyuterda sinash")).toBeDisabled();
  expect(button("Hammasiga yuborish")).toBeDisabled();
  expect(screen.getByRole("checkbox")).toBeDisabled();
  expect(screen.getByRole("radio", { name: /PC-02/ })).toBeDisabled();
  fireEvent.click(screen.getByRole("radio", { name: /PC-01/ }));
  fireEvent.click(button("PC-01 da sinash"));
  await waitFor(() => expect(invoke).toHaveBeenCalledWith("update_push", { targets: ["a1"] }));
});

test("the trial goes on for some minutes", async () => {
  await show({ proving: { pc_name: "PC-01", for_s: 125, left_s: 170 }, pcs: [pcUpdate({ state: "current" }), other({})] });
  expect(screen.getByText(/PC-01 yangilandi va 2 daqiqadan beri onlayn\. Yana 3 daqiqa/)).toBeInTheDocument();
  expect(screen.getByText("Yangi, sinovda")).toBeInTheDocument();
  expect(screen.queryByRole("radio")).toBeNull();
  expect(button("Hammasiga yuborish")).toBeDisabled();
});

test("a tested package goes to all", async () => {
  await show({ tested: true });
  fireEvent.click(button("Hammasiga yuborish"));
  expect(invoke).not.toHaveBeenCalledWith("update_push", expect.anything());
  fireEvent.click(within(screen.getByRole("dialog")).getByRole("button", { name: "Hammasiga yuborish" }));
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
  [{ state: "offline", online: false }, "O'chiq"],
  [{ state: "rolled_back" }, "0.2.0 ga qaytdi"],
  [{ state: "error", error: "update_no_space" }, "Xato: Kompyuter diskida joy yetarli emas."],
  // An old launcher.
  [{ state: "error", error: "update_need_setup" }, "O'rnatuvchini qayta ishga tushirish kerak"],
])("state %o", async (pc, text) => {
  await show({ pcs: [pcUpdate(pc)] });
  expect(within(screen.getAllByRole("row")[1]!).getByText(text)).toBeInTheDocument();
});

test("a delivery is shown as one picture and can be stopped", async () => {
  await show({ tested: true, pcs: [pcUpdate({ state: "sending", percent: 40 }), other({ state: "current", version: "0.3.1" })] });
  expect(screen.getByRole("heading", { name: "Yuborilmoqda: 1 / 2" })).toBeInTheDocument();
  expect(screen.getByRole("progressbar")).toHaveAttribute("value", "40");
  fireEvent.click(button("Yuborishni to'xtatish"));
  await waitFor(() => expect(invoke).toHaveBeenCalledWith("update_stop"));
});

test("all computers are new, and those that are off are named", async () => {
  await show({ tested: true, auto: true, pcs: [pcUpdate({ state: "current" }), other({ state: "offline" })] });
  expect(screen.getByRole("heading", { name: "Hammasi yangilandi" })).toBeInTheDocument();
  expect(screen.getByText(/yoqilganda paketni o'zi oladi: PC-02/)).toBeInTheDocument();
});

test("a broken package is announced", async () => {
  await show({ rolled_back: true, pcs: [pcUpdate({ state: "rolled_back" })] });
  expect(screen.getByRole("heading", { name: "Tarqatish to'xtatildi" })).toBeInTheDocument();
  expect(screen.getByText(/eski versiyaga qaytdi: PC-01/)).toBeInTheDocument();
  fireEvent.click(button("Shu 1 tasisiz davom etish"));
  expect(invoke).not.toHaveBeenCalledWith("update_go_on");
  fireEvent.click(button("Davom ettirish"));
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
  await show({ package: null });
  loading = () => Promise.reject(Object.assign(new Error(), { code, params: {} }));
  fireEvent.click(button("Paketni tanlash"));
  await waitFor(() => expect(useStore.getState().notice?.text).toMatch(text));
  expect(invoke).toHaveBeenCalledWith("update_load_package", { path: "C:\\new.lnrpkg" });
});

test("a package is dropped on the page", async () => {
  await show({ package: null });
  drop(["C:\\photo.png"]);
  expect(invoke).not.toHaveBeenCalledWith("update_load_package", expect.anything());
  drop(["C:\\photo.png", "C:\\new.LNRPKG"]);
  await waitFor(() => expect(invoke).toHaveBeenCalledWith("update_load_package", { path: "C:\\new.LNRPKG" }));
  await waitFor(() => expect(useStore.getState().notice?.text).toMatch(/Paket tekshirildi/));
});
