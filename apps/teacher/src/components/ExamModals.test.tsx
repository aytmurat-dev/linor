import { act, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { beforeEach, expect, test, vi } from "vitest";
import type { ExamInfo } from "../api";
import { pc, snapshot } from "../testing";
import { EndExamModal, ExamModal, ExamResults } from "./ExamModals";
import { PcCard } from "./PcCard";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn(), Channel: vi.fn() }));
const { invoke } = await import("@tauri-apps/api/core");

const launchers = [{ id: "p1", name: "Python IDLE", exe: "idle.exe" }];
let saved: unknown[] = [];
beforeEach(() => {
  saved = [];
  vi.mocked(invoke).mockReset().mockImplementation((cmd) =>
    Promise.resolve(cmd === "exam_saved" ? saved : cmd === "exam_save" ? "t1" : null),
  );
});
const button = (name: string | RegExp) => screen.getByRole("button", { name });
/** What the page does with a command. */
const act_ = async (action: () => Promise<unknown>) => {
  await action();
  return true;
};
/** The question stands over the page. */
const answer = (name: string) => fireEvent.click(within(screen.getByRole("dialog")).getByRole("button", { name }));
const box = (name: string) => screen.getByRole("checkbox", { name });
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
  render(<ExamModal snapshot={snapshot()} launchers={launchers} onStart={start} />);
  fireEvent.click(await screen.findByRole("button", { name: "Algebra" }));
  expect(box("word")).toBeChecked();
  expect(box("Ovozni o'chirish")).toBeChecked();
  // A new one begins empty.
  fireEvent.click(button("Yangi imtihon"));
  expect(screen.queryByText("test.uz")).toBeNull();
  expect(box("Ovozni o'chirish")).not.toBeChecked();
  fireEvent.click(button("Algebra"));
  // A program is chosen, or written by its name or its file.
  fireEvent.click(box("word"));
  fireEvent.click(box("Python IDLE"));
  const name = screen.getByLabelText("Ruxsat etilgan dasturlar", { selector: "input" });
  fireEvent.change(name, { target: { value: "Notepad" } });
  fireEvent.submit(name);
  expect(box("Notepad")).toBeChecked();
  fireEvent.click(box("Telegram"));
  // A site that is typed counts without its button.
  type("Sayt qo'shish", "a.uz, b.uz");
  for (const bad of ["0", "481", ""]) {
    type("Davomiyligi, daqiqa (1-480)", bad);
    expect(button("Imtihonni boshlash")).toBeDisabled();
  }
  type("Davomiyligi, daqiqa (1-480)", "47");
  fireEvent.click(button("5 daqiqa kamaytirish"));
  expect(screen.getByLabelText("Davomiyligi, daqiqa (1-480)")).toHaveValue("45");
  fireEvent.click(button("5 daqiqa qo'shish"));
  fireEvent.click(button("Imtihonni boshlash"));
  expect(start).not.toHaveBeenCalled();
  answer("Imtihonni boshlash");
  expect(start).toHaveBeenCalledExactlyOnceWith({
    allow: ["test.uz", "a.uz", "b.uz"],
    apps: ["idle.exe", "notepad.exe"],
    block_exe: ["game.exe", "telegram.exe"],
    minutes: 50,
    mute: true,
  });
});

test("what was typed for an exam is not lost without a question", async () => {
  saved = [{ template_id: "t1", name: "Algebra", allow: ["test.uz"], block_exe: [], minutes: 90, apps: [], mute: false }];
  render(<ExamModal snapshot={snapshot()} launchers={launchers} onStart={vi.fn()} />);
  const template = await screen.findByRole("button", { name: "Algebra" });
  type("Sayt qo'shish", "a.uz");
  fireEvent.click(template);
  answer("Bekor qilish");
  expect(screen.getByLabelText("Sayt qo'shish")).toHaveValue("a.uz");
  fireEvent.click(template);
  answer("Saqlamasdan chiqish");
  expect(screen.getByLabelText("Sayt qo'shish")).toHaveValue("");
  expect(screen.getByText("test.uz")).toBeInTheDocument();
  // Nothing has changed since the template was opened.
  fireEvent.click(button("Yangi imtihon"));
  expect(screen.queryByRole("dialog")).toBeNull();
  expect(screen.queryByText("test.uz")).toBeNull();
});

test("a room whose policy forbids it has no exam", async () => {
  const rights = {
    may_allow: "soft" as const,
    may_allowlist: false,
    may_open_categories: [],
    may_dev_mode: false,
    applocker: false,
  };
  render(<ExamModal snapshot={snapshot({ rights })} launchers={launchers} onStart={vi.fn()} />);
  await act(async () => undefined);
  expect(screen.getByRole("alert")).toHaveTextContent("Faqat shu saytlar");
  expect(button("Imtihonni boshlash")).toBeDisabled();
});

test("violations, more time and the end", async () => {
  const violations = [{ ts_ms: 1, agent_pk: "a1", name: "Ali", exe: "telegram.exe", title: "Chat" }];
  const gaps = [{ agent_pk: "a1", name: "Vali", from_ms: 0, to_ms: null }];
  const info = exam({ count: 1, violations, gaps });
  const pcs = [pc(), pc({ agent_pk: "a2", pc_name: "PC-02" })];
  const { rerender } = render(<ExamResults exam={info} pcs={pcs} launchers={launchers} act={act_} />);
  expect(screen.getByRole("list", { name: "Qoidabuzarliklar" })).toHaveTextContent(/Ali.*Telegram ochdi.*Chat/);
  expect(screen.getByRole("list", { name: "Uzilishlar" })).toHaveTextContent(/Vali.*hozirgacha/);
  const tiles = within(screen.getByRole("group", { name: "Imtihon" }));
  expect(tiles.getByText("PC-01").closest("div")).toHaveTextContent("Telegram ochdi");
  expect(tiles.getByText("PC-02").closest("div")).toHaveTextContent("ishlayapti");
  expect(screen.getByText("1 o'quvchi qoida bo'yicha ishlayapti")).toBeInTheDocument();
  await act(async () => fireEvent.click(button("10 daqiqa qo'shish")));
  expect(invoke).toHaveBeenCalledWith("exam_extend", { minutes: 10 });
  fireEvent.click(button("Imtihonni tugatish"));
  answer("Bekor qilish");
  expect(invoke).not.toHaveBeenCalledWith("exam_end");
  fireEvent.click(button("Imtihonni tugatish"));
  answer("Imtihonni tugatish");
  expect(invoke).toHaveBeenCalledWith("exam_end");
  rerender(<ExamResults exam={{ ...info, ended_ms: 30 * 60_000 }} pcs={pcs} launchers={launchers} act={act_} />);
  expect(screen.getByText("Imtihon 30 daqiqa davom etdi.")).toBeInTheDocument();
  fireEvent.click(button("Natijani o'chirish"));
  expect(invoke).not.toHaveBeenCalledWith("exam_close");
  answer("Natijani o'chirish");
  await waitFor(() => expect(invoke).toHaveBeenCalledWith("exam_close"));
});

test("the lesson ends during an exam", () => {
  const end = vi.fn();
  const { rerender } = render(<EndExamModal title="Darsni tugatish" exam={exam()} onEnd={end} onClose={vi.fn()} />);
  fireEvent.click(button(/^Cheklov .* gacha qolsin$/));
  expect(end).toHaveBeenLastCalledWith(false);
  fireEvent.click(button("Imtihonni ham tugatish"));
  expect(end).toHaveBeenLastCalledWith(true);
  // The computers are not free yet, and the summary says so.
  rerender(<ExamResults exam={exam({ ended_ms: 5, kept: true })} pcs={[]} launchers={[]} act={act_} />);
  expect(screen.getByText(/gacha cheklangan/)).toBeInTheDocument();
});

test("the card of a computer that breaks the rules is red", () => {
  const card = (info: ExamInfo | null, over = {}) => (
    <PcCard
      pc={pc({ active: { exe: "game.exe", title: "" }, ...over })}
      exam={info}
      look={{ app: true, site: true, lens: false }}
      selected={false}
      onPick={vi.fn()}
      onOpen={vi.fn()}
      onHelp={vi.fn()}
      onSites={vi.fn()}
    />
  );
  const { container, rerender } = render(card(exam()));
  const name = () => screen.getAllByRole("button")[0]!.getAttribute("aria-label");
  const red = () => container.querySelector(".text-danger, .bg-danger") !== null;
  expect(red()).toBe(false);
  rerender(card(exam({ wrong: [pc().agent_pk] })));
  expect(red()).toBe(true);
  expect(name()).toContain("game ochdi");
  for (const over of [{ partial: ["mode"] }, { layer_error: "lan_only" }]) {
    rerender(card(exam(), over));
    expect(red()).toBe(true);
    expect(name()).toContain("Imtihon cheklovlari ishlamayapti");
  }
  // After the exam nobody breaks anything.
  rerender(card(exam({ ended_ms: 5 }), { partial: ["mode"] }));
  expect(red()).toBe(false);
});
