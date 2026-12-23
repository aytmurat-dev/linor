import { act, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, expect, test, vi } from "vitest";
import { PollView } from "./PollView";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn(), Channel: vi.fn() }));
const { invoke } = await import("@tauri-apps/api/core");
afterEach(() => void vi.useRealTimers());

test("one option is chosen before the time is over", () => {
  vi.useFakeTimers();
  const poll = { poll_id: "p1", question: "2 + 2?", options: ["3", "4"], ends_ms: Date.now() + 30_000 };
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
