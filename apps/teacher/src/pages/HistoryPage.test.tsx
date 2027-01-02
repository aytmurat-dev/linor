import { act, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { afterEach, beforeEach, expect, test, vi } from "vitest";
import type { JournalRow, Sitting, Top, Who } from "../api";
import { itemOf } from "../components/HistoryTables";
import { useStore } from "../store";
import { pc, snapshot } from "../testing";
import { dayStart, daysText, durationText } from "../text";
import { HistoryPage } from "./HistoryPage";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));
vi.mock("@tauri-apps/plugin-dialog", () => ({ save: vi.fn(), open: vi.fn() }));
const { invoke } = await import("@tauri-apps/api/core");
const { save } = await import("@tauri-apps/plugin-dialog");

const MINUTE = 60_000;
// A Tuesday before noon.
vi.useFakeTimers({ toFake: ["Date"], now: new Date(2026, 11, 29, 11, 16) });
const midnight = (back: number) => {
  const now = new Date();
  return new Date(now.getFullYear(), now.getMonth(), now.getDate() - back).getTime();
};
const week = { room_id: "r1", agent_pk: null, student: null, from_ms: midnight(6), to_ms: null };
const today = { ...week, from_ms: midnight(0), to_ms: midnight(-1) };
const start = midnight(0) + 9 * 60 * MINUTE;

const people = {
  pcs: [
    { agent_pk: "a1", pc_name: "PC-01", blocked: 3 },
    { agent_pk: "a2", pc_name: "PC-02", blocked: 0 },
  ],
  students: [
    { student_id: "s1", name: "Aliyev Vali", class: "7-B", blocked: 3 },
    { student_id: "s2", name: "Bekova Guli", class: "8-A", blocked: 0 },
  ],
};
const sitting = (over: Partial<Sitting> = {}): Sitting => ({
  agent_pk: "a1",
  pc_name: "PC-01",
  student_id: "s1",
  name: "Aliyev Vali",
  class: "7-B",
  start_ms: start,
  end_ms: start + 80 * MINUTE,
  open: false,
  sites: 1,
  apps: 0,
  blocked: 2,
  acts: [
    { ts_ms: start, last_ms: start + 78 * MINUTE, kind: "page", name: "a.uz", note: "/dars", count: 9 },
    { ts_ms: start + 20 * MINUTE, last_ms: start + 21 * MINUTE, kind: "dns_block", name: "x.uz", note: "base", count: 2 },
  ],
  more: false,
  opened: [{ ts_ms: start, apps: ["telegram.exe"], sites: ["a.uz"] }],
  ...over,
});
const nameless = sitting({ student_id: null, name: null, class: null, start_ms: start - 60 * MINUTE, end_ms: start - 30 * MINUTE, acts: [] });
const who = (over: Partial<Who> = {}): Who => ({
  student_id: "s2",
  name: "Bekova Guli",
  class: "8-A",
  pcs: ["PC-02"],
  value: 4,
  ...over,
});
const top = (over: Partial<Top> = {}): Top => ({
  name: "a.uz",
  app: false,
  note: null,
  value: 7,
  students: 1,
  who: [who(), who({ student_id: null, name: null, class: null, value: 3 })],
  days: [],
  ...over,
});
const row = (over: Partial<JournalRow> = {}): JournalRow => ({
  id: 1,
  ts_ms: start,
  agent_pk: "a2",
  pc_name: "PC-02",
  kind: "dns_block",
  host: "a.uz",
  detail: '{"rule":"base"}',
  student_id: "s2",
  student: "Bekova Guli",
  ...over,
});
const room = (id: string) => ({ room_id: id, name: id, active: 1, classes: [], online: 0, busy: null });

let answers: Record<string, unknown>;
beforeEach(() => {
  answers = {
    report_people: people,
    report_sittings: [sitting(), nameless],
    report_sites: { no_pages: ["PC-02"], rows: [top()] },
    report_apps: [top({ name: "code.exe", app: true, value: 80 * MINUTE, who: [who({ value: 80 * MINUTE })] })],
    report_blocked: [top({ note: "base" }), top({ name: "game.exe", app: true, note: "d:\\games" })],
    logs_query: { rows: [row()], more: true, max_id: 900 },
  };
  vi.mocked(invoke)
    .mockReset()
    .mockImplementation((name) => Promise.resolve(answers[name]));
  vi.mocked(save).mockReset();
  useStore.setState({ rooms: [room("r1")], selectedRoom: "r1", snapshot: null, notice: null });
});

const button = (name: string | RegExp) => screen.getByRole("button", { name });
const asked = (command: string) => vi.mocked(invoke).mock.calls.filter(([name]) => name === command).map(([, args]) => args);

/** jsdom has no places; the window of what was open needs them. */
const places = () => {
  const at = { left: 300, right: 330, top: 100, bottom: 120, width: 30, height: 20 };
  const view = { left: 0, right: 1400, top: 0, bottom: 800, width: 1400, height: 800 };
  vi.spyOn(Element.prototype, "getBoundingClientRect").mockImplementation(function (this: Element) {
    return (this.getAttribute("role") === "region" ? view : at) as DOMRect;
  });
};
afterEach(() => void vi.restoreAllMocks());

test("the line of a day: a block, its student and everything that was open then", async () => {
  places();
  render(<HistoryPage />);
  const pane = await screen.findByRole("complementary");
  expect(asked("report_people")).toEqual([{ filter: week }]);
  expect(asked("report_sittings")).toEqual([{ filter: today }]);
  // Nothing is chosen: the day in short.
  expect(within(pane).getByRole("heading", { name: "29-dekabr, seshanba" })).toBeInTheDocument();
  expect(within(pane).getByText("1 kompyuterda 1 o'quvchi ishlagan")).toBeInTheDocument();
  expect(within(pane).getByRole("button", { name: /x\.uz.*× 2/ })).toBeInTheDocument();

  const [first] = screen.getAllByRole("button", { name: /^PC-01, a\.uz \(Sayt\), 09:00/ });
  fireEvent.click(first!);
  expect(first).toHaveAttribute("aria-pressed", "true");
  expect(screen.getByRole("heading", { name: "Aliyev Vali" })).toBeInTheDocument();
  expect(screen.getByText("7-B sinf, PC-01")).toBeInTheDocument();
  expect(button(/^09:00\s*a\.uz\/dars/)).toHaveAttribute("aria-pressed", "true");

  const more = button("Shu paytda ochiq: a.uz, Telegram. Taqiqlangan urinish: x.uz");
  expect(more).toHaveTextContent("+1");
  fireEvent.click(more);
  const popup = screen.getByRole("dialog", { name: "Bir vaqtda 2 ta ochiq" });
  expect(popup).toHaveTextContent("Telegram09:00 – 10:20");
  expect(popup).toHaveTextContent("Taqiqlangan urinishx.uz09:20, × 2");
  fireEvent.keyDown(document, { key: "Escape" });
  expect(screen.queryByRole("dialog")).toBeNull();

  // The student and the computer lead to their own history.
  fireEvent.click(button("O'quvchi tarixi"));
  await waitFor(() => expect(asked("report_sittings").at(-1)).toEqual({ filter: { ...week, student: "s1" } }));
  expect(await screen.findByRole("heading", { name: "Aliyev Vali" })).toBeInTheDocument();
  fireEvent.click(await screen.findByRole("button", { name: "PC-01 tarixi" }));
  await waitFor(() => expect(asked("report_sittings").at(-1)).toEqual({ filter: { ...week, agent_pk: "a1" } }));
  expect(await screen.findByText("Oxirgi 7 kunda kim o'tirgan")).toBeInTheDocument();
  fireEvent.click(await screen.findByRole("button", { name: /^09:00 – 10:20\s*Aliyev Vali/ }));
  expect(await screen.findByText("7-B sinf, PC-01")).toBeInTheDocument();
});

test("another day, and the same day again", async () => {
  render(<HistoryPage />);
  await screen.findByRole("complementary");
  fireEvent.click(button("28-dekabr, dushanba"));
  const before = { ...today, from_ms: midnight(1), to_ms: midnight(0) };
  await waitFor(() => expect(asked("report_sittings").at(-1)).toEqual({ filter: before }));
  fireEvent.click(button("Oldingi 7 kun"));
  await waitFor(() => expect(asked("report_sittings").at(-1)).toMatchObject({ filter: { from_ms: midnight(7) } }));
  expect(button("22-dekabr, seshanba")).toHaveAttribute("aria-pressed", "true");
  fireEvent.click(button("Keyingi 7 kun"));
  await waitFor(() => expect(asked("report_sittings").at(-1)).toEqual({ filter: today }));
  expect(button("Keyingi 7 kun")).toBeDisabled();
  const times = asked("report_sittings").length;
  fireEvent.click(button("29-dekabr, seshanba"));
  await waitFor(() => expect(asked("report_sittings")).toHaveLength(times + 1));
  expect(asked("report_people")).toHaveLength(1);
});

test("a long name of a computer keeps its end", async () => {
  const name = "INFORMATIKA-XONASI-KOMPYUTER-03";
  answers.report_people = { ...people, pcs: [{ agent_pk: "a1", pc_name: name, blocked: 0 }] };
  render(<HistoryPage />);
  const pc = await screen.findByRole("button", { name: `${name}: kim o'tirgan` });
  expect(within(pc).getByText("YUTER-03")).toHaveClass("shrink-0");
});

test("a student is found by the name", async () => {
  answers.report_sittings = [sitting(), sitting({ agent_pk: "a2", pc_name: "PC-02", start_ms: start - 90 * MINUTE })];
  render(<HistoryPage />);
  await screen.findByRole("complementary");
  fireEvent.click(button("O'quvchilar"));
  const rows = await screen.findAllByRole("button", { name: "29-dekabr, seshanba" });
  expect(rows.map((row) => row.getAttribute("aria-pressed"))).toEqual(["true", "false"]);
  fireEvent.click(rows[1]!);
  expect(screen.getByText(/^PC-02, 07:30/)).toBeInTheDocument();
  fireEvent.change(screen.getByLabelText("O'quvchi ismi"), { target: { value: "gul" } });
  fireEvent.click(button("Bekova Guli"));
  await waitFor(() => expect(asked("report_sittings").at(-1)).toEqual({ filter: { ...week, student: "s2" } }));
  fireEvent.change(screen.getByLabelText("O'quvchi ismi"), { target: { value: "zzz" } });
  expect(screen.getByText("Bunday o'quvchi topilmadi")).toBeInTheDocument();
});

test("a sitting goes on only while the same student is there", async () => {
  const open = { open: true, end_ms: start + 134 * MINUTE };
  answers.report_sittings = [sitting({ ...open, start_ms: start + 60 * MINUTE }), sitting({ open: true, start_ms: start - 90 * MINUTE })];
  const at = pc({ student: { id: "s1", name: "Aliyev Vali" } });
  useStore.setState({ snapshot: snapshot({ room_id: "r1", pcs: [at] }) });
  render(<HistoryPage />);
  await screen.findByRole("complementary");
  fireEvent.click(button("O'quvchilar"));
  expect(await screen.findAllByText(/^\d\d:\d\d – hozir$/)).toHaveLength(1);
  act(() => useStore.setState({ snapshot: snapshot({ room_id: "r1", pcs: [pc()] }) }));
  expect(screen.queryByText(/– hozir$/)).toBeNull();
});

test("sites, programs and attempts of all or of one", async () => {
  render(<HistoryPage />);
  await screen.findByRole("complementary");
  fireEvent.click(button("Saytlar va dasturlar"));
  expect(await screen.findByText(/taxminiy: PC-02$/)).toBeInTheDocument();
  expect(asked("report_sites")).toEqual([{ filter: week, tzOffsetMin: -new Date().getTimezoneOffset() }]);
  expect(button("a.uz")).toHaveAttribute("aria-pressed", "true");
  expect(button(/^Bekova Guli/)).toHaveTextContent("8-A, PC-024");
  expect(button(/^Ismini kiritmagan/)).toBeDisabled();

  answers.report_sites = { no_pages: [], rows: [top({ who: [], days: [{ day_ms: start, value: 7 }] })] };
  fireEvent.change(screen.getByLabelText("O'quvchi"), { target: { value: "-" } });
  await waitFor(() => expect(asked("report_sites")).toHaveLength(2));
  expect(asked("report_sites").at(-1)).toMatchObject({ filter: { ...week, student: "" } });
  await waitFor(() => expect(screen.queryByRole("columnheader", { name: "O'quvchilar" })).toBeNull());
  fireEvent.change(screen.getByLabelText("O'quvchi"), { target: { value: "" } });

  fireEvent.click(button("Dasturlar"));
  expect((await screen.findAllByText("1 soat 20 daqiqa")).length).toBeGreaterThan(0);
  fireEvent.click(button("Taqiqlangan urinishlar"));
  expect(await screen.findByText("Xona qoidalarida yopiq")).toBeInTheDocument();
  expect(screen.getByText("Ruxsatsiz dastur, d:\\games")).toBeInTheDocument();

  answers.report_blocked = [];
  fireEvent.change(screen.getByLabelText("Kompyuter"), { target: { value: "a2" } });
  expect(await screen.findByText("Taqiqlangan urinish bo'lmagan")).toBeInTheDocument();
  fireEvent.click(button("Filtrni tozalash"));
  await waitFor(() => expect(asked("report_blocked").at(-1)).toMatchObject({ filter: week }));
});

test("all records: one question for a word, and pages that do not move", async () => {
  render(<HistoryPage />);
  await screen.findByRole("complementary");
  fireEvent.click(button("Barcha yozuvlar"));
  const all = { ...week, host: "", group: null, offset: 0, max_id: null };
  await waitFor(() => expect(asked("logs_query")).toEqual([{ filter: all }]));
  fireEvent.click(await screen.findByRole("button", { name: "Eskiroq" }));
  await waitFor(() => expect(asked("logs_query").at(-1)).toEqual({ filter: { ...all, offset: 200, max_id: 900 } }));
  const find = screen.getByLabelText("Sayt yoki dastur nomi");
  for (const value of ["y", "yo", "you "]) fireEvent.change(find, { target: { value } });
  await waitFor(() => expect(asked("logs_query").at(-1)).toEqual({ filter: { ...all, host: "you" } }));
  expect(asked("logs_query")).toHaveLength(3);
  fireEvent.change(screen.getByLabelText("Turi"), { target: { value: "blocks" } });
  await waitFor(() => expect(asked("logs_query").at(-1)).toEqual({ filter: { ...all, host: "you", group: "blocks" } }));
});

test("own dates are asked with the button, and the file has the same filter", async () => {
  render(<HistoryPage />);
  await screen.findByRole("complementary");
  fireEvent.click(button("O'quvchilar"));
  await screen.findByRole("heading", { name: "Aliyev Vali" });
  fireEvent.click(button("Boshqa sanalar"));
  const show = button("Ko'rsatish");
  fireEvent.change(screen.getByLabelText("Sanadan"), { target: { value: "2026-03-05" } });
  fireEvent.change(screen.getByLabelText("Sanagacha"), { target: { value: "2026-03-01" } });
  expect(show).toBeDisabled();
  fireEvent.change(screen.getByLabelText("Sanadan"), { target: { value: "2026-03-01" } });
  expect(asked("report_sittings")).toHaveLength(2);
  fireEvent.click(show);
  const filter = { ...week, student: "s1", from_ms: new Date(2026, 2, 1).getTime(), to_ms: new Date(2026, 2, 2).getTime() };
  await waitFor(() => expect(asked("report_sittings").at(-1)).toEqual({ filter }));
  vi.mocked(save).mockResolvedValueOnce("C:\\t.xlsx");
  fireEvent.click(button("Excel'ga saqlash"));
  await waitFor(() => expect(useStore.getState().notice?.text).toBe("Excel fayli saqlandi"));
  expect(asked("report_export")).toEqual([{ filter, tzOffsetMin: -new Date().getTimezoneOffset(), path: "C:\\t.xlsx" }]);
});

test("a slow answer about another room is dropped", async () => {
  const done: Record<string, (rows: unknown) => void> = {};
  vi.mocked(invoke).mockImplementation((name, args) => {
    const { room_id } = (args as { filter: { room_id: string } }).filter;
    return name === "report_people" ? Promise.resolve(people) : new Promise((answer) => (done[room_id] = answer));
  });
  useStore.setState({ rooms: [room("r1"), room("r2")] });
  render(<HistoryPage />);
  await waitFor(() => expect(done.r1).toBeDefined());
  fireEvent.change(screen.getByLabelText("Xona"), { target: { value: "r2" } });
  await waitFor(() => expect(done.r2).toBeDefined());
  await act(async () => done.r2?.([sitting({ name: "Ikkinchi" })]));
  await act(async () => done.r1?.([sitting({ name: "Birinchi" })]));
  expect(screen.getByText("Ikkinchi, PC-01")).toBeInTheDocument();
  expect(screen.queryByText("Birinchi, PC-01")).toBeNull();
});

test("a room where nobody was", async () => {
  answers.report_people = { pcs: [], students: [] };
  render(<HistoryPage />);
  expect(await screen.findByText("Bu davrda hech kim o'tirmagan")).toBeInTheDocument();
  expect(button("Excel'ga saqlash")).toBeDisabled();
});

test("texts", () => {
  expect(itemOf(row({ kind: "app", host: null, detail: '{"exe":"a.exe","title":"Dars"}' })).name).toBe("a.exe, Dars");
  expect(itemOf(row({ kind: "page", detail: '{"path":"/x/"}' })).name).toBe("a.uz/x");
  expect(itemOf(row({ kind: "app_block", host: null, detail: '{"exe":"D:\\\\O\\\\g.exe"}' }))).toEqual({ name: "g.exe", note: "D:\\O" });
  expect(itemOf(row({ kind: "power", host: null, detail: '{"action":"restart","by":"x"}' })).name).toBe("Qayta yuklash");
  for (const detail of ["null", "5", "{"]) expect(itemOf(row({ host: null, detail })).name).toBe(detail);
  expect(dayStart("")).toBeNull();
  const year = new Date().getFullYear();
  const day = (m: number, d: number, y = year) => new Date(y, m - 1, d, 12).getTime();
  expect(daysText(day(12, 23), day(12, 29))).toBe("23–29-dekabr");
  expect(daysText(day(11, 30), day(12, 29))).toBe("30-noyabr – 29-dekabr");
  expect(daysText(day(3, 1, 2020), day(3, 1, 2020))).toBe("1-mart, 2020");
  expect([1, 60, 125].map((m) => durationText(m * MINUTE))).toEqual(["1 daqiqa", "1 soat", "2 soat 5 daqiqa"]);
});
