import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { beforeEach, expect, test, vi } from "vitest";
import { pc } from "../testing";
import type { Transfer } from "../api";
import { FilesModal } from "./FilesModal";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));
vi.mock("@tauri-apps/plugin-dialog", () => ({
  save: vi.fn(),
  open: vi.fn(() => Promise.resolve(["C:\\dars\\a.docx"])),
}));
const { invoke } = await import("@tauri-apps/api/core");

const button = (name: string) => screen.getByRole("button", { name });
const pcs = [pc(), pc({ agent_pk: "a2", pc_name: "PC-02" })];
const show = (collect: boolean) =>
  render(
    <FilesModal
      collect={collect}
      targets="all"
      pcs={pcs}
      startedMs={new Date(2026, 1, 3, 9, 5).getTime()}
      onClose={vi.fn()}
    />,
  );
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
      { agent_pk: "a2", done: true, error: "lan_only", files: 0, skipped: 0, unmarked: 0 },
      { agent_pk: "a3", done: true, error: "timeout", files: 2, skipped: 0, unmarked: 0 },
    ],
  });
  answers(transfer({}), done);
  show(false);
  expect(button("Yuborish")).toBeDisabled();
  fireEvent.click(button("Fayllarni tanlash"));
  expect(await screen.findByText("a.docx")).toBeInTheDocument();
  fireEvent.click(button("Yuborish"));
  expect(await screen.findByRole("row", { name: "PC-01 1 ta fayl" })).toBeInTheDocument();
  expect(screen.getByRole("row", { name: /PC-02 Bu amal faqat mahalliy/ })).toBeInTheDocument();
  // The connection was lost after two files.
  expect(screen.getByRole("row", { name: /^a3 2 ta fayl, / })).toBeInTheDocument();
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
  show(true);
  expect(screen.queryByRole("button", { name: "Papkani ochish" })).toBeNull();
  fireEvent.click(button("Yig'ish"));
  expect(await screen.findByRole("row", { name: "PC-01 2 ta fayl, 3 ta fayl olinmadi" })).toBeInTheDocument();
  expect(invoke).toHaveBeenCalledWith("files_collect", {
    targets: "all",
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
  // The window of the works shows the files that are being sent.
  show(true);
  expect(await screen.findByRole("dialog", { name: "Fayl tarqatish" })).toBeInTheDocument();
  expect(screen.getByText("Tayyor: 1 / 2, 15 MB uzatildi")).toBeInTheDocument();
  expect(screen.getByRole("progressbar")).toHaveAttribute("value", "15000000");
  expect(screen.getByRole("row", { name: "PC-02 navbatda" })).toBeInTheDocument();
  expect(button("Uzatilmoqda...")).toBeDisabled();
  fireEvent.click(button("To'xtatish"));
  await waitFor(() => expect(invoke).toHaveBeenCalledWith("files_cancel"));
});
