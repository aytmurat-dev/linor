import { act, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, beforeEach, expect, test, vi } from "vitest";
import { NoticeView } from "./NoticeView";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn(), Channel: vi.fn() }));
const { invoke } = await import("@tauri-apps/api/core");

beforeEach(() => {
  vi.useFakeTimers();
  vi.mocked(invoke).mockReset();
});
afterEach(() => void vi.useRealTimers());

const usual = { seq: 7, params: {}, duration_s: 8, ends_ms: null, folder: null };

test("a countdown runs and says where to save the work", () => {
  const params = { seconds: "30", folder: "Linor - saqlanadigan fayllar" };
  const notice = { ...usual, code: "power_restart", params, ends_ms: Date.now() + 30_000 };
  const { rerender } = render(<NoticeView notice={notice} />);
  expect(screen.getByText("30 soniyadan keyin qayta yuklanadi")).toBeInTheDocument();
  expect(screen.getByText('Ishingizni "Linor - saqlanadigan fayllar" papkasiga saqlang.')).toBeInTheDocument();
  act(() => vi.advanceTimersByTime(5_000));
  expect(screen.getByText("25 soniyadan keyin qayta yuklanadi")).toBeInTheDocument();
  rerender(<NoticeView notice={{ ...notice, code: "power_shutdown", params: { seconds: "30" } }} />);
  expect(screen.getByText("Ochiq ishlaringizni saqlang.")).toBeInTheDocument();
});

test("a notice closes by itself; a new one has its own time", () => {
  const { rerender } = render(<NoticeView notice={{ ...usual, code: "hand_up" }} />);
  expect(screen.getByText("Qo'lingiz ko'tarildi")).toBeInTheDocument();
  act(() => vi.advanceTimersByTime(7_000));
  rerender(<NoticeView notice={{ ...usual, seq: 8, code: "app_blocked", params: { app: "telegram.exe" } }} />);
  expect(screen.getByText("Telegram ochilmadi")).toBeInTheDocument();
  act(() => vi.advanceTimersByTime(7_000));
  expect(invoke).not.toHaveBeenCalled();
  act(() => vi.advanceTimersByTime(1_000));
  expect(invoke).toHaveBeenCalledExactlyOnceWith("close_notice", { seq: 8 });
});

test("files of the teacher open their folder", () => {
  const params = { folder: "3-vazifa", name: "a.docx", count: "1" };
  const notice = { ...usual, code: "file_received", params, folder: "C:\\x" };
  const { rerender } = render(<NoticeView notice={notice} />);
  expect(screen.getByText("3-vazifa: a.docx")).toBeInTheDocument();
  rerender(<NoticeView notice={{ ...notice, params: { ...params, count: "2" } }} />);
  expect(screen.getByText("3-vazifa: 2 ta fayl")).toBeInTheDocument();
  fireEvent.click(screen.getByRole("button", { name: "Ochish" }));
  expect(invoke).toHaveBeenCalledExactlyOnceWith("open_folder");
});
