import { t } from "@linor/ui-kit";
import { act, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, beforeEach, expect, test, vi } from "vitest";
import { AssignView } from "./AssignView";
import { PollView } from "./PollView";

beforeEach(() => void vi.useFakeTimers());
afterEach(() => void vi.useRealTimers());

const advance = (ms: number) => act(() => vi.advanceTimersByTime(ms));

test("silence confirms the student", () => {
  const onAnswer = vi.fn();
  render(<AssignView name="Ali" onAnswer={onAnswer} />);
  expect(screen.getByText(t("login.are_you", { name: "Ali" }))).toBeInTheDocument();
  fireEvent.click(screen.getByRole("button", { name: t("login.no") }));
  expect(onAnswer).toHaveBeenLastCalledWith(false);
  advance(29_999);
  expect(onAnswer).toHaveBeenCalledOnce();
  advance(1);
  expect(onAnswer).toHaveBeenLastCalledWith(true);
});

const poll = {
  poll_id: "p",
  question: "2 + 2?",
  options: ["3", "4"],
  duration_s: 20,
  left_ms: 10_000,
};

test("sends the chosen option", () => {
  const onAnswer = vi.fn();
  render(<PollView poll={poll} onAnswer={onAnswer} />);
  const send = screen.getByRole("button", { name: t("poll.send") });
  expect(send).toBeDisabled();
  fireEvent.click(screen.getByLabelText("4"));
  fireEvent.click(send);
  expect(onAnswer).toHaveBeenCalledExactlyOnceWith("p", 1);
});

test("the time runs out", () => {
  const onAnswer = vi.fn();
  render(<PollView poll={poll} onAnswer={onAnswer} />);
  advance(4_000);
  expect(screen.getByText(t("poll.left", { seconds: 6 }))).toBeInTheDocument();
  expect(onAnswer).not.toHaveBeenCalled();
  advance(6_000);
  expect(onAnswer).toHaveBeenCalledWith("p", null);
});
