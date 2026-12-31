import { act, fireEvent, render, screen, within } from "@testing-library/react";
import { afterEach, beforeEach, expect, test, vi } from "vitest";
import type { PolicyDraft, PolicyOptions, PolicyStatus } from "../api";
import { useStore } from "../store";
import { draft, policyOptions, policyStatus } from "../testing";
import { toJpeg } from "../wallpaper";
import { parseDays, parseNumber, parseUpstream, PolicyTab } from "./PolicyTab";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));
vi.mock("../wallpaper", () => ({ toJpeg: vi.fn() }));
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
    policy_import_rules: () => ({ rules: ["a.uz", "c.uz"], duplicates: 4, bad: 5, bad_lines: [3, 9] }),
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
const add = async (list: string, rule: string) => {
  fireEvent.change(screen.getByLabelText(`${list}: sayt qo'shish`), { target: { value: rule } });
  fireEvent.click(button(`Qo'shish: ${list}`));
  await wait(0);
};

test("a change is saved one second later and then published", async () => {
  await open();
  expect(button("Nashr qilish")).toBeDisabled();
  expect(screen.getByText("Hamma o'zgarish nashr qilingan")).toBeInTheDocument();

  await add("Yopiq", "A.uz");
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
  expect(screen.getByText("Hamma o'zgarish nashr qilingan")).toBeInTheDocument();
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
  await add("Yopiq", "a b");
  expect(screen.getByText(/Qoida noto'g'ri/)).toBeInTheDocument();
  await add("Yopiq", "b.uz");
  expect(screen.getByText("Bu qoida ro'yxatda bor.")).toBeInTheDocument();
  await add("Istisno", "a.uz/path");
  expect(screen.getByText("Bu ro'yxatga sahifa manzili (/) yozilmaydi.")).toBeInTheDocument();

  fireEvent.click(button("Fayldan qo'shish"));
  fireEvent.click(within(screen.getByRole("dialog")).getByRole("button", { name: "Faylni tanlash" }));
  await wait(0);
  expect(invoke).toHaveBeenCalledWith("policy_import_rules", {
    path: "C:\\list.txt",
    list: "block",
    existing: ["b.uz"],
  });
  const dialog = screen.getByRole("dialog", { name: "Fayldan qo'shildi" });
  expect(within(dialog).getAllByRole("definition").map((x) => x.textContent)).toEqual(["2", "4", "5"]);
  expect(dialog).toHaveTextContent("Xato qatorlar: 3, 9, …");
  await wait(1_000);
  expect(saved.guard.block).toEqual(["a.uz", "b.uz", "c.uz"]);
});

test("a long list is searched", async () => {
  saved = draft({ block: Array.from({ length: 11 }, (_, i) => `s${i}.uz`) });
  await open();
  const search = screen.getByRole("searchbox", { name: "Yopiq: Qidirish" });
  fireEvent.change(search, { target: { value: "S1" } });
  const list = search.closest("section")!;
  expect(within(list).getAllByRole("listitem").map((x) => x.textContent)).toEqual(["s1.uz", "s10.uz"]);
});

test("warnings and the table", async () => {
  const row = { agent_pk: "a1", pc_name: "PC-01", serial: 0, lists: [], lists_error: null, student_admin: false };
  status = policyStatus({
    foreign: "Karim",
    serial_jump: true,
    pcs: [
      { ...row, agent_pk: "a2", pc_name: "PC-02", serial: 3, state: "current", error: null },
      { ...row, state: "refused", error: "forbidden" },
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
  const alert = screen.getByRole("alert");
  expect(alert).toHaveTextContent("Karim");
  status = { ...status, foreign_revoked: true };
  await wait(2_000);
  expect(screen.getByText(/ruxsatnomasi bekor qilingan admin/)).toBeVisible();
  fireEvent.click(button("2 / 3 oxirgi qoidalarni olgan"));
  expect(screen.getByRole("heading", { name: "Qoidalar nashri" })).toBeInTheDocument();
  // What needs attention is first.
  expect(screen.getAllByRole("row")[1]).toHaveTextContent(/PC-01Rad etgan–.*\(forbidden\)/);
  expect(screen.getByRole("row", { name: /^PC-02 .* 3/ })).toBeVisible();
  expect(screen.getByRole("row", { name: /PC-03/ })).toHaveTextContent(/yetib bormagan: adult: .*joy yetarli emas/);
  fireEvent.click(button("Tashkilot kaliti bilan qayta nashr qilish"));
  await wait(0);
  expect(calls("policy_publish")).toHaveLength(1);

  // An application without the organization key cannot solve it.
  status = policyStatus({ serial_jump: true, has_org_key: false });
  await wait(2_000);
  expect(screen.getByRole("alert")).toHaveTextContent("Tashkilot egasiga murojaat qiling");
  expect(screen.queryByRole("button", { name: /qayta nashr qilish/ })).toBeNull();
  fireEvent.click(button("Siyosatga qaytish"));
  expect(screen.getByRole("heading", { name: "Xona siyosati" })).toBeInTheDocument();
});

test("copying from another room", async () => {
  await open();
  fireEvent.click(button("Boshqa xonadan nusxalash"));
  const dialog = within(screen.getByRole("dialog"));
  expect(dialog.getAllByRole("option")).toHaveLength(1);
  fireEvent.click(dialog.getByRole("button", { name: "Nusxalash" }));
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
  const section = within(screen.getByText(/^Texnik sozlamalar/).closest("details")!);
  const type = (label: string, value: string) =>
    fireEvent.change(section.getByLabelText(label), { target: { value } });
  type("Xotira turi", "ram");
  type("Vaqtinchalik xotira, MB", "4096");
  type("Xotira to'lganda ogohlantirish, %", "90");
  expect(section.getByText("1 dan 89 gacha son kiriting.")).toBeInTheDocument();
  type("Xotira to'lganda ogohlantirish, %", "60");
  type("Shu foizda qayta yuklash, %", "99");
  expect(section.queryByLabelText("Kun")).toBeNull();
  fireEvent.click(section.getByRole("checkbox", { name: /^Xizmat oynasi/ }));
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
  const section = within(card(/^Toifalar/));
  expect(section.getByText(/^Bu ro'yxat ushbu dasturda yo'q/).closest("li")).toHaveTextContent(/^foreign/);
  const mark = () => section.queryByRole("checkbox", { name: "O'qituvchi ocha oladi: O'yinlar" });
  const level = (value: string) =>
    fireEvent.click(within(section.getByRole("group", { name: "Daraja: O'yinlar" })).getByRole("button", { name: value }));
  // Only a closed one can be opened by a teacher.
  expect(mark()).toBeNull();
  level("Yopiq");
  fireEvent.click(mark()!);
  expect(mark()).toBeChecked();
  await wait(1_000);
  expect(saved.guard.categories).toEqual({ foreign: "hard", games: "block" });
  expect(saved.lesson.may_open_categories).toEqual(["games"]);
  // A category that a lesson cannot open loses the mark.
  level("Doim yopiq");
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
  const save = dialog.getByRole("button", { name: "Import qilish" });
  const name = (value: string) =>
    fireEvent.change(dialog.getByLabelText("Ro'yxat nomi"), { target: { value } });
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
  const adult = within(screen.getByRole("group", { name: "Daraja: Kattalar saytlari" }));
  expect(adult.getByRole("button", { pressed: true })).toHaveTextContent("Ochiq");
});

test("settings of the browsers", async () => {
  await open();
  const force = () => screen.getByLabelText(/kengaytmasi majburiy/);
  // An old draft may have it on; after switching it off it stays off.
  fireEvent.click(force());
  expect(force()).not.toBeChecked();
  expect(force()).toBeDisabled();
  expect(screen.getByText(/Do'konlar uni hali tasdiqlamagan/)).toBeInTheDocument();
  fireEvent.click(screen.getByLabelText(/^Inkognito/));
  fireEvent.click(screen.getByLabelText(/^Dasturchi vositalariga/));
  await wait(1_000);
  expect(saved.browser).toEqual({ force_extension: false, incognito: true, devtools: true });
});

test("a published extension can be required", async () => {
  options = policyOptions({ extension_ready: true });
  saved = { ...saved, browser: { ...saved.browser, force_extension: false } };
  await open();
  expect(screen.queryByText(/Do'konlar uni hali tasdiqlamagan/)).toBeNull();
  expect(screen.getByLabelText(/kengaytmasi majburiy/)).toBeEnabled();
});

test("programs", async () => {
  await open();
  const section = within(card(/^Dasturlar/));
  // What was never tried cannot be chosen; what is on already can be switched off.
  const modes = within(screen.getByRole("radiogroup", { name: "Noma'lum dasturlar" })).getAllByRole("radio");
  expect(modes.map((mode) => (mode as HTMLInputElement).disabled)).toEqual([false, true, true]);
  expect(screen.getByText(/hali o'quvchi kompyuterlarida sinalmagan/)).toBeInTheDocument();
  expect(screen.queryByLabelText("Papkaning to'liq manzili")).toBeNull();
  expect(section.getByText(/cmd.exe yoki powershell.exe kerak/)).toBeInTheDocument();

  fireEvent.click(section.getByLabelText(/^Messenjerlar/));
  const add = async (label: string, value: string) => {
    const field = section.getByLabelText(label);
    fireEvent.change(field, { target: { value } });
    fireEvent.submit(field);
    await wait(0);
  };
  await add("Yana bir dastur", "Game.exe");
  await add("Yana bir dastur", "Telegram.exe");
  expect(section.getByText("Bu nom ro'yxatda bor.")).toBeInTheDocument();
  await wait(1_000);
  expect(saved.apps.deny_exe).toEqual(["discord.exe", "game.exe", "telegram.exe", "whatsapp.exe"]);
  // A whole set stands as one mark, a part of it as names.
  expect(section.getAllByRole("listitem").map((x) => x.textContent)).toEqual(["game.exe"]);
  fireEvent.click(section.getByLabelText(/^Messenjerlar/));
  await add("Yana bir dastur", "Telegram.exe");
  expect(section.getByLabelText(/^Messenjerlar/)).not.toBeChecked();
  await wait(1_000);
  expect(saved.apps.deny_exe).toEqual(["game.exe", "telegram.exe"]);
});

test("AppLocker is switched on when the computers apply it", async () => {
  options = policyOptions({ applocker_ok: true });
  await open();
  fireEvent.click(screen.getByRole("radio", { name: "Kuzatiladi" }));
  const folder = screen.getByLabelText("Papkaning to'liq manzili");
  fireEvent.change(folder, { target: { value: "Apps" } });
  fireEvent.submit(folder);
  await wait(0);
  expect(screen.getByText(/^Papkaning to'liq manzilini kiriting/)).toBeInTheDocument();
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

  const list = within(card(/^O'qituvchi ochadigan dasturlar/));
  fireEvent.click(list.getByRole("button", { name: "Dastur qo'shish" }));
  const dialog = within(screen.getByRole("dialog"));
  const type = (label: string, value: string) =>
    fireEvent.change(dialog.getByLabelText(label), { target: { value } });
  type("Nomi", " Scratch ");
  type("Dastur faylining to'liq manzili", "scratch.exe");
  fireEvent.click(dialog.getByRole("button", { name: "Qo'shish" }));
  expect(dialog.getByText(/To'liq manzil kiriting/)).toBeInTheDocument();
  type("Dastur faylining to'liq manzili", "C:\\Scratch\\Scratch.exe");
  type("Parametrlar (ixtiyoriy)", "-f");
  fireEvent.click(dialog.getByRole("button", { name: "Qo'shish" }));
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
  const works = answers.policy_publish!;
  answers.policy_publish = (args) => {
    if (args.force === true) return works(args);
    status = policyStatus({
      foreign: "Karim",
      foreign_ms: new Date(2026, 0, 5, 17, 20).getTime(),
      can_accept: true,
      unpublished: true,
      changes: 2,
    });
    return Promise.reject({ code: "policy_changed_elsewhere", params: { name: "Karim", can_accept: true } });
  };
  answers.policy_accept = () => {
    saved = draft({ block: ["theirs.uz"] });
    status = policyStatus();
  };
  status = policyStatus({ unpublished: true });
  await open();
  fireEvent.click(button("Nashr qilish"));
  await wait(0);
  expect(screen.getByRole("alert")).toHaveTextContent(/Karim shu xona qoidalarini nashr qildi \(.*17:20\)\./);
  expect(button(/^Ularnikini qabul qilish/)).toHaveTextContent("nashr qilinmagan 2 ta o'zgarishingiz");
  fireEvent.click(button(/^Ularnikini qabul qilish/));
  await wait(0);
  expect(screen.queryByRole("alert")).toBeNull();
  expect(screen.getByText("theirs.uz")).toBeInTheDocument();

  // Now the own rules win.
  status = policyStatus({ unpublished: true });
  await wait(2_000);
  fireEvent.click(button("Nashr qilish"));
  await wait(0);
  status = { ...status, can_accept: false };
  await wait(2_000);
  expect(screen.queryByRole("button", { name: /^Ularnikini/ })).toBeNull();
  fireEvent.click(button(/^O'zimnikini nashr qilish/));
  await wait(0);
  expect(invoke).toHaveBeenLastCalledWith("policy_status", { roomId: "r1" });
  expect(invoke).toHaveBeenCalledWith("policy_publish", { roomId: "r1", force: true });
});

test("the language of the students is a part of the policy", async () => {
  await open();
  const field = screen.getByLabelText("O'quvchi ekranidagi til");
  expect(within(field).queryByText("Qaraqalpaqsha")).toBeNull();
  fireEvent.change(field, { target: { value: "ru" } });
  await wait(1_000);
  expect(saved.lang).toBe("ru");
});

test("restrictions of Windows", async () => {
  const [first] = status.pcs;
  status = {
    ...status,
    published_serial: 3,
    pcs: [
      { ...first!, pc_name: "PC-01", state: "current", student_admin: false },
      { ...first!, pc_name: "PC-02", state: "queued", student_admin: false },
      { ...first!, pc_name: "PC-07", state: "current", student_admin: true },
    ],
  };
  await open();
  const windows = within(card(/Windows cheklovlari/));
  expect(windows.queryByText("Qisman")).toBeNull();
  fireEvent.click(windows.getByRole("button", { name: "Tavsiya etilganini yoqish" }));
  await wait(1_000);
  expect(Object.values(saved.windows)).toEqual([true, true, true, true, true]);
  // Only AppLocker stops the programs that need no installation.
  expect(windows.getByText("Qisman")).toBeInTheDocument();
  expect(windows.getByText("kompyuter yangi qoidani olgan").previousSibling).toHaveTextContent("1");
  expect(windows.getByText("tasi hali olmagan yoki o'chiq").previousSibling).toHaveTextContent("1");
  expect(windows.getByText("tasida o'quvchi administrator: PC-07")).toBeInTheDocument();
  fireEvent.click(windows.getByLabelText("Dastur o'rnatilmasin"));
  await wait(1_000);
  expect(saved.windows.installs_locked).toBe(false);
  expect(windows.queryByText("Qisman")).toBeNull();
});

test("what is under the lock: a colour, how clear it is, or a picture", async () => {
  vi.mocked(toJpeg).mockResolvedValueOnce(new Uint8Array([255, 216])).mockRejectedValueOnce(new Error("no picture"));
  await open();
  const lock = within(card(/Qulf ekrani/));
  const reset = () => lock.getByRole("button", { name: "Sariq fonga qaytarish" });
  expect(reset()).toBeDisabled();
  fireEvent.click(lock.getByRole("button", { name: "Ko'k" }));
  fireEvent.change(lock.getByLabelText("Shaffoflik"), { target: { value: "40" } });
  await wait(1_000);
  expect(saved.lock).toEqual({ color: "#2438C4", transparency: 40, picture: "" });
  fireEvent.click(lock.getByRole("button", { name: "Rasm" }));
  const choose = async () => {
    fireEvent.change(lock.getByLabelText("Rasm tanlash", { selector: "input" }), { target: { files: [new File(["x"], "a.png")] } });
    await wait(1_000);
  };
  await choose();
  expect(saved.lock.picture).toBe("/9g=");
  await choose();
  expect(lock.getByRole("alert")).toHaveTextContent("Bu rasm to'g'ri kelmadi.");
  expect(saved.lock.picture).toBe("/9g=");
  // The picture comes back when the colour was only tried.
  fireEvent.click(lock.getByRole("button", { name: "Rang" }));
  await wait(1_000);
  expect(saved.lock.picture).toBe("");
  fireEvent.click(lock.getByRole("button", { name: "Rasm" }));
  await wait(1_000);
  expect(saved.lock.picture).toBe("/9g=");
  fireEvent.click(reset());
  await wait(1_000);
  expect(saved.lock).toEqual({ color: "#FFC21A", transparency: 0, picture: "" });
  expect(reset()).toBeDisabled();
});
