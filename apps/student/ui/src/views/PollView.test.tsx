import { act, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, beforeEach, expect, test, vi } from "vitest";
import type { Poll } from "../api";
import { PollView } from "./PollView";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn(), Channel: vi.fn() }));
const { invoke } = await import("@tauri-apps/api/core");
beforeEach(() => void vi.mocked(invoke).mockReset());
afterEach(() => void vi.useRealTimers());

const question: Omit<Poll, "ends_ms"> = { poll_id: "p1", question: "2 + 2?", options: ["3", "4"], state: "open", answer: null };

test("one option is chosen before the time is over", () => {
  vi.useFakeTimers();
  const poll = { ...question, ends_ms: Date.now() + 30_000 };
  render(<PollView poll={poll} />);
  expect(screen.getByRole("timer")).toHaveTextContent("30");
  act(() => vi.advanceTimersByTime(5000));
  expect(screen.getByRole("timer")).toHaveTextContent("25");
  const send = screen.getByRole("button", { name: "Javob berish" });
  expect(send).toBeDisabled();
  fireEvent.click(screen.getByLabelText("4"));
  fireEvent.click(send);
  expect(invoke).toHaveBeenCalledExactlyOnceWith("poll_answer", { pollId: "p1", option: 1 });
});

test("what became of the question is said for four seconds", () => {
  vi.useFakeTimers();
  const poll = { ...question, ends_ms: Date.now() + 10_000 };
  const { unmount } = render(<PollView poll={{ ...poll, state: "sent", answer: 1 }} />);
  expect(screen.getByText("B")).toBeInTheDocument();
  expect(screen.getByText("Javobingiz yuborildi")).toBeInTheDocument();
  expect(screen.queryByRole("radio")).toBeNull();
  act(() => vi.advanceTimersByTime(4_000));
  expect(invoke).toHaveBeenCalledExactlyOnceWith("poll_close", { pollId: "p1" });
  unmount();

  vi.mocked(invoke).mockReset();
  const lost = { ...question, ends_ms: Date.now() + 10_000, state: "lost" as const };
  const { rerender } = render(<PollView poll={lost} />);
  expect(screen.getByText("Aloqa uzildi")).toBeInTheDocument();
  // The agent may still come back and ask again.
  act(() => vi.advanceTimersByTime(13_000));
  expect(invoke).not.toHaveBeenCalled();
  rerender(<PollView poll={{ ...lost, state: "over" }} />);
  expect(screen.getByText("Vaqt tugadi")).toBeInTheDocument();
  expect(screen.getByRole("timer")).toHaveTextContent("0 soniya");
});
