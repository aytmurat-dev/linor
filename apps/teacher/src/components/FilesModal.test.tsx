import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { beforeEach, expect, test, vi } from "vitest";
import { pc } from "../testing";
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
  render(<FilesModal collect={collect} targets="all" pcs={pcs} onClose={vi.fn()} />);

beforeEach(() => vi.mocked(invoke).mockReset());

test("chosen files are sent and every computer has its result", async () => {
  vi.mocked(invoke).mockResolvedValue([
    { agent_pk: "a1", error: null, files: 1, skipped: 0, unmarked: 0 },
    { agent_pk: "a2", error: "lan_only", files: 0, skipped: 0, unmarked: 0 },
  ]);
  show(false);
  expect(button("Yuborish")).toBeDisabled();
  fireEvent.click(button("Fayllarni tanlash"));
  expect(await screen.findByText("a.docx")).toBeInTheDocument();
  fireEvent.click(button("Yuborish"));
  expect(await screen.findByRole("row", { name: "PC-01 1 ta fayl" })).toBeInTheDocument();
  expect(screen.getByRole("row", { name: /PC-02 Bu amal faqat mahalliy/ })).toBeInTheDocument();
  expect(invoke).toHaveBeenCalledExactlyOnceWith("files_push", {
    targets: "all",
    paths: ["C:\\dars\\a.docx"],
    folder: "Dars",
  });
});

test("works are collected and their folder opens", async () => {
  vi.mocked(invoke).mockResolvedValue({
    dir: "C:\\Linor\\9\\2026",
    doubled: ["Ali"],
    pcs: [{ agent_pk: "a1", error: null, files: 2, skipped: 3, unmarked: 0 }],
  });
  show(true);
  expect(screen.queryByRole("button", { name: "Papkani ochish" })).toBeNull();
  fireEvent.click(button("Yig'ish"));
  expect(await screen.findByRole("row", { name: "PC-01 2 ta fayl, 3 ta fayl olinmadi" })).toBeInTheDocument();
  expect(invoke).toHaveBeenCalledWith("files_collect", {
    targets: "all",
    folder: "Topshiriq",
    date: expect.stringMatching(/^\d{4}-\d\d-\d\d$/),
  });
  expect(screen.getByRole("alert")).toHaveTextContent("bir nechta kompyuterda: Ali");
  fireEvent.click(button("Papkani ochish"));
  await waitFor(() => expect(invoke).toHaveBeenCalledWith("files_open", { dir: "C:\\Linor\\9\\2026" }));
});
