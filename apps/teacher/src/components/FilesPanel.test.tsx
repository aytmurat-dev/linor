import { act, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { beforeEach, expect, test, vi } from "vitest";
import { pc, snapshot } from "../testing";
import type { Transfer } from "../api";
import { FilesPanel } from "./FilesPanel";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));
let drop: (paths: string[]) => void;
vi.mock("@tauri-apps/api/webview", () => ({
  getCurrentWebview: () => ({
    onDragDropEvent: (f: (event: object) => void) => {
      drop = (paths) => f({ payload: { type: "drop", paths } });
      return Promise.resolve(() => undefined);
    },
  }),
}));
vi.mock("@tauri-apps/plugin-dialog", () => ({
  save: vi.fn(),
  open: vi.fn(() => Promise.resolve(["C:\\dars\\a.docx"])),
}));
const { invoke } = await import("@tauri-apps/api/core");

const button = (name: string) => screen.getByRole("button", { name });
const pcs = [pc(), pc({ agent_pk: "a2", pc_name: "PC-02" })];
const lesson = { lesson_id: "l", mine: true, owner_name: null, started_ms: new Date(2026, 1, 3, 9, 5).getTime(), class: null, asks: null };
const show = () => render(<FilesPanel snapshot={snapshot({ lesson, pcs })} active />);
const tile = (name: string) => screen.getByRole("button", { name: new RegExp(`^${name}`) });
const transfer = (over: Partial<Transfer>): Transfer => ({
  collect: false,
  running: false,
  size: 0,
  bytes: 0,
  dir: null,
  doubled: [],
  pcs: [],
  ...over,
});
/** What `files_status` answers, and every other command. */
const answers = (status: Transfer, other: Transfer = status) =>
  vi.mocked(invoke).mockImplementation((command) => {
    if (command === "files_push" || command === "files_collect") status = other;
    return Promise.resolve(status);
  });

beforeEach(() => vi.mocked(invoke).mockReset());

test("chosen files are sent and every computer has its result", async () => {
  const done = transfer({
    pcs: [
      { agent_pk: "a1", done: true, error: null, files: 1, skipped: 0, unmarked: 0 },
      // The connection was lost after two files.
      { agent_pk: "a2", done: true, error: "timeout", files: 2, skipped: 0, unmarked: 0 },
    ],
  });
  answers(transfer({}), done);
  show();
  const send = () => button("2 ta kompyuterga tarqatish");
  expect(send()).toBeDisabled();
  fireEvent.click(button("Fayllarni tanlash"));
  expect(await screen.findByText("a.docx")).toBeInTheDocument();
  // The same file again, and one that is not wanted.
  act(() => drop(["C:\\dars\\a.docx", "C:\\dars\\b.docx"]));
  fireEvent.click(button("O'chirish: b.docx"));
  fireEvent.click(send());
  await waitFor(() => expect(tile("PC-01")).toHaveTextContent("1 ta fayl"));
  expect(tile("PC-02")).toHaveTextContent(/2 ta fayl, .*javob bermadi/i);
  expect(screen.getByRole("status")).toHaveTextContent("2 ta kompyuterdan 1 tasiga yetib bordi.");
  expect(invoke).toHaveBeenCalledWith("files_push", {
    targets: "all",
    paths: ["C:\\dars\\a.docx"],
    folder: "Dars",
  });
});

test("works are collected and their folder opens", async () => {
  const done = transfer({
    collect: true,
    dir: "C:\\Linor\\9\\2026",
    doubled: ["Ali"],
    pcs: [{ agent_pk: "a1", done: true, error: null, files: 2, skipped: 3, unmarked: 0 }],
  });
  answers(transfer({}), done);
  show();
  expect(screen.queryByRole("button", { name: "Papkani ochish" })).toBeNull();
  fireEvent.click(button("Ishlarni yig'ish"));
  // One computer is left out.
  fireEvent.click(tile("PC-02"));
  expect(tile("PC-02")).toHaveTextContent("olinmaydi");
  fireEvent.click(button("1 ta kompyuterdan yig'ish"));
  await waitFor(() => expect(tile("PC-01")).toHaveTextContent("2 ta fayl, 3 ta fayl olinmadi"));
  expect(invoke).toHaveBeenCalledWith("files_collect", {
    targets: ["a1"],
    folder: "Topshiriq",
    date: expect.stringMatching(/^\d{4}-\d\d-\d\d$/),
    time: "09-05",
  });
  expect(screen.getByRole("alert")).toHaveTextContent("bir nechta kompyuterda: Ali");
  fireEvent.click(button("Papkani ochish"));
  await waitFor(() => expect(invoke).toHaveBeenCalledWith("files_open", { dir: "C:\\Linor\\9\\2026" }));
});

test("a transfer that is still running is found again and stopped", async () => {
  const pcs = [
    { agent_pk: "a1", done: true, error: null, files: 1, skipped: 0, unmarked: 0 },
    { agent_pk: "a2", done: false, error: null, files: 0, skipped: 0, unmarked: 0 },
  ];
  answers(transfer({ running: true, size: 10e6, bytes: 15e6, pcs }));
  show();
  expect(await screen.findByText("Tayyor: 1 / 2, 15 MB uzatildi")).toBeInTheDocument();
  expect(screen.getByRole("progressbar")).toHaveAttribute("value", "15000000");
  expect(tile("PC-02")).toHaveTextContent("navbatda");
  expect(tile("PC-02")).toBeDisabled();
  fireEvent.click(button("To'xtatish"));
  await waitFor(() => expect(invoke).toHaveBeenCalledWith("files_cancel"));
});
