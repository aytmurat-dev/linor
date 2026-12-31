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
const row = (name: string) => screen.getByRole("cell", { name }).closest("tr");
const transfer = (over: Partial<Transfer>): Transfer => ({
  collect: false,
  running: false,
  size: 0,
  bytes: 0,
  folder: "Topshiriq",
  at_ms: lesson.started_ms,
  dir: null,
  doubled: [],
  pcs: [],
  ...over,
});
/** What `files_status` answers, and every other command. */
const answers = (status: Transfer, other: Transfer = status) =>
  vi.mocked(invoke).mockImplementation((command) => {
    if (command === "files_sizes") return Promise.resolve({ "C:\\dars\\a.docx": 310_000 });
    if (command === "files_push" || command === "files_collect") status = other;
    return Promise.resolve(status);
  });

beforeEach(() => vi.mocked(invoke).mockReset());

test("chosen files are sent and every computer has its result", async () => {
  const done = transfer({
    pcs: [
      { agent_pk: "a1", done: true, error: null, files: 1, skipped: 0, unmarked: 0, bytes: 0, left: [] },
      // The connection was lost after two files.
      { agent_pk: "a2", done: true, error: "timeout", files: 2, skipped: 0, unmarked: 0, bytes: 0, left: [] },
    ],
  });
  answers(transfer({}), done);
  show();
  const send = () => button("2 kompyuterga tarqatish");
  expect(send()).toBeDisabled();
  fireEvent.click(button("Fayl tanlash"));
  expect(await screen.findByText("a.docx")).toBeInTheDocument();
  expect(await screen.findByText("310 KB")).toBeInTheDocument();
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
    pcs: [{ agent_pk: "a1", done: true, error: null, files: 2, skipped: 0, unmarked: 0, bytes: 3e6, left: [] }],
  });
  answers(transfer({}), done);
  show();
  expect(screen.queryByRole("button", { name: "Papkani ochish" })).toBeNull();
  fireEvent.click(button("Yig'ish"));
  // One computer is left out.
  fireEvent.click(tile("PC-02"));
  expect(tile("PC-02")).toHaveTextContent("olinmaydi");
  fireEvent.click(button("1 kompyuterdan yig'ish"));
  await waitFor(() => expect(tile("PC-01")).toHaveTextContent("2 ta fayl"));
  expect(invoke).toHaveBeenCalledWith("files_collect", {
    targets: ["a1"],
    folder: "Topshiriq",
    date: expect.stringMatching(/^\d{4}-\d\d-\d\d$/),
    time: "09-05",
  });
  fireEvent.click(button("Papkani ochish"));
  await waitFor(() => expect(invoke).toHaveBeenCalledWith("files_open", { dir: "C:\\Linor\\9\\2026" }));
  // All of it has come: the table is only for those who ask.
  fireEvent.click(button("Natijani ko'rish"));
  expect(row("PC-01")).toHaveTextContent("Tayyor");
  expect(screen.queryByRole("button", { name: "Olinmaganlarni qayta yig'ish" })).toBeNull();
});

test("what has not come is told by student and is collected again", async () => {
  const ali = { id: "s1", name: "Ali", class: null };
  const pcs = [
    pc({ student: ali }),
    pc({ agent_pk: "a2", pc_name: "PC-02", student: ali }),
    pc({ agent_pk: "a3", pc_name: "PC-03" }),
    pc({ agent_pk: "a4", pc_name: "PC-04", online: false, in_lesson: false }),
  ];
  const none = { done: true, error: null, files: 0, skipped: 0, unmarked: 0, bytes: 0, left: [] };
  const first = transfer({
    collect: true,
    dir: "C:\\ishlar",
    doubled: ["Ali"],
    pcs: [
      { ...none, agent_pk: "a1", files: 2, bytes: 3e6 },
      { ...none, agent_pk: "a2", files: 1, bytes: 1e6, skipped: 1, left: [{ name: "vazifa.docx", size: 10, why: "in_use" }] },
      { ...none, agent_pk: "a3" },
    ],
  });
  answers(transfer({}), first);
  render(<FilesPanel snapshot={snapshot({ lesson, pcs })} active />);
  fireEvent.click(button("Yig'ish"));
  fireEvent.click(button("3 kompyuterdan yig'ish"));
  expect(await screen.findByRole("heading", { name: "Ishlar yig'ildi" })).toBeInTheDocument();
  expect(screen.getByText(/2 o'quvchidan 3 ta fayl, 4 MB/)).toBeInTheDocument();
  expect(screen.getByRole("alert")).toHaveTextContent("Ali 2 ta kompyuterda: PC-01, PC-02.");
  expect(row("PC-02")).toHaveTextContent("1 tasi olinmadivazifa.docx boshqa dasturda ochiq turibdi");
  expect(row("PC-03")).toHaveTextContent("Papka bo'shTopshiriq papkasida fayl yo'q");
  expect(row("PC-04")).toHaveTextContent("O'chiq");
  // The ones that are asked again; the first computer keeps its row.
  answers(first, transfer({ collect: true, dir: "C:\\ishlar", pcs: [{ ...none, agent_pk: "a2", files: 2, bytes: 2e6 }, { ...none, agent_pk: "a3" }] }));
  fireEvent.click(button("Olinmaganlarni qayta yig'ish"));
  await waitFor(() => expect(row("PC-02")).toHaveTextContent("Tayyor"));
  expect(invoke).toHaveBeenCalledWith("files_collect", expect.objectContaining({ targets: ["a2", "a3"] }));
  expect(row("PC-01")).toHaveTextContent("Tayyor");
  expect(screen.getByText(/2 o'quvchidan 4 ta fayl, 5 MB/)).toBeInTheDocument();
  fireEvent.click(button("Fayllarga qaytish"));
  expect(button("Natijani ko'rish")).toBeInTheDocument();
});

test("a transfer that is still running is found again and stopped", async () => {
  const pcs = [
    { agent_pk: "a1", done: true, error: null, files: 1, skipped: 0, unmarked: 0, bytes: 0, left: [] },
    { agent_pk: "a2", done: false, error: null, files: 0, skipped: 0, unmarked: 0, bytes: 0, left: [] },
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
