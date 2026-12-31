import { fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { beforeEach, expect, test, vi } from "vitest";
import { useStore } from "../store";
import { PinsPage } from "./PinsPage";
import { StudentsTab } from "./StudentsTab";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));
vi.mock("@tauri-apps/plugin-dialog", () => ({ open: vi.fn(() => Promise.resolve("C:\\s.csv")) }));
const { invoke } = await import("@tauri-apps/api/core");

const ali = { student_id: "s1", name: "Ali", class: "5-A", has_pin: true, active: true };
const vali = { student_id: "s2", name: "Vali", class: "5-B", has_pin: false, active: true };

const answer = (answers: Record<string, unknown>) =>
  vi.mocked(invoke).mockReset().mockImplementation((command) => Promise.resolve(answers[command] ?? null));
beforeEach(() => {
  answer({ students_list: [ali, vali] });
  useStore.setState({ pins: null, notice: null });
});
const press = (name: string | RegExp) => fireEvent.click(screen.getByRole("button", { name }));
const choose = (name: string) => fireEvent.click(screen.getByRole("checkbox", { name }));

test("classes filter the students", async () => {
  render(<StudentsTab />);
  expect(await screen.findByText("Vali")).toBeInTheDocument();
  press("5-A");
  expect(screen.queryByText("Vali")).not.toBeInTheDocument();
  expect(screen.getByText("bor")).toBeInTheDocument();
});

test("adds, edits and deactivates", async () => {
  render(<StudentsTab />);
  await screen.findByText("Ali");
  press("5-B");
  press("O'quvchi qo'shish");
  let dialog = screen.getByRole("dialog");
  expect(within(dialog).getByLabelText("Sinf")).toHaveValue("5-B");
  fireEvent.change(within(dialog).getByLabelText("Ism"), { target: { value: " Hasan " } });
  fireEvent.change(within(dialog).getByLabelText("Sinf"), { target: { value: "" } });
  expect(within(dialog).getByRole("button", { name: "Qo'shish" })).toBeDisabled();
  fireEvent.change(within(dialog).getByRole("textbox", { name: "Yangi sinf" }), { target: { value: "6-A" } });
  fireEvent.click(within(dialog).getByRole("button", { name: "Qo'shish" }));
  await waitFor(() => expect(invoke).toHaveBeenCalledWith("student_add", { name: "Hasan", class: "6-A" }));
  press("Tahrirlash: Vali");
  dialog = screen.getByRole("dialog");
  fireEvent.change(within(dialog).getByLabelText("Ism"), { target: { value: "Vali Aliyev" } });
  fireEvent.click(within(dialog).getByRole("checkbox", { name: "Faol" }));
  fireEvent.click(within(dialog).getByRole("button", { name: "Saqlash" }));
  await waitFor(() =>
    expect(invoke).toHaveBeenCalledWith("student_set_active", { studentId: "s2", active: false }),
  );
  expect(invoke).toHaveBeenCalledWith("student_edit", { studentId: "s2", name: "Vali Aliyev", class: "5-B" });
});

test("a file is shown first and written then", async () => {
  const result = {
    added: 28,
    classes: { "8-B": 28 },
    duplicates: [{ class: "5-A", name: "Ali" }],
    inactive: [{ student_id: "s9", name: "Olim", class: "5-A" }],
    errors: 3,
    wrong: [{ line: 3, why: "class" }, { line: 9, why: "class" }],
  };
  answer({ students_list: [ali], students_import: result });
  render(<StudentsTab />);
  fireEvent.click(await screen.findByRole("button", { name: "CSV fayldan yuklash" }));
  expect(await screen.findByRole("heading", { name: "s.csv" })).toBeInTheDocument();
  expect(screen.getByText("9-qator:")).toBeInTheDocument();
  expect(screen.getByText("va yana 1 ta")).toBeInTheDocument();
  expect(screen.getByText("5-A:").closest("li")).toHaveTextContent("Ali");
  expect(invoke).not.toHaveBeenCalledWith("students_import", { path: "C:\\s.csv", write: true });
  // Somebody who was here before comes back.
  choose("Olim, 5-A");
  press("29 ta o'quvchini qo'shish");
  await waitFor(() => expect(useStore.getState().notice?.text).toBe("Qo'shildi: 29 ta o'quvchi"));
  expect(invoke).toHaveBeenCalledWith("students_import", { path: "C:\\s.csv", write: true });
  expect(invoke).toHaveBeenCalledWith("student_set_active", { studentId: "s9", active: true });
  expect(screen.queryByRole("heading", { name: "s.csv" })).toBeNull();
});

test("a class gets its new name, and who has left is deleted", async () => {
  answer({ students_list: [ali, { ...vali, active: false }] });
  render(<StudentsTab />);
  await screen.findByText("Ali");
  expect(screen.queryByRole("button", { name: "Sinfni ko'chirish" })).toBeNull();
  expect(screen.getByRole("button", { name: "O'chirish" })).toBeDisabled();
  choose("Tanlash: Vali");
  press("O'chirish");
  const dialog = screen.getByRole("dialog", { name: "Vali o'chirilsinmi?" });
  fireEvent.click(within(dialog).getByRole("button", { name: "O'chirish" }));
  await waitFor(() => expect(invoke).toHaveBeenCalledWith("student_delete", { studentId: "s2" }));

  press("5-A");
  await waitFor(() => expect(screen.getByRole("button", { name: "Sinfni ko'chirish" })).toBeEnabled());
  press("Sinfni ko'chirish");
  fireEvent.change(screen.getByLabelText("Yangi nomi"), { target: { value: "6-A" } });
  press("Ko'chirish");
  await waitFor(() => expect(invoke).toHaveBeenCalledWith("class_move", { from: "5-A", to: "6-A" }));
});

test("a class does not swallow another one, and hidden students are not touched", async () => {
  render(<StudentsTab />);
  await screen.findByText("Ali");
  choose("Hammasini tanlash");
  press("5-A");
  press("Sinfni ko'chirish");
  fireEvent.change(screen.getByLabelText("Yangi nomi"), { target: { value: "5-B" } });
  expect(screen.getByRole("button", { name: "Ko'chirish" })).toBeDisabled();
  press("Bekor qilish");
  // Vali is chosen too, but not on the page.
  press("Faolsiz qilish");
  fireEvent.click(within(screen.getByRole("dialog")).getByRole("button", { name: "Faolsiz qilish" }));
  await waitFor(() => expect(invoke).toHaveBeenCalledWith("student_set_active", { studentId: "s1", active: false }));
  expect(invoke).not.toHaveBeenCalledWith("student_set_active", { studentId: "s2", active: false });
});

test("PINs for the chosen students are shown once", async () => {
  answer({ students_list: [ali, vali], students_make_pins: [{ name: "Vali", class: "5-B", pin: "0420" }] });
  render(<StudentsTab />);
  expect(await screen.findByRole("button", { name: "PIN yaratish" })).toBeDisabled();
  choose("Tanlash: Vali");
  press("PIN yaratish");
  await waitFor(() => expect(useStore.getState().pins).toHaveLength(1));
  expect(invoke).toHaveBeenCalledWith("students_make_pins", { ids: ["s2"] });

  // The PIN that somebody uses already is not replaced without a question.
  vi.mocked(invoke).mockClear();
  await waitFor(() => expect(screen.getByText("Tanlangan: 0")).toBeInTheDocument());
  choose("Hammasini tanlash");
  press("PIN yaratish");
  expect(invoke).not.toHaveBeenCalledWith("students_make_pins", expect.anything());
  fireEvent.click(within(screen.getByRole("dialog")).getByRole("button", { name: "PIN yaratish" }));
  await waitFor(() => expect(invoke).toHaveBeenCalledWith("students_make_pins", { ids: ["s1", "s2"] }));
});

test("the cards go to the printer and away with one button", () => {
  const cards = [{ name: "Vali", class: "5-B", pin: "0420" }];
  useStore.setState({ pins: cards });
  render(<PinsPage cards={cards} />);
  expect(screen.getByRole("heading", { name: "5-B sinf uchun yangi PIN'lar" })).toBeInTheDocument();
  // The sheet for the printer is outside of the window.
  expect(document.querySelector(".print-only")?.textContent).toContain("0420");
  // They are shown only once, so the way out asks.
  press("Ha, yozib oldim");
  fireEvent.click(within(screen.getByRole("dialog")).getByRole("button", { name: "Ro'yxatga qaytish" }));
  expect(useStore.getState().pins).toBe(cards);
  press("Ha, yozib oldim");
  fireEvent.click(within(screen.getByRole("dialog")).getByRole("button", { name: "Ha, yozib oldim" }));
  expect(useStore.getState().pins).toBeNull();
});

test("publishes the roster and shows its way", async () => {
  let info = { serial: 2, stale: true, unpublished: true, added: 1, total: 3, synced: 1, refused: [{ pc_name: "PC-02", code: "bad_request" }] };
  vi.mocked(invoke).mockImplementation((command) => {
    if (command === "roster_publish") {
      info = { serial: 3, stale: false, unpublished: false, added: 0, total: 3, synced: 0, refused: [] };
      return Promise.resolve(3);
    }
    return Promise.resolve(command === "roster_info" ? info : command === "students_list" ? [ali] : null);
  });
  render(<StudentsTab />);
  expect(await screen.findByText("Ro'yxat №2: 1/3 kompyuterga yetkazildi.")).toBeInTheDocument();
  expect(screen.getByRole("note")).toHaveTextContent("yangiroq ro'yxat bor");
  expect(screen.getByText("PC-02: So'rov noto'g'ri.")).toBeInTheDocument();
  press("Ro'yxatni nashr qilish");
  await waitFor(() => expect(useStore.getState().notice?.text).toMatch(/№3/));
  expect(await screen.findByText("Ro'yxat №3: 0/3 kompyuterga yetkazildi.")).toBeInTheDocument();
  expect(screen.queryByRole("note")).toBeNull();
});
