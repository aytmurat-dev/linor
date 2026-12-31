import { act, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { beforeEach, expect, test, vi } from "vitest";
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
const midnight = (back: number) => {
  const now = new Date();
  return new Date(now.getFullYear(), now.getMonth(), now.getDate() - back).getTime();
};
const week = { room_id: "r1", agent_pk: null, student: null, from_ms: midnight(6), to_ms: null };
const start = midnight(1) + 9 * 60 * MINUTE;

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
    { ts_ms: start + MINUTE, kind: "page", name: "a.uz/dars", count: 1 },
    { ts_ms: start + 2 * MINUTE, kind: "dns_block", name: "x.uz", count: 2 },
  ],
  more: false,
  ...over,
});
const nameless = sitting({ student_id: null, name: null, class: null, start_ms: start - 60 * MINUTE, end_ms: start - 30 * MINUTE });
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
    report_lessons: [
      { lesson_id: "l1", started_ms: start, ended_ms: null, running: true, class: "8-A", who: [who()], sites: [{ site: "a.uz", count: 2 }], blocked: 0 },
    ],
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

test("who sat at a computer and what they did", async () => {
  render(<HistoryPage />);
  // The first computer and the first row are open.
  expect(await screen.findByText("a.uz/dars")).toBeInTheDocument();
  expect(asked("report_people")).toEqual([{ filter: week }]);
  expect(asked("report_sittings")).toEqual([{ filter: { ...week, agent_pk: "a1" } }]);
  expect(screen.getByRole("heading", { name: "PC-01" })).toBeInTheDocument();
  expect(screen.getByText(/, 1 o'quvchi o'tirgan$/)).toBeInTheDocument();
  expect(screen.getByText("1 soat 20 daqiqa")).toBeInTheDocument();
  expect(screen.getByText("x.uz × 2")).toHaveClass("text-danger");
  expect(button("Ismini kiritmagan")).toBeDisabled();

  // The name leads to the student, and the computer back.
  fireEvent.click(button("Aliyev Vali"));
  await waitFor(() => expect(asked("report_sittings").at(-1)).toEqual({ filter: { ...week, student: "s1" } }));
  expect(await screen.findByRole("heading", { name: "Aliyev Vali" })).toBeInTheDocument();
  expect(button("7-B")).toHaveAttribute("aria-pressed", "true");
  fireEvent.change(screen.getByLabelText("O'quvchi ismi"), { target: { value: "gul" } });
  fireEvent.click(button("Bekova Guli"));
  await waitFor(() => expect(asked("report_sittings").at(-1)).toEqual({ filter: { ...week, student: "s2" } }));
  fireEvent.change(screen.getByLabelText("O'quvchi ismi"), { target: { value: "zzz" } });
  expect(screen.getByText("Bunday o'quvchi topilmadi")).toBeInTheDocument();
  const [link] = await screen.findAllByRole("button", { name: "PC-01" });
  fireEvent.click(link!);
  expect(await screen.findByRole("heading", { name: "PC-01" })).toBeInTheDocument();
});

test("a sitting goes on only while the same student is there", async () => {
  answers.report_sittings = [sitting({ open: true }), sitting({ open: true, start_ms: start - 90 * MINUTE })];
  const at = pc({ student: { id: "s1", name: "Aliyev Vali" } });
  useStore.setState({ snapshot: snapshot({ room_id: "r1", pcs: [at] }) });
  render(<HistoryPage />);
  expect(await screen.findAllByText(/hozir/)).toHaveLength(1);
  act(() => useStore.setState({ snapshot: snapshot({ room_id: "r1", pcs: [pc()] }) }));
  expect(screen.queryByText(/hozir/)).toBeNull();
});

test("sites, programs, attempts and lessons of all or of one", async () => {
  render(<HistoryPage />);
  await screen.findByText("a.uz/dars");
  fireEvent.click(button("Saytlar"));
  expect(await screen.findByText(/taxminiy: PC-02$/)).toBeInTheDocument();
  expect(asked("report_sites")).toEqual([{ filter: week, tzOffsetMin: -new Date().getTimezoneOffset() }]);
  fireEvent.click(button("a.uz"));
  expect(button(/^Bekova Guli/)).toHaveTextContent("PC-024");
  expect(button(/^Ismini kiritmagan/)).toBeDisabled();

  answers.report_sites = { no_pages: [], rows: [top({ who: [], days: [{ day_ms: start, value: 7 }] })] };
  fireEvent.change(screen.getByLabelText("O'quvchi"), { target: { value: "-" } });
  await waitFor(() => expect(asked("report_sites")).toHaveLength(2));
  expect(asked("report_sites").at(-1)).toMatchObject({ filter: { ...week, student: "" } });
  await waitFor(() => expect(screen.queryByRole("columnheader", { name: "O'quvchilar" })).toBeNull());
  fireEvent.change(screen.getByLabelText("O'quvchi"), { target: { value: "" } });

  fireEvent.click(button("Dasturlar"));
  expect(await screen.findByText("1 soat 20 daqiqa")).toBeInTheDocument();
  fireEvent.click(button("Taqiqlangan urinishlar"));
  expect(await screen.findByText("Xona qoidalarida yopiq")).toBeInTheDocument();
  expect(screen.getByText("Ruxsatsiz dastur, d:\\games")).toBeInTheDocument();
  fireEvent.click(button("Darslar"));
  expect(await screen.findByText("davom etyapti")).toBeInTheDocument();

  answers.report_blocked = [];
  fireEvent.change(screen.getByLabelText("Kompyuter"), { target: { value: "a2" } });
  fireEvent.click(button("Taqiqlangan urinishlar"));
  expect(await screen.findByText("Taqiqlangan urinish bo'lmagan")).toBeInTheDocument();
  fireEvent.click(button("Filtrni tozalash"));
  await waitFor(() => expect(asked("report_blocked").at(-1)).toMatchObject({ filter: week }));
});

test("all records: one question for a word, and pages that do not move", async () => {
  render(<HistoryPage />);
  await screen.findByText("a.uz/dars");
  fireEvent.click(button("Barcha yozuvlar"));
  const all = { ...week, host: "", group: null, offset: 0, max_id: null };
  await waitFor(() => expect(asked("logs_query")).toEqual([{ filter: all }]));
  fireEvent.click(await screen.findByRole("button", { name: "Eskiroq" }));
  await waitFor(() => expect(asked("logs_query").at(-1)).toEqual({ filter: { ...all, offset: 200, max_id: 900 } }));
  const find = screen.getByLabelText("Sayt yoki dastur nomi");
  for (const value of ["y", "yo", "you "]) fireEvent.change(find, { target: { value } });
  await waitFor(() => expect(asked("logs_query").at(-1)).toEqual({ filter: { ...all, host: "you" } }));
  expect(asked("logs_query")).toHaveLength(3);
  fireEvent.click(within(screen.getByRole("group", { name: "Turi" })).getByRole("button", { name: "Taqiqlangan" }));
  await waitFor(() => expect(asked("logs_query").at(-1)).toEqual({ filter: { ...all, host: "you", group: "blocks" } }));
});

test("own dates are asked with the button, and the file has the same filter", async () => {
  render(<HistoryPage />);
  await screen.findByText("a.uz/dars");
  fireEvent.click(button("Boshqa sanalar"));
  const show = button("Ko'rsatish");
  fireEvent.change(screen.getByLabelText("Sanadan"), { target: { value: "2026-03-05" } });
  fireEvent.change(screen.getByLabelText("Sanagacha"), { target: { value: "2026-03-01" } });
  expect(show).toBeDisabled();
  fireEvent.change(screen.getByLabelText("Sanadan"), { target: { value: "2026-03-01" } });
  expect(asked("report_sittings")).toHaveLength(1);
  fireEvent.click(show);
  const filter = { ...week, agent_pk: "a1", from_ms: new Date(2026, 2, 1).getTime(), to_ms: new Date(2026, 2, 2).getTime() };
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
  expect(screen.getByText("Ikkinchi")).toBeInTheDocument();
  expect(screen.queryByText("Birinchi")).toBeNull();
});

test("a room where nobody was", async () => {
  answers.report_people = { pcs: [], students: [] };
  render(<HistoryPage />);
  expect(await screen.findByText("Bu davrda hech kim o'tirmagan")).toBeInTheDocument();
  expect(asked("report_sittings")).toEqual([]);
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
