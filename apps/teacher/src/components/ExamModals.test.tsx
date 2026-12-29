import { act, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { beforeEach, expect, test, vi } from "vitest";
import type { ExamInfo } from "../api";
import { pc, snapshot } from "../testing";
import { EndExamModal, ExamModal, ExamResults } from "./ExamModals";
import { PcCard } from "./PcCard";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn(), Channel: vi.fn() }));
const { invoke } = await import("@tauri-apps/api/core");

let saved: unknown[] = [];
beforeEach(() => {
  saved = [];
  vi.mocked(invoke).mockReset().mockImplementation((cmd) =>
    Promise.resolve(cmd === "exam_saved" ? saved : cmd === "exam_save" ? "t1" : null),
  );
});
const button = (name: string | RegExp) => screen.getByRole("button", { name });
/** The question stands over the page. */
const answer = (name: string) => fireEvent.click(within(screen.getByRole("dialog")).getByRole("button", { name }));
const type = (label: string, value: string) => fireEvent.change(screen.getByLabelText(label), { target: { value } });

const exam = (over: Partial<ExamInfo> = {}): ExamInfo => ({
  started_ms: 0,
  ends_ms: 45 * 60_000,
  ended_ms: null,
  kept: false,
  wrong: [],
  count: 0,
  violations: [],
  gaps: [],
  ...over,
});

test("the form makes an exam, also from a template", async () => {
  saved = [{ template_id: "t1", name: "Algebra", allow: ["test.uz"], block_exe: ["game.exe"], minutes: 90, apps: ["word.exe"], mute: true }];
  const start = vi.fn();
  render(<ExamModal snapshot={snapshot()} onStart={start} onClose={vi.fn()} />);
  fireEvent.change(await screen.findByLabelText("Andozalar"), { target: { value: "t1" } });
  expect(screen.getByLabelText("Ruxsat etilgan dasturlar")).toHaveValue("word.exe");
  expect(screen.getByLabelText("Ovozni o'chirish")).toBeChecked();
  // A new one begins empty.
  fireEvent.change(screen.getByLabelText("Andozalar"), { target: { value: "" } });
  expect(screen.getByLabelText("Ruxsat etilgan saytlar")).toHaveValue("");
  expect(screen.getByLabelText("Ovozni o'chirish")).not.toBeChecked();
  fireEvent.change(screen.getByLabelText("Andozalar"), { target: { value: "t1" } });
  type("Ruxsat etilgan dasturlar", " chrome.exe,\nnotepad.exe ");
  for (const bad of ["0", "481", "1.5", ""]) {
    type("Davomiyligi, daqiqa (1-480)", bad);
    expect(button("Imtihonni boshlash")).toBeDisabled();
  }
  type("Davomiyligi, daqiqa (1-480)", "90");
  fireEvent.click(button("Imtihonni boshlash"));
  expect(start).toHaveBeenCalledExactlyOnceWith({
    allow: ["test.uz"],
    apps: ["chrome.exe", "notepad.exe"],
    block_exe: ["game.exe"],
    minutes: 90,
    mute: true,
  });
});

test("a room whose policy forbids it has no exam", async () => {
  const rights = {
    may_allow: "soft" as const,
    may_allowlist: false,
    may_open_categories: [],
    may_dev_mode: false,
    applocker: false,
  };
  render(<ExamModal snapshot={snapshot({ rights })} onStart={vi.fn()} onClose={vi.fn()} />);
  await act(async () => undefined);
  expect(screen.getByRole("alert")).toHaveTextContent("Faqat shu saytlar");
  expect(button("Imtihonni boshlash")).toBeDisabled();
});

test("violations and the end", async () => {
  const end = vi.fn();
  const close = vi.fn();
  const violations = [{ ts_ms: 1, name: "Ali", exe: "telegram.exe", title: "Chat" }];
  const gaps = [{ agent_pk: "a1", name: "Vali", from_ms: 0, to_ms: null }];
  const info = exam({ count: 1, violations, gaps });
  const { rerender } = render(<ExamResults exam={info} onEnd={end} onClose={close} />);
  expect(screen.getByRole("list", { name: "Qoidabuzarliklar" })).toHaveTextContent(/Ali.*telegram.exe Chat/);
  expect(screen.getByRole("list", { name: "Uzilishlar" })).toHaveTextContent(/Vali.*hozirgacha/);
  fireEvent.click(button("Imtihonni tugatish"));
  answer("Bekor qilish");
  expect(end).not.toHaveBeenCalled();
  fireEvent.click(button("Imtihonni tugatish"));
  answer("Imtihonni tugatish");
  expect(end).toHaveBeenCalledOnce();
  rerender(<ExamResults exam={{ ...info, ended_ms: 30 * 60_000 }} onEnd={end} onClose={close} />);
  expect(screen.getByText("Imtihon 30 daqiqa davom etdi.")).toBeInTheDocument();
  fireEvent.click(button("Natijani o'chirish"));
  expect(invoke).not.toHaveBeenCalledWith("exam_close");
  answer("Natijani o'chirish");
  await waitFor(() => expect(close).toHaveBeenCalledOnce());
  expect(invoke).toHaveBeenCalledWith("exam_close");
});

test("the lesson ends during an exam", () => {
  const end = vi.fn();
  const { rerender } = render(<EndExamModal title="Darsni tugatish" exam={exam()} onEnd={end} onClose={vi.fn()} />);
  fireEvent.click(button(/^Cheklov .* gacha qolsin$/));
  expect(end).toHaveBeenLastCalledWith(false);
  fireEvent.click(button("Imtihonni ham tugatish"));
  expect(end).toHaveBeenLastCalledWith(true);
  // The computers are not free yet, and the summary says so.
  rerender(<ExamResults exam={exam({ ended_ms: 5, kept: true })} onEnd={vi.fn()} onClose={vi.fn()} />);
  expect(screen.getByText(/gacha cheklangan/)).toBeInTheDocument();
});

test("the card of a computer that breaks the rules is red", () => {
  const card = (info: ExamInfo | null, over = {}) => (
    <PcCard pc={pc(over)} exam={info} selected={false} onClick={vi.fn()} />
  );
  const { rerender } = render(card(exam()));
  const text = () => screen.getByRole("button").textContent;
  const red = () => screen.getByRole("button").querySelector(".bg-danger") !== null;
  expect(red()).toBe(false);
  rerender(card(exam({ wrong: [pc().agent_pk] })));
  expect(red()).toBe(true);
  expect(text()).toContain("Ruxsat etilmagan dastur");
  for (const over of [{ partial: ["mode"] }, { layer_error: "lan_only" }]) {
    rerender(card(exam(), over));
    expect(red()).toBe(true);
    expect(text()).toContain("Imtihon cheklovlari ishlamayapti");
  }
  // After the exam nobody breaks anything.
  rerender(card(exam({ ended_ms: 5 }), { partial: ["mode"] }));
  expect(red()).toBe(false);
});
