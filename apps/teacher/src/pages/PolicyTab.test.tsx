import { act, fireEvent, render, screen, within } from "@testing-library/react";
import { afterEach, beforeEach, expect, test, vi } from "vitest";
import type { PolicyDraft, PolicyOptions, PolicyStatus } from "../api";
import { useStore } from "../store";
import { draft, policyOptions, policyStatus } from "../testing";
import { parseDays, parseNumber, parseUpstream, PolicyTab } from "./PolicyTab";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));
vi.mock("@tauri-apps/plugin-dialog", () => ({
  open: vi.fn(() => Promise.resolve("C:\\list.txt")),
  save: vi.fn(),
}));
const { invoke } = await import("@tauri-apps/api/core");

let saved: PolicyDraft;
let status: PolicyStatus;
let options: PolicyOptions;
let answers: Record<string, (args: Record<string, unknown>) => unknown>;

beforeEach(() => {
  vi.useFakeTimers();
  saved = draft({ block: ["b.uz"] });
  status = policyStatus();
  options = policyOptions();
  answers = {
    policy_draft_get: () => saved,
    policy_draft_set: ({ draft: next }) => {
      saved = next as PolicyDraft;
      status = { ...status, unpublished: true };
    },
    policy_status: () => status,
    policy_options: () => options,
    exe_normalize: ({ text }) => (text as string).toLowerCase(),
    folder_normalize: () => Promise.reject({ code: "bad_folder", params: {} }),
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
  const rooms = ["r1", "r2"].map((id) => ({ room_id: id, name: `Xona ${id}`, active: 0, classes: [], online: 0, busy: null }));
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
  const row = { agent_pk: "a1", pc_name: "PC-01", serial: 0, lists: [], lists_error: null };
  status = policyStatus({
    foreign: "Karim",
    serial_jump: true,
    pcs: [
      { ...row, state: "refused", error: "forbidden" },
      { ...row, agent_pk: "a2", pc_name: "PC-02", serial: 3, state: "current", error: null },
      {
        ...row,
        agent_pk: "a3",
        pc_name: "PC-03",
        serial: 3,
        state: "current",
        error: null,
        lists: ["adult"],
        lists_error: "update_no_space",
      },
    ],
  });
  await open();
  const alerts = screen.getAllByRole("alert");
  expect(alerts).toHaveLength(2);
  expect(alerts[0]).toHaveTextContent("Karim");
  status = { ...status, foreign_revoked: true };
  await wait(2_000);
  expect(screen.getByText(/ruxsatnomasi bekor qilingan admin/)).toBeVisible();
  expect(screen.getByRole("row", { name: /PC-01 Rad etilgan: .*\(forbidden\)/ })).toBeVisible();
  expect(screen.getByRole("row", { name: "PC-02 Yangi qoidalarni olgan 3" })).toBeVisible();
  const waiting = screen.getByRole("row", { name: /PC-03/ });
  expect(waiting).toHaveTextContent(/yetib bormagan: adult: .*joy yetarli emas/);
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

test("levels of the categories", async () => {
  saved = draft({ categories: { foreign: "hard" } });
  await open();
  const section = within(card(/^Kategoriyalar$/));
  expect(section.getByRole("row", { name: /^games \(ichki\) 40/ })).toBeVisible();
  expect(section.getByRole("row", { name: /^foreign Bu ro'yxat ushbu dasturda yo'q/ })).toBeVisible();
  const mark = section.getByLabelText("O'qituvchi ocha oladi: games");
  const level = (value: string) =>
    fireEvent.click(within(section.getByRole("group", { name: "Daraja: games" })).getByRole("button", { name: value }));
  expect(mark).toBeDisabled();
  level("Bloklangan");
  fireEvent.click(mark);
  expect(mark).toBeChecked();
  await wait(1_000);
  expect(saved.guard.categories).toEqual({ foreign: "hard", games: "block" });
  expect(saved.lesson.may_open_categories).toEqual(["games"]);
  // A category that a lesson cannot open loses the mark.
  level("Qat'iy bloklangan");
  await wait(1_000);
  expect(saved.lesson.may_open_categories).toEqual([]);
});

test("importing a list", async () => {
  answers.list_import = ({ name }) =>
    name === "games"
      ? Promise.reject({ code: "list_builtin", params: { name } })
      : { name, domains: 100_000, bad: 2 };
  await open();
  fireEvent.click(button("Ro'yxat import qilish"));
  const dialog = within(screen.getByRole("dialog"));
  expect(dialog.getByText(/^Tavsiya etiladigan manbalar/)).toBeInTheDocument();
  const save = dialog.getByRole("button", { name: "Saqlash" });
  const name = (value: string) =>
    fireEvent.change(dialog.getByLabelText("Nomi"), { target: { value } });
  name("games");
  expect(save).toBeDisabled();
  fireEvent.click(dialog.getByRole("button", { name: "Faylni tanlash" }));
  await wait(0);
  expect(dialog.getByText("C:\\list.txt")).toBeInTheDocument();
  fireEvent.click(save);
  await wait(0);
  expect(dialog.getByText(/ichki ro'yxat nomi/)).toBeInTheDocument();
  name("adult");
  options.lists.push({ name: "adult", builtin: false, domains: 100_000 });
  fireEvent.click(save);
  await wait(0);
  expect(calls("list_import").at(-1)?.[1]).toEqual({ path: "C:\\list.txt", name: "adult" });
  expect(screen.queryByRole("dialog")).toBeNull();
  expect(useStore.getState().notice?.text).toMatch(/Domenlar: 100000, xato qatorlar: 2/);
  const adult = within(screen.getByRole("group", { name: "Daraja: adult" }));
  expect(adult.getByRole("button", { pressed: true })).toHaveTextContent("O'chiq");
});

test("settings of the browsers", async () => {
  await open();
  const force = () => screen.getByLabelText(/kengaytmasini majburiy/);
  // An old draft may have it on; after switching it off it stays off.
  fireEvent.click(force());
  expect(force()).not.toBeChecked();
  expect(force()).toBeDisabled();
  expect(screen.getByText(/do'konlari hali tasdiqlamagan/)).toBeInTheDocument();
  fireEvent.click(screen.getByLabelText(/^Inkognito/));
  fireEvent.click(screen.getByLabelText(/^Dasturchi vositalariga/));
  await wait(1_000);
  expect(saved.browser).toEqual({ force_extension: false, incognito: true, devtools: true });
});

test("a published extension can be required", async () => {
  options = policyOptions({ extension_ready: true });
  saved = { ...saved, browser: { ...saved.browser, force_extension: false } };
  await open();
  expect(screen.queryByText(/do'konlari hali tasdiqlamagan/)).toBeNull();
  expect(screen.getByLabelText(/kengaytmasini majburiy/)).toBeEnabled();
});

test("programs", async () => {
  await open();
  const section = within(card(/^Dasturlar$/));
  expect(screen.getByText(/AppLocker o'chiq/)).toBeVisible();
  for (const mode of within(section.getByRole("radiogroup", { name: "AppLocker rejimi" })).getAllByRole("radio")) expect(mode).toBeDisabled();
  expect(section.getByText(/hali o'quvchi kompyuterlarida sinovdan o'tmagan/)).toBeInTheDocument();
  expect(section.getByText(/cmd.exe yoki powershell.exe kerak/)).toBeInTheDocument();

  fireEvent.click(section.getByLabelText("Messenjerlar"));
  const add = async (label: string, value: string) => {
    const field = section.getByLabelText(label);
    fireEvent.change(field, { target: { value } });
    fireEvent.submit(field);
    await wait(0);
  };
  await add("Dastur fayli nomi", "Game.exe");
  await add("Dastur fayli nomi", "Telegram.exe");
  expect(section.getByText("Bu nom ro'yxatda bor.")).toBeInTheDocument();
  await add("Papkaning to'liq manzili", "Apps");
  expect(section.getByText(/^Papkaning to'liq manzilini kiriting/)).toBeInTheDocument();
  await wait(1_000);
  expect(saved.apps.deny_exe).toEqual(["discord.exe", "game.exe", "telegram.exe", "whatsapp.exe"]);
  // Without one program the set is not complete; a click adds it again.
  fireEvent.click(section.getByRole("button", { name: "O'chirish: discord.exe" }));
  expect(section.getByLabelText("Messenjerlar")).not.toBeChecked();
  fireEvent.click(section.getByLabelText("Messenjerlar"));
  fireEvent.click(section.getByLabelText("Messenjerlar"));
  await wait(1_000);
  expect(saved.apps.deny_exe).toEqual(["game.exe"]);
});

test("AppLocker is switched on when the computers apply it", async () => {
  options = policyOptions({ applocker_ok: true });
  await open();
  fireEvent.click(within(screen.getByRole("radiogroup", { name: "AppLocker rejimi" })).getAllByRole("radio")[1]!);
  expect(screen.queryByText(/AppLocker o'chiq/)).toBeNull();
  await wait(1_000);
  expect(saved.apps.applocker).toBe("audit");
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

test("login of the students and the programs of the teacher", async () => {
  await open();
  fireEvent.click(screen.getByRole("radio", { name: /^PIN/ }));
  const minutes = screen.getByLabelText("Harakatsizlikdan keyin chiqarish, daqiqa");
  fireEvent.change(minutes, { target: { value: "241" } });
  expect(screen.getByText("0 dan 240 gacha butun son kiriting.")).toBeInTheDocument();
  fireEvent.change(minutes, { target: { value: "15" } });
  fireEvent.blur(minutes);

  const list = within(screen.getByRole("region", { name: "O'qituvchi ishga tushiradigan dasturlar" }));
  fireEvent.change(list.getByLabelText("Nomi"), { target: { value: " Scratch " } });
  fireEvent.change(list.getByLabelText("Dastur faylining to'liq manzili"), {
    target: { value: "scratch.exe" },
  });
  fireEvent.click(list.getByRole("button", { name: "Qo'shish" }));
  expect(list.getByText(/To'liq manzil kiriting/)).toBeInTheDocument();
  fireEvent.change(list.getByLabelText("Dastur faylining to'liq manzili"), {
    target: { value: "C:\\Scratch\\Scratch.exe" },
  });
  fireEvent.change(list.getByLabelText("Parametrlar (ixtiyoriy)"), { target: { value: "-f" } });
  fireEvent.click(list.getByRole("button", { name: "Qo'shish" }));
  expect(list.getByText("C:\\Scratch\\Scratch.exe -f")).toBeInTheDocument();
  await wait(1_000);
  expect(saved.login).toEqual({ mode: "pin", auto_logout_min: 15 });
  expect(saved.apps.launchers).toEqual([
    { id: expect.any(String), name: "Scratch", path: "C:\\Scratch\\Scratch.exe", args: "-f" },
  ]);
  fireEvent.click(list.getByRole("button", { name: "O'chirish: Scratch" }));
  await wait(1_000);
  expect(saved.apps.launchers).toEqual([]);
});

test("paths of the programs", async () => {
  const { launcherPath } = await import("../components/ProgramsCard");
  for (const ok of ["C:\\a.exe", "d:\\Dasturlar\\Scratch 3\\Scratch 3.EXE"]) {
    expect(launcherPath(ok)).toBe(true);
  }
  for (const bad of ["a.exe", "C:a.exe", "C:\\a.cmd", "C:\\..\\a.exe", "C:\\a?.exe", "\\\\srv\\a.exe"]) {
    expect(launcherPath(bad)).toBe(false);
  }
});

test("another administrator was faster", async () => {
  status = policyStatus({ foreign: "Karim" });
  const works = answers.policy_publish!;
  let canAccept = true;
  answers.policy_publish = (args) =>
    args.force === true
      ? works(args)
      : Promise.reject({ code: "policy_changed_elsewhere", params: { name: "Karim", can_accept: canAccept } });
  answers.policy_accept = () => {
    saved = draft({ block: ["theirs.uz"] });
  };
  await open();
  fireEvent.click(button("Qayta nashr qilish"));
  await wait(0);
  expect(screen.getByRole("dialog")).toHaveTextContent("Karim");
  fireEvent.click(button("Ularnikini qabul qilish"));
  await wait(0);
  expect(screen.queryByRole("dialog")).toBeNull();
  expect(screen.getByText("theirs.uz")).toBeInTheDocument();

  canAccept = false;
  fireEvent.click(button("Qayta nashr qilish"));
  await wait(0);
  expect(screen.queryByRole("button", { name: "Ularnikini qabul qilish" })).toBeNull();
  fireEvent.click(button("O'zimnikini nashr qilish"));
  await wait(0);
  expect(invoke).toHaveBeenCalledWith("policy_publish", { roomId: "r1", force: true });
  expect(screen.queryByRole("dialog")).toBeNull();
});

test("the language of the students is a part of the policy", async () => {
  await open();
  const field = screen.getByLabelText("O'quvchi kompyuteridagi til");
  expect(within(field).queryByText("Qaraqalpaqsha")).toBeNull();
  fireEvent.change(field, { target: { value: "ru" } });
  await wait(1_000);
  expect(saved.lang).toBe("ru");
});
