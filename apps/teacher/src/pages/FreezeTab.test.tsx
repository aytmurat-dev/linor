import { act, fireEvent, render, screen, within } from "@testing-library/react";
import { afterEach, beforeEach, expect, test, vi } from "vitest";
import type { ActionResult, PcFreeze } from "../api";
import { useStore } from "../store";
import { pcFreeze, policyOptions, snapshot } from "../testing";
import { FreezeTab } from "./FreezeTab";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));
const { invoke } = await import("@tauri-apps/api/core");

let rows: PcFreeze[];
let freezeOk: boolean;
let results: Promise<ActionResult[]>;

beforeEach(() => {
  vi.useFakeTimers();
  freezeOk = true;
  results = Promise.resolve([{ agent_pk: "a1", error: null }]);
  const rooms = ["r1", "r2"].map((id) => ({ room_id: id, name: `Xona ${id}`, active: 0, classes: [], online: 0, busy: null }));
  useStore.setState({ rooms, selectedRoom: "r1", snapshot: null, notice: null, unlocking: null });
  vi.mocked(invoke)
    .mockReset()
    .mockImplementation((name) =>
      name === "freeze_status"
        ? Promise.resolve(rows)
        : name === "policy_options"
          ? Promise.resolve(policyOptions({ freeze_ok: freezeOk }))
          : results,
    );
});
afterEach(() => vi.useRealTimers());

const wait = (ms: number) => act(() => vi.advanceTimersByTimeAsync(ms));
const calls = (name: string) => vi.mocked(invoke).mock.calls.filter(([n]) => n === name);
const button = (name: string) => screen.getByRole("button", { name });
const click = async (element: HTMLElement) => {
  fireEvent.click(element);
  await wait(0);
};
const dialog = () => within(screen.getByRole("dialog"));
const choose = (name: string) => click(screen.getByRole("checkbox", { name: `Tanlash: ${name}` }));
const open = async (list: PcFreeze[]) => {
  rows = list;
  render(<FreezeTab />);
  await wait(0);
};
const cells = (name: string) =>
  within(screen.getByRole("row", { name: new RegExp(name) }))
    .getAllByRole("cell")
    .slice(1)
    .map((cell) => cell.textContent);

test("freezing that was never tried is off, thawing is not", async () => {
  freezeOk = false;
  await open([pcFreeze({ agent_pk: "a1", pc_name: "PC-01" }, {})]);
  // Nothing is done to a room where nobody has chosen anything.
  expect(screen.queryByRole("button", { name: "Eritish" })).toBeNull();
  await choose("PC-01");
  expect(button("Muzlatish")).toBeDisabled();
  expect(button("Eritish")).toBeEnabled();
  expect(screen.getByRole("note")).toHaveTextContent(/sinovdan o'tmagan/);
});

test("states of the table", async () => {
  const pc = (n: number, data: Parameters<typeof pcFreeze>[1]) =>
    pcFreeze({ agent_pk: `a${n}`, pc_name: `PC-0${n}` }, data);
  await open([
    pc(1, { disk_free_mb: 5 * 1024 }),
    pc(2, { next: "thawed", thaw_boots_left: 3 }),
    pc(3, { current: "thawed", next: "thawed", disk_free_mb: 5 * 1024 - 103 }),
    pc(4, { current: "thawed" }),
    pc(5, { current: "unavailable", next: "unavailable" }),
    pcFreeze({ agent_pk: "a6", pc_name: "PC-06", online: false, data: null }),
    pcFreeze({ agent_pk: "a7", pc_name: "PC-07", data: null, error: "timeout" }),
  ]);
  const tile = (name: string) => screen.getByRole("checkbox", { name: `Tanlash: ${name}` }).closest("label");
  expect(tile("PC-01")).toHaveTextContent("Muzlatilgan");
  expect(tile("PC-02")).toHaveTextContent("Keyingi yuklashda eritiladi");
  expect(tile("PC-03")).toHaveTextContent("Eritilgan, doimiy");
  expect(tile("PC-06")).toHaveTextContent("O'chiq");
  expect(screen.getByRole("checkbox", { name: "Tanlash: PC-06" })).toBeDisabled();
  await click(button("Har birining tafsiloti"));
  expect(cells("PC-01")).toEqual(["Muzlatilgan", "Muzlatilgan", "2,0 / 8,0 GB", "5,0 GB"]);
  expect(screen.getAllByRole("progressbar")[0]).toHaveAttribute("value", "2048");
  expect(cells("PC-02")[1]).toBe("Eritiladi, 3 marta");
  expect(cells("PC-03")).toEqual(["Eritilgan", "Eritilgan, doimiy", "–", "4,9 GB"]);
  expect(cells("PC-04")[1]).toBe("Muzlatiladi");
  expect(cells("PC-05").slice(0, 3)).toEqual(["Muzlatib bo'lmaydi", "–", "–"]);
  expect(cells("PC-06")).toEqual(["O'chiq", "–", "–", "–"]);
  expect(cells("PC-07")[0]).toMatch(/^Xato: /);
  expect(screen.getByText("4,9 GB")).toHaveClass("text-danger");
  expect(screen.getByText("5,0 GB")).not.toHaveClass("text-danger");
  // Nobody is told to restart a computer that has room.
  expect(screen.queryByRole("button", { name: /ni qayta yuklash$/ })).toBeNull();
});

test("the table is asked again every 30 seconds and by the button", async () => {
  await open([pcFreeze()]);
  expect(calls("freeze_status")).toEqual([["freeze_status", { roomId: "r1" }]]);
  await wait(29_000);
  expect(calls("freeze_status")).toHaveLength(1);
  await wait(1_000);
  expect(calls("freeze_status")).toHaveLength(2);
  await click(button("Har birining tafsiloti"));
  await click(button("Yangilash"));
  expect(calls("freeze_status")).toHaveLength(3);
  fireEvent.change(screen.getByLabelText("Xona"), { target: { value: "r2" } });
  await wait(0);
  expect(calls("freeze_status").at(-1)?.[1]).toEqual({ roomId: "r2" });
});

test("the checklist opens the button of the first freeze", async () => {
  await open([pcFreeze(), pcFreeze({ agent_pk: "a2", pc_name: "PC-02", first: true })]);
  await click(button("Hammasini tanlash"));
  const list = within(screen.getByRole("group")).getAllByRole("checkbox");
  expect(list).toHaveLength(5);
  for (const item of list) {
    expect(button("Muzlatish")).toBeDisabled();
    fireEvent.click(item);
  }
  expect(button("Muzlatish")).toBeEnabled();
  fireEvent.click(list[2]!);
  expect(button("Muzlatish")).toBeDisabled();
  fireEvent.click(list[2]!);
  await click(button("Muzlatish"));
  expect(screen.getByRole("dialog", { name: /^2 ta/ })).toBeInTheDocument();
  fireEvent.click(dialog().getByRole("checkbox"));
  await click(dialog().getByRole("button", { name: "Muzlatish" }));
  expect(calls("freeze_set")).toEqual([
    ["freeze_set", { roomId: "r1", targets: ["a1", "a2"], args: { mode: "frozen", thaw_boots: 0, reboot: true } }],
  ]);
  expect(useStore.getState().notice?.text).toBe("Bajarildi: 1 ta kompyuter");
  expect(screen.getByText("Tanlangan: 0")).toBeInTheDocument();
});

test("a computer frozen before needs no checklist", async () => {
  await open([pcFreeze(), pcFreeze({ agent_pk: "a2", pc_name: "PC-02", first: true })]);
  await choose("PC-01");
  await click(button("Muzlatish"));
  await click(dialog().getByRole("button", { name: "Muzlatish" }));
  expect(calls("freeze_set")[0]?.[1]).toMatchObject({ targets: ["a1"] });
});

test("a chosen computer that goes offline does not turn into the whole room", async () => {
  await open([pcFreeze(), pcFreeze({ agent_pk: "a2", pc_name: "PC-02" })]);
  await choose("PC-01");
  await click(button("Eritish"));
  rows = [pcFreeze({ online: false, data: null }), pcFreeze({ agent_pk: "a2", pc_name: "PC-02" })];
  await wait(30_000);
  await click(dialog().getByRole("button", { name: "Eritish" }));
  expect(calls("freeze_set")[0]?.[1]).toMatchObject({ targets: [] });
});

test("thawing", async () => {
  await open([pcFreeze()]);
  let answer: (list: ActionResult[]) => void = () => undefined;
  results = new Promise((resolve) => (answer = resolve));
  await choose("PC-01");
  await click(button("Eritish"));
  expect(dialog().getAllByRole("option")).toHaveLength(11);
  fireEvent.change(dialog().getByRole("combobox"), { target: { value: "0" } });
  await click(dialog().getByRole("button", { name: "Eritish" }));
  expect(calls("freeze_set")[0]?.[1]).toMatchObject({
    args: { mode: "thawed", thaw_boots: 0, reboot: false },
  });
  // The computers are busy: nothing is asked and no second command is sent.
  expect(button("Muzlatish")).toBeDisabled();
  await wait(60_000);
  expect(calls("freeze_status")).toHaveLength(1);
  answer([{ agent_pk: "a1", error: "freeze_unavailable" }]);
  await wait(0);
  expect(screen.getByRole("alert")).toHaveTextContent(/0 ta kompyuterda bajarildi, 1 tasida yo'q.*PC-01: .*yoqilmagan/);
  expect(calls("freeze_status")).toHaveLength(2);
  expect(button("Muzlatish")).toBeEnabled();
});

test("only the owner of the lesson restarts computers", async () => {
  await open([pcFreeze()]);
  await choose("PC-01");
  expect(button("Qayta yuklash")).toBeDisabled();
  expect(screen.getByText(/shu xonaga kiring/)).toBeInTheDocument();
  const lesson = { lesson_id: "l", mine: true, owner_name: null, started_ms: 0, class: null, asks: null };
  act(() => useStore.setState({ snapshot: snapshot({ room_id: "r2", lesson }) }));
  expect(button("Qayta yuklash")).toBeDisabled();
  act(() => useStore.setState({ snapshot: snapshot({ lesson }) }));
  expect(screen.queryByText(/shu xonaga kiring/)).toBeNull();
  await click(button("Qayta yuklash"));
  await click(dialog().getByRole("button", { name: "Qayta yuklash" }));
  expect(calls("power_send")[0]?.[1]).toEqual({ targets: ["a1"], action: "restart", delayS: 30 });
});

test("the fullest computer is restarted before it does it itself", async () => {
  const lesson = { lesson_id: "l", mine: true, owner_name: null, started_ms: 0, class: null, asks: null };
  useStore.setState({ snapshot: snapshot({ lesson }) });
  await open([pcFreeze(), pcFreeze({ agent_pk: "a2", pc_name: "PC-02" }, { overlay: { type: "disk", max_mb: 1000, used_mb: 950 } })]);
  await click(button("Har birining tafsiloti"));
  expect(screen.getByText(/deyarli to'ldi: 95%/)).toBeInTheDocument();
  await click(button("PC-02 ni qayta yuklash"));
  await click(dialog().getByRole("button", { name: "Qayta yuklash" }));
  expect(calls("power_send")[0]?.[1]).toMatchObject({ targets: ["a2"] });
});
