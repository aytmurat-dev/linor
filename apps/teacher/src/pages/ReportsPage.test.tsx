import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { beforeEach, expect, test, vi } from "vitest";
import { useStore } from "../store";
import { ReportsPage } from "./ReportsPage";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));
vi.mock("@tauri-apps/plugin-dialog", () => ({ save: vi.fn(), open: vi.fn() }));
const { invoke } = await import("@tauri-apps/api/core");
const { save } = await import("@tauri-apps/plugin-dialog");

const midnight = (back: number) => {
  const now = new Date();
  return new Date(now.getFullYear(), now.getMonth(), now.getDate() - back).getTime();
};
const week = { room_id: "r1", agent_pk: null, from_ms: midnight(6), to_ms: null };
const answers: Record<string, unknown> = {
  report_pcs: [{ agent_pk: "a1", pc_name: "PC-01" }],
  report_top_sites: { pages: false, rows: [{ site: "a.uz", count: 7 }] },
  report_blocked: [{ host: "b.uz", pc_name: "PC-01", count: 3 }],
  report_apps: [{ exe: "code.exe", ms: 90_000 }],
  report_lessons: [
    { lesson_id: "l1", started_ms: 0, ended_ms: null, pcs: 12, sites: [{ site: "c.uz", count: 2 }], blocked: 5 },
  ],
  report_applocker: [],
};
const reports = () => vi.mocked(invoke).mock.calls.filter(([c]) => c !== "report_pcs");

beforeEach(() => {
  useStore.setState({ rooms: [{ room_id: "r1", name: "9-xona", active: 1, classes: [], online: 0, busy: null }], selectedRoom: "r1" });
  vi.mocked(invoke)
    .mockReset()
    .mockImplementation((command) => Promise.resolve(answers[command]));
});

test("every report has its table", async () => {
  render(<ReportsPage />);
  expect(await screen.findByText("a.uz")).toBeInTheDocument();
  expect(screen.getByText(/DNS so'rovlaridan/)).toBeInTheDocument();
  expect(reports()).toEqual([["report_top_sites", { filter: week }]]);
  const tab = (name: string) => fireEvent.click(screen.getByRole("tab", { name }));
  tab("Bloklangan urinishlar");
  expect(await screen.findByText("b.uz")).toBeInTheDocument();
  expect(screen.queryByText("a.uz")).toBeNull();
  tab("Dasturlarda o'tgan vaqt");
  expect(await screen.findByText("1.5")).toBeInTheDocument();
  tab("Darslar");
  expect(await screen.findByText("c.uz (2)")).toBeInTheDocument();
  expect(screen.getByText("Tugash vaqti noma'lum")).toBeInTheDocument();
  tab("AppLocker");
  expect(await screen.findByText("Yozuv topilmadi.")).toBeInTheDocument();
});

test("filters and export", async () => {
  render(<ReportsPage />);
  await screen.findByText("a.uz");
  await screen.findByRole("option", { name: "PC-01" });
  const fill = (label: string, value: string) =>
    fireEvent.change(screen.getByLabelText(label), { target: { value } });
  fill("Kompyuter", "a1");
  await waitFor(() =>
    expect(invoke).toHaveBeenLastCalledWith("report_top_sites", { filter: { ...week, agent_pk: "a1" } }),
  );
  // Typing own dates asks nothing.
  const before = reports().length;
  fireEvent.click(screen.getByRole("button", { name: "Boshqa sanalar" }));
  fill("Sanadan", "2026-03-01");
  fill("Sanagacha", "2026-03-01");
  expect(reports()).toHaveLength(before);
  expect(screen.queryByText("a.uz")).toBeNull();
  await waitFor(() => expect(screen.getByRole("button", { name: "Ko'rsatish" })).toBeEnabled());
  fireEvent.click(screen.getByRole("button", { name: "Ko'rsatish" }));
  const filter = {
    room_id: "r1",
    agent_pk: "a1",
    from_ms: new Date(2026, 2, 1).getTime(),
    to_ms: new Date(2026, 2, 2).getTime(),
  };
  await waitFor(() => expect(invoke).toHaveBeenLastCalledWith("report_top_sites", { filter }));

  vi.mocked(save).mockResolvedValueOnce(null).mockResolvedValueOnce("D:\\h.xlsx");
  const press = () => fireEvent.click(screen.getByRole("button", { name: "Excel fayliga saqlash" }));
  press();
  await waitFor(() => expect(save).toHaveBeenCalledTimes(1));
  press();
  const tzOffsetMin = -new Date().getTimezoneOffset();
  await waitFor(() =>
    expect(invoke).toHaveBeenLastCalledWith("report_export", { filter, tzOffsetMin, path: "D:\\h.xlsx" }),
  );
});
