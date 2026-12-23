import { act, fireEvent, render, screen, within } from "@testing-library/react";
import { afterEach, beforeEach, expect, test, vi } from "vitest";
import type { PolicyDraft, PolicyStatus } from "../api";
import { useStore } from "../store";
import { draft, policyStatus } from "../testing";
import { parseDays, parseNumber, parseUpstream, PolicyTab } from "./PolicyTab";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));
vi.mock("@tauri-apps/plugin-dialog", () => ({
  open: vi.fn(() => Promise.resolve("C:\\list.txt")),
  save: vi.fn(),
}));
const { invoke } = await import("@tauri-apps/api/core");

let saved: PolicyDraft;
let status: PolicyStatus;
let answers: Record<string, (args: Record<string, unknown>) => unknown>;

beforeEach(() => {
  vi.useFakeTimers();
  saved = draft({ block: ["b.uz"] });
  status = policyStatus();
  answers = {
    policy_draft_get: () => saved,
    policy_draft_set: ({ draft: next }) => {
      saved = next as PolicyDraft;
      status = { ...status, unpublished: true };
    },
    policy_status: () => status,
    policy_publish: () => {
      status = { ...status, unpublished: false, published_serial: status.published_serial + 1 };
      return [];
    },
    rule_normalize: ({ text }) => {
      if ((text as string).includes(" ")) return Promise.reject({ code: "bad_rule", params: {} });
      return (text as string).toLowerCase();
    },
    policy_import_rules: () => ({ rules: ["a.uz", "c.uz"], duplicates: 4, bad: 5 }),
    policy_copy_from: () => {
      saved = draft({ block: ["copied.uz"] });
    },
  };
  vi.mocked(invoke).mockReset();
  vi.mocked(invoke).mockImplementation((name, args) =>
    Promise.resolve(answers[name]?.(args as Record<string, unknown>)),
  );
  const rooms = ["r1", "r2"].map((id) => ({ room_id: id, name: `Xona ${id}`, active: 0 }));
  useStore.setState({ rooms, selectedRoom: "r1", notice: null, unlocking: null });
});
afterEach(() => vi.useRealTimers());

const wait = (ms: number) => act(() => vi.advanceTimersByTimeAsync(ms));
const calls = (name: string) => vi.mocked(invoke).mock.calls.filter(([n]) => n === name);
const button = (name: string | RegExp) => screen.getByRole("button", { name });
const open = async () => {
  render(<PolicyTab />);
  await wait(0);
};
const card = (title: RegExp) => screen.getByRole("heading", { name: title }).closest("section")!;
const add = async (title: RegExp, rule: string) => {
  const list = within(card(title));
  fireEvent.change(list.getByLabelText("Sayt"), { target: { value: rule } });
  fireEvent.click(list.getByRole("button", { name: "Qo'shish" }));
  await wait(0);
};

test("a change is saved one second later and then published", async () => {
  await open();
  expect(button("Nashr qilish")).toBeDisabled();
  expect(screen.queryByText(/Nashr qilinmagan o'zgarishlar/)).toBeNull();

  await add(/^Bloklangan/, "A.uz");
  expect(screen.getByText(/Nashr qilinmagan o'zgarishlar/)).toBeInTheDocument();
  await wait(900);
  expect(calls("policy_draft_set")).toHaveLength(0);
  // The second starts again with every change.
  fireEvent.click(button("O'chirish: b.uz"));
  await wait(900);
  expect(calls("policy_draft_set")).toHaveLength(0);
  await wait(100);
  expect(calls("policy_draft_set")).toHaveLength(1);
  expect(saved.guard.block).toEqual(["a.uz"]);
  expect(screen.getByText(/Nashr qilinmagan o'zgarishlar/)).toBeInTheDocument();

  // Publishing does not wait for the second.
  fireEvent.click(screen.getByLabelText("Xavfsiz qidiruv"));
  fireEvent.click(button("Nashr qilish"));
  await wait(0);
  expect(saved.guard.safe_search).toBe(false);
  const order = vi.mocked(invoke).mock.calls.map(([name]) => name);
  expect(order.lastIndexOf("policy_draft_set")).toBeLessThan(order.indexOf("policy_publish"));
  expect(screen.getByText("Nashr raqami: 4")).toBeInTheDocument();
  expect(screen.queryByText(/Nashr qilinmagan o'zgarishlar/)).toBeNull();
});

test("a failed save stops the publication", async () => {
  await open();
  fireEvent.click(screen.getByLabelText("Xavfsiz qidiruv"));
  const works = answers.policy_draft_set!;
  answers.policy_draft_set = () => Promise.reject({ code: "internal", params: {} });
  await wait(1_000);
  fireEvent.click(button("Nashr qilish"));
  await wait(0);
  expect(calls("policy_publish")).toHaveLength(0);
  answers.policy_draft_set = works;
  fireEvent.click(button("Nashr qilish"));
  await wait(0);
  expect(calls("policy_publish")).toHaveLength(1);
  expect(saved.guard.safe_search).toBe(false);
});

test("wrong, repeated and imported rules", async () => {
  await open();
  await add(/^Bloklangan/, "a b");
  expect(screen.getByText(/Qoida noto'g'ri/)).toBeInTheDocument();
  await add(/^Bloklangan/, "b.uz");
  expect(screen.getByText("Bu qoida ro'yxatda bor.")).toBeInTheDocument();
  await add(/^Ruxsat/, "a.uz/path");
  expect(screen.getByText("Bu ro'yxatga sahifa manzili (/) yozilmaydi.")).toBeInTheDocument();

  fireEvent.click(within(card(/^Bloklangan/)).getByRole("button", { name: "Fayldan qo'shish" }));
  await wait(0);
  expect(invoke).toHaveBeenCalledWith("policy_import_rules", {
    path: "C:\\list.txt",
    list: "block",
    existing: ["b.uz"],
  });
  expect(useStore.getState().notice?.text).toBe("Qo'shildi: 2, takror: 4, xato qatorlar: 5");
  await wait(1_000);
  expect(saved.guard.block).toEqual(["a.uz", "b.uz", "c.uz"]);
  fireEvent.change(screen.getByRole("searchbox"), { target: { value: "C.u" } });
  expect(within(card(/^Bloklangan/)).getAllByRole("listitem")).toHaveLength(1);
});

test("warnings and the table", async () => {
  const row = { agent_pk: "a1", pc_name: "PC-01", serial: 0 };
  status = policyStatus({
    foreign: "Karim",
    serial_jump: true,
    pcs: [
      { ...row, state: "refused", error: "forbidden" },
      { ...row, agent_pk: "a2", pc_name: "PC-02", serial: 3, state: "current", error: null },
    ],
  });
  await open();
  const alerts = screen.getAllByRole("alert");
  expect(alerts).toHaveLength(2);
  expect(alerts[0]).toHaveTextContent("Karim");
  expect(screen.getByRole("row", { name: /PC-01 Rad etilgan: .*\(forbidden\)/ })).toBeVisible();
  expect(screen.getByRole("row", { name: "PC-02 Yangi qoidalarni olgan 3" })).toBeVisible();
  fireEvent.click(within(alerts[1]!).getByRole("button", { name: "Qayta nashr qilish" }));
  await wait(0);
  expect(calls("policy_publish")).toHaveLength(1);

  // An application without the organization key cannot solve it.
  status = policyStatus({ serial_jump: true, has_org_key: false });
  await wait(2_000);
  const alert = screen.getByRole("alert");
  expect(alert).toHaveTextContent("Tashkilot egasiga murojaat qiling");
  expect(within(alert).queryByRole("button")).toBeNull();
});

test("copying from another room", async () => {
  await open();
  fireEvent.click(button("Boshqa xonadan nusxalash"));
  const dialog = within(screen.getByRole("dialog"));
  expect(dialog.getAllByRole("option")).toHaveLength(1);
  fireEvent.click(dialog.getByRole("button", { name: "Boshqa xonadan nusxalash" }));
  await wait(0);
  expect(invoke).toHaveBeenCalledWith("policy_copy_from", { roomId: "r1", fromRoomId: "r2" });
  expect(screen.getByText("copied.uz")).toBeInTheDocument();
});

test("changing the room saves the waiting change of the old one", async () => {
  await open();
  fireEvent.click(screen.getByLabelText("Xavfsiz qidiruv"));
  fireEvent.change(screen.getByLabelText("Xona"), { target: { value: "r2" } });
  await wait(0);
  const sets = calls("policy_draft_set").map(([, args]) => (args as { roomId: string }).roomId);
  expect(new Set(sets)).toEqual(new Set(["r1"]));
  expect(calls("policy_draft_get").at(-1)?.[1]).toEqual({ roomId: "r2" });
});

test("a wrong text never reaches the draft", async () => {
  await open();
  const days = screen.getByLabelText("Saqlash muddati, kun");
  fireEvent.change(days, { target: { value: "366" } });
  expect(screen.getByText("1 dan 365 gacha son kiriting.")).toBeInTheDocument();
  await wait(1_000);
  expect(calls("policy_draft_set")).toHaveLength(0);
  fireEvent.blur(days);
  expect(days).toHaveValue("30");
});

test("settings of the freezing", async () => {
  await open();
  const section = within(card(/^Muzlatish$/));
  const type = (label: string, value: string) =>
    fireEvent.change(section.getByLabelText(label), { target: { value } });
  type("Vaqtinchalik xotira turi", "ram");
  type("Vaqtinchalik xotira hajmi, MB", "4096");
  type("Ogohlantirish chegarasi, %", "90");
  expect(section.getByText("1 dan 89 gacha son kiriting.")).toBeInTheDocument();
  type("Ogohlantirish chegarasi, %", "60");
  type("Qayta yuklash chegarasi, %", "99");
  expect(section.queryByLabelText("Kun")).toBeNull();
  fireEvent.click(section.getByRole("checkbox"));
  type("Kun", "7");
  type("Soat", "0");
  await wait(1_000);
  expect(saved.freeze).toEqual({
    overlay_type: "ram",
    overlay_mb: 4096,
    warn_pct: 60,
    crit_pct: 99,
    maintenance: { enabled: true, weekday: 7, hour: 0 },
  });
});

test("parsers", () => {
  expect(["1", " 9 ", "10", "0", "-1", "1.5", ""].map((s) => parseNumber(s, 1, 9))).toEqual([
    1, 9, undefined, undefined, undefined, undefined, undefined,
  ]);
  expect(parseUpstream(" 8.8.8.8, 2001:db8::1 ")).toEqual(["8.8.8.8", "2001:db8::1"]);
  expect(parseUpstream("")).toEqual([]);
  for (const bad of ["8.8.8", "8.8.8.256", "8.8.8.8.", "08.8.8.8", "dns.uz", "::g", "1::2::3"]) {
    expect(parseUpstream(bad)).toBeUndefined();
  }
  expect(parseUpstream("1.1.1.1 1.1.1.2 1.1.1.3 1.1.1.4 1.1.1.5")).toBeUndefined();
  expect(["1", "365", "0", "366", "-1", "1.5", ""].map(parseDays)).toEqual([
    1, 365, undefined, undefined, undefined, undefined, undefined,
  ]);
});
