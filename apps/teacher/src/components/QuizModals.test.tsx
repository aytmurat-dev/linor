import { act, fireEvent, render, screen, within } from "@testing-library/react";
import { beforeEach, expect, test, vi } from "vitest";
import type { QuizInfo } from "../api";
import { pc, snapshot } from "../testing";
import { PcCard } from "./PcCard";
import { QuizModal, QuizProgress, QuizResults } from "./QuizModals";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn(), Channel: vi.fn() }));
const { invoke } = await import("@tauri-apps/api/core");

const answers: Record<string, unknown> = {};
beforeEach(() => {
  answers.quiz_past = [];
  vi.mocked(invoke).mockReset().mockImplementation((cmd) => Promise.resolve(answers[cmd]));
});

const button = (name: string) => screen.getByRole("button", { name });
/** The question stands over the page. */
const answer = (name: string) => fireEvent.click(within(screen.getByRole("dialog")).getByRole("button", { name }));
const type = (label: string, value: string) => fireEvent.change(screen.getByLabelText(label), { target: { value } });

const pcs = [pc(), pc({ agent_pk: "a2", pc_name: "PC-02", online: false, connected: false, in_lesson: false })];
const room = snapshot({ pcs });
const question = { text: "2 + 2?", options: ["3", "4"], correct: 1, duration_s: 30 };
const quiz = (over: Partial<QuizInfo> = {}): QuizInfo => ({
  title: "Test",
  at: 0,
  count: 2,
  question,
  ends_ms: Date.now() + 30_000,
  running: true,
  sent: 3,
  waiting: false,
  answers: { a1: 1 },
  ...over,
});

test("a question is ready when everything is filled in", async () => {
  answers.quiz_list = [];
  const start = vi.fn();
  render(<QuizModal snapshot={room} onStart={start} />);
  await act(async () => undefined);
  expect(button("1 ta kompyuterda boshlash")).toBeDisabled();
  type("Savol", "2 + 2?");
  type("A variant", "3");
  type("B variant", "4");
  fireEvent.click(button("Variant qo'shish"));
  expect(button("1 ta kompyuterda boshlash")).toBeDisabled();
  type("C variant", "5");
  fireEvent.click(button("C to'g'ri javob"));
  // The right answer moves together with its option.
  fireEvent.click(button("A variantni o'chirish"));
  type("Vaqt, soniya (10-600)", "9");
  expect(button("1 ta kompyuterda boshlash")).toBeDisabled();
  type("Vaqt, soniya (10-600)", "20");
  expect(button("Saqlash")).toBeDisabled();
  fireEvent.click(button("1 ta kompyuterda boshlash"));
  const questions = [{ text: "2 + 2?", options: ["4", "5"], correct: 1, duration_s: 20 }];
  expect(start).toHaveBeenCalledExactlyOnceWith({ title: "", questions });
});

test("a saved test is changed and saved again", async () => {
  answers.quiz_list = [{ name: "kasrlar", title: "Kasrlar", count: 1 }];
  answers.quiz_load = { title: "Kasrlar", questions: [question] };
  answers.quiz_save = "kasrlar";
  render(<QuizModal snapshot={room} onStart={vi.fn()} />);
  await screen.findByRole("option", { name: "Kasrlar (1)" });
  await act(() => type("Saqlangan testlar", "kasrlar"));
  expect(button("B to'g'ri javob")).toHaveAttribute("aria-pressed", "true");
  fireEvent.click(button("Savol qo'shish"));
  expect(button("Saqlash")).toBeDisabled();
  fireEvent.click(button("Savolni o'chirish"));
  await act(() => fireEvent.click(button("Saqlash")));
  expect(invoke).toHaveBeenCalledWith("quiz_save", { name: "kasrlar", quiz: answers.quiz_load });
});

test("questions that are not saved are lost only after an answer", async () => {
  answers.quiz_list = [{ name: "kasrlar", title: "Kasrlar", count: 1 }];
  answers.quiz_load = { title: "Kasrlar", questions: [question] };
  render(<QuizModal snapshot={room} onStart={vi.fn()} />);
  await screen.findByRole("option", { name: "Kasrlar (1)" });
  type("Savol", "3 + 3?");
  type("Saqlangan testlar", "kasrlar");
  expect(invoke).not.toHaveBeenCalledWith("quiz_load", expect.anything());
  answer("Bekor qilish");
  expect(screen.getByLabelText("Savol")).toHaveValue("3 + 3?");
  type("Saqlangan testlar", "kasrlar");
  await act(() => answer("Saqlamasdan chiqish"));
  expect(screen.getByLabelText("Savol")).toHaveValue("2 + 2?");
  // Nothing has changed since: no question.
  await act(() => type("Saqlangan testlar", ""));
  expect(screen.getByLabelText("Savol")).toHaveValue("");
});

test("answers while they come", () => {
  const { rerender } = render(<QuizProgress pcs={pcs} quiz={quiz()} />);
  expect(screen.getByText("Javob berdi: 1 / 3")).toBeInTheDocument();
  const tiles = within(screen.getByRole("group", { name: "Javoblar" }));
  expect(tiles.getByText("PC-01").closest("div")).toHaveTextContent("PC-01B");
  expect(tiles.getByText("PC-02").closest("div")).toHaveTextContent("O'chiq");
  fireEvent.click(button("Keyingi savol"));
  expect(invoke).toHaveBeenCalledWith("quiz_next", { at: 0 });
  expect(button("Keyingi savol")).toBeDisabled();
  rerender(<QuizProgress pcs={pcs} quiz={quiz({ at: 1, count: 3 })} />);
  expect(button("Keyingi savol")).toBeEnabled();
  fireEvent.click(button("Tugatish"));
  expect(invoke).not.toHaveBeenCalledWith("quiz_stop");
  answer("Bekor qilish");
  rerender(<QuizProgress pcs={pcs} quiz={quiz({ at: 1 })} />);
  expect(screen.queryByRole("button", { name: "Keyingi savol" })).not.toBeInTheDocument();
});

test("the table at the end", async () => {
  answers.quiz_results = {
    title: "Test",
    questions: [question, { ...question, correct: null }],
    rows: [{ name: "Ali", class: "5-A", answers: [1, null], score: 1 }],
  };
  render(<QuizResults />);
  const row = (await screen.findByRole("rowheader", { name: "Ali" })).closest("tr");
  expect(row).toHaveTextContent("Ali5-AB ✓–1");
  expect(invoke).toHaveBeenCalledWith("quiz_results", { runId: null });
  await act(() => fireEvent.click(button("Yangi so'rovnoma")));
  expect(invoke).toHaveBeenCalledWith("quiz_close");
});

test("an earlier test is opened and deleted only after a question", async () => {
  answers.quiz_list = [];
  answers.quiz_past = [{ run_id: "q1", title: "Kasrlar", started_ms: 0 }];
  answers.quiz_results = { title: "Kasrlar", questions: [question], rows: [] };
  render(<QuizModal snapshot={room} onStart={vi.fn()} />);
  await screen.findByRole("option", { name: /Kasrlar/ });
  await act(() => type("O'tgan testlar natijalari", "q1"));
  expect(invoke).toHaveBeenCalledWith("quiz_results", { runId: "q1" });
  fireEvent.click(button("Natijalarni o'chirish"));
  expect(invoke).not.toHaveBeenCalledWith("quiz_delete", { runId: "q1" });
  await act(() => answer("Natijalarni o'chirish"));
  expect(invoke).toHaveBeenCalledWith("quiz_delete", { runId: "q1" });
  expect(button("1 ta kompyuterda boshlash")).toBeInTheDocument();
});

test("the answer is on the card", () => {
  const card = (info: QuizInfo) => (
    <PcCard
      pc={pc()}
      quiz={info}
      look={{ app: true, site: true, lens: false }}
      selected={false}
      onPick={vi.fn()}
      onOpen={vi.fn()}
      onHelp={vi.fn()}
      onSites={vi.fn()}
    />
  );
  const { rerender } = render(card(quiz()));
  expect(screen.getByText("Javob: B ✓").parentElement).toHaveClass("bg-green");
  rerender(card(quiz({ answers: { a1: 0 } })));
  expect(screen.getByText("Javob: A ✗").parentElement).toHaveClass("bg-pink");
  rerender(card(quiz({ answers: {} })));
  expect(screen.queryByText(/Javob/)).not.toBeInTheDocument();
  expect(screen.getByText("o'ylayapti")).toBeInTheDocument();
});
