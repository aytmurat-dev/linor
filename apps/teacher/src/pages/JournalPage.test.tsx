import { act, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { beforeEach, expect, test, vi } from "vitest";
import type { JournalRow } from "../api";
import { useStore } from "../store";
import { dayStart, detailText, JournalPage } from "./JournalPage";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));
const { invoke } = await import("@tauri-apps/api/core");

const row = (over: Partial<JournalRow> = {}): JournalRow => ({
  id: 1,
  ts_ms: 0,
  pc_name: "PC-01",
  kind: "dns_block",
  host: "a.uz",
  detail: '{"rule":"base"}',
  student: null,
  ...over,
});
const none = { room_id: "r1", agent_pk: null, from_ms: null, to_ms: null, group: null, host: "", offset: 0, max_id: null };

beforeEach(() => {
  useStore.setState({ rooms: [{ room_id: "r1", name: "9-xona", active: 1, classes: [], online: 0, busy: null }], selectedRoom: "r1" });
  vi.mocked(invoke)
    .mockReset()
    .mockResolvedValue({ rows: [row()], more: true, pcs: [{ agent_pk: "a1", pc_name: "PC-01" }], max_id: 900 });
});

test("filters and pages", async () => {
  render(<JournalPage />);
  expect(await screen.findByText("Xona qoidalarida bloklangan")).toBeInTheDocument();
  expect(invoke).toHaveBeenLastCalledWith("logs_query", { filter: none });
  fireEvent.click(screen.getByRole("button", { name: "Eskiroq" }));
  await waitFor(() =>
    expect(invoke).toHaveBeenLastCalledWith("logs_query", { filter: { ...none, offset: 200, max_id: 900 } }),
  );
  await waitFor(() => expect(screen.getByRole("button", { name: "Yangiroq" })).toBeEnabled());

  const fill = (label: string, value: string) =>
    fireEvent.change(screen.getByLabelText(label), { target: { value } });
  fill("Kompyuter", "a1");
  fill("Sanadan", "2026-03-01");
  fill("Sanagacha", "2026-03-01");
  fill("Sayt nomi", " a.uz ");
  // Every question is audited, so typing asks nothing.
  expect(invoke).toHaveBeenCalledTimes(2);
  fireEvent.click(screen.getByRole("button", { name: "Ko'rsatish" }));
  await waitFor(() => expect(invoke).toHaveBeenCalledTimes(3));
  // A kind of the events is one press.
  fireEvent.click(screen.getByRole("button", { name: "Bloklar" }));
  const from = new Date(2026, 2, 1).getTime();
  const to = new Date(2026, 2, 2).getTime();
  await waitFor(() =>
    expect(invoke).toHaveBeenLastCalledWith("logs_query", {
      filter: { ...none, agent_pk: "a1", from_ms: from, to_ms: to, group: "blocks", host: "a.uz" },
    }),
  );
});

test("a slow answer about another room is dropped", async () => {
  const pages: Record<string, (page: unknown) => void> = {};
  vi.mocked(invoke).mockImplementation(
    (_, args) => new Promise((done) => (pages[(args as { filter: { room_id: string } }).filter.room_id] = done)),
  );
  useStore.setState({
    rooms: ["r1", "r2"].map((id) => ({ room_id: id, name: id, active: 1, classes: [], online: 0, busy: null })),
  });
  render(<JournalPage />);
  fireEvent.change(screen.getByLabelText("Xona"), { target: { value: "r2" } });
  const page = (host: string) => ({ rows: [row({ host })], more: false, pcs: [], max_id: 1 });
  await act(async () => pages.r2?.(page("second.uz")));
  await act(async () => pages.r1?.(page("first.uz")));
  expect(screen.getByText("second.uz")).toBeInTheDocument();
  expect(screen.queryByText("first.uz")).toBeNull();
});

test("details", () => {
  expect(detailText(row({ kind: "app", detail: '{"exe":"a.exe","title":"Dars"}' }))).toBe("a.exe - Dars");
  expect(detailText(row({ kind: "power", detail: '{"action":"restart","by":"x"}' }))).toBe("Qayta yuklash");
  expect(detailText(row({ kind: "dns_ok", detail: null }))).toBe("");
  expect(detailText(row({ detail: "null" }))).toBe("null");
  expect(detailText(row({ detail: "5" }))).toBe("5");
  expect(dayStart("")).toBeNull();
});
