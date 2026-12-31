import { t } from "@linor/ui-kit";
import { act, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, beforeEach, expect, test, vi } from "vitest";
vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn(), Channel: vi.fn() }));
import { MessageView } from "./MessageView";

beforeEach(() => void vi.useFakeTimers());
afterEach(() => void vi.useRealTimers());

const advance = (ms: number) => act(() => vi.advanceTimersByTime(ms));

test("shows the text and closes with the button", () => {
  const onClose = vi.fn();
  render(<MessageView message={{ seq: 1, text: "Salom", duration_s: 0, teacher: "Dilnoza" }} onClose={onClose} />);
  expect(screen.getByText("Salom")).toBeInTheDocument();
  expect(screen.getByText("Dilnoza")).toBeInTheDocument();
  advance(3_600_000);
  expect(onClose).not.toHaveBeenCalled();
  fireEvent.click(screen.getByRole("button", { name: t("common.close") }));
  expect(onClose).toHaveBeenCalledExactlyOnceWith(1);
});

test("closes when the time is over; a new message starts it again", () => {
  const onClose = vi.fn();
  const view = (seq: number) => (
    <MessageView message={{ seq, text: "A", duration_s: 5, teacher: "" }} onClose={onClose} />
  );
  const { rerender } = render(view(1));
  advance(4_000);
  expect(screen.getByText("1 soniyadan keyin o'zi yopiladi")).toBeInTheDocument();
  rerender(view(2));
  advance(4_999);
  expect(onClose).not.toHaveBeenCalled();
  advance(1);
  expect(onClose).toHaveBeenCalledExactlyOnceWith(2);
});
