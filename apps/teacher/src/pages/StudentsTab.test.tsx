import { fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { beforeEach, expect, test, vi } from "vitest";
import { PinsModal } from "../components/PinsModal";
import { StudentsTab } from "./StudentsTab";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));
const { invoke } = await import("@tauri-apps/api/core");

const ali = { student_id: "s1", name: "Ali", class: "5-A", has_pin: true, active: true };
const vali = { student_id: "s2", name: "Vali", class: "5-B", has_pin: false, active: true };

beforeEach(() => {
  vi.mocked(invoke).mockReset().mockImplementation((command) =>
    Promise.resolve(command === "students_list" ? [ali, vali] : null),
  );
});

test("classes filter the students", async () => {
  render(<StudentsTab />);
  expect(await screen.findByText("Vali")).toBeInTheDocument();
  expect(screen.getByText("2 ta o'quvchi")).toBeInTheDocument();
  fireEvent.click(screen.getByRole("button", { name: "5-A" }));
  expect(screen.queryByText("Vali")).not.toBeInTheDocument();
  expect(screen.getByText("bor")).toBeInTheDocument();
});

test("adds, edits and deactivates", async () => {
  render(<StudentsTab />);
  await screen.findByText("Ali");
  fireEvent.click(screen.getByRole("button", { name: "5-B" }));
  fireEvent.click(screen.getByRole("button", { name: "O'quvchi qo'shish" }));
  const dialog = screen.getByRole("dialog");
  expect(within(dialog).getByLabelText("Sinf")).toHaveValue("5-B");
  fireEvent.change(within(dialog).getByLabelText("Ism"), { target: { value: " Hasan " } });
  fireEvent.click(within(dialog).getByRole("button", { name: "Saqlash" }));
  await waitFor(() =>
    expect(invoke).toHaveBeenCalledWith("student_add", { name: "Hasan", class: "5-B" }),
  );
  fireEvent.click(screen.getByRole("button", { name: "Tahrirlash" }));
  fireEvent.change(screen.getByLabelText("Ism"), { target: { value: "Vali Aliyev" } });
  fireEvent.click(screen.getByRole("button", { name: "Saqlash" }));
  await waitFor(() =>
    expect(invoke).toHaveBeenCalledWith("student_edit", {
      studentId: "s2",
      name: "Vali Aliyev",
      class: "5-B",
    }),
  );
  fireEvent.click(screen.getByRole("checkbox", { name: "Faol" }));
  await waitFor(() =>
    expect(invoke).toHaveBeenCalledWith("student_set_active", { studentId: "s2", active: false }),
  );
});

vi.mock("@tauri-apps/plugin-dialog", () => ({ open: vi.fn(() => Promise.resolve("C:\\s.csv")) }));

test("imports a CSV file", async () => {
  const { useStore } = await import("../store");
  vi.mocked(invoke).mockImplementation((command) =>
    Promise.resolve(
      command === "students_import" ? { added: 28, duplicates: [], inactive: [], errors: 2, error_lines: [3, 9] } : command === "students_list" ? [] : null,
    ),
  );
  render(<StudentsTab />);
  fireEvent.click(await screen.findByRole("button", { name: "CSV fayldan yuklash" }));
  expect(await screen.findByRole("dialog")).toHaveTextContent("3, 9");
  expect(invoke).not.toHaveBeenCalledWith("students_import", { path: "C:\\s.csv", write: true });
  fireEvent.click(screen.getByRole("button", { name: "Qo'shish (28)" }));
  await waitFor(() =>
    expect(useStore.getState().notice?.text).toBe("Qo'shildi: 28, takror: 0, xato qatorlar: 2"),
  );
  expect(invoke).toHaveBeenCalledWith("students_import", { path: "C:\\s.csv", write: true });
});

test("the rows of the file that were not added are named", async () => {
  const result = { added: 1, duplicates: ["5-A Ali"], inactive: [{ student_id: "s9", name: "5-A Olim" }], errors: 0, error_lines: [] };
  vi.mocked(invoke).mockImplementation((command) =>
    Promise.resolve(command === "students_import" ? result : command === "students_list" ? [ali] : null),
  );
  render(<StudentsTab />);
  fireEvent.click(await screen.findByRole("button", { name: "CSV fayldan yuklash" }));
  const dialog = await screen.findByRole("dialog");
  expect(within(dialog).getByText("5-A Ali")).toBeInTheDocument();
  fireEvent.click(within(dialog).getByRole("button", { name: "Faollashtirish (1)" }));
  await waitFor(() =>
    expect(invoke).toHaveBeenCalledWith("student_set_active", { studentId: "s9", active: true }),
  );
});

test("a class gets its new name, and who has left is deleted", async () => {
  const left = { ...vali, active: false };
  vi.mocked(invoke).mockImplementation((command) =>
    Promise.resolve(command === "students_list" ? [ali, left] : null),
  );
  render(<StudentsTab />);
  await screen.findByText("Ali");
  expect(screen.queryByRole("button", { name: "Sinfni ko'chirish" })).toBeNull();
  fireEvent.click(screen.getByRole("button", { name: "O'chirish" }));
  const dialog = screen.getByRole("dialog");
  expect(within(dialog).getByText(/^Vali: ism/)).toBeInTheDocument();
  fireEvent.click(within(dialog).getByRole("button", { name: "O'chirish" }));
  await waitFor(() => expect(invoke).toHaveBeenCalledWith("student_delete", { studentId: "s2" }));

  fireEvent.click(screen.getByRole("button", { name: "5-A" }));
  await waitFor(() => expect(screen.getByRole("button", { name: "Sinfni ko'chirish" })).toBeEnabled());
  fireEvent.click(screen.getByRole("button", { name: "Sinfni ko'chirish" }));
  fireEvent.change(screen.getByLabelText(/5-A sinfining yangi nomi/), { target: { value: "6-A" } });
  fireEvent.click(screen.getByRole("button", { name: "Saqlash" }));
  await waitFor(() => expect(invoke).toHaveBeenCalledWith("class_move", { from: "5-A", to: "6-A" }));
});

test("PINs for the chosen students are shown once", async () => {
  const { useStore } = await import("../store");
  vi.mocked(invoke).mockImplementation((command) =>
    Promise.resolve(
      command === "students_make_pins"
        ? [{ name: "Vali", class: "5-B", pin: "0420" }]
        : command === "students_list"
          ? [ali, vali]
          : null,
    ),
  );
  render(<StudentsTab />);
  const make = await screen.findByRole("button", { name: "PIN yaratish (0)" });
  expect(make).toBeDisabled();
  fireEvent.click(screen.getByRole("checkbox", { name: "Tanlash: Vali" }));
  fireEvent.click(screen.getByRole("button", { name: "PIN yaratish (1)" }));
  await waitFor(() => expect(useStore.getState().pins).toHaveLength(1));
  const onClose = vi.fn();
  render(<PinsModal cards={useStore.getState().pins ?? []} onClose={onClose} />);
  const dialog = await screen.findByRole("dialog", { name: "Yangi PIN'lar" });
  expect(within(dialog).getByText("0420")).toBeInTheDocument();
  expect(invoke).toHaveBeenCalledWith("students_make_pins", { ids: ["s2"] });
  // The sheet for the printer is outside of the window.
  expect(document.querySelector(".print-only")?.textContent).toContain("0420");
  // Neither Escape nor the first click loses them.
  fireEvent.keyDown(dialog, { key: "Escape" });
  expect(within(dialog).getByRole("alert")).toBeInTheDocument();
  expect(onClose).not.toHaveBeenCalled();
  fireEvent.click(within(dialog).getByRole("button", { name: "Ha, yozib oldim" }));
  expect(onClose).toHaveBeenCalledOnce();

  // The PIN that somebody uses already is not replaced without a question.
  vi.mocked(invoke).mockClear();
  fireEvent.click(screen.getByRole("checkbox", { name: "Hammasini tanlash" }));
  fireEvent.click(screen.getByRole("button", { name: "PIN yaratish (2)" }));
  expect(invoke).not.toHaveBeenCalled();
  fireEvent.click(screen.getByRole("button", { name: "Almashtirish" }));
  await waitFor(() => expect(invoke).toHaveBeenCalledWith("students_make_pins", { ids: ["s1", "s2"] }));
});

test("publishes the roster and shows its way", async () => {
  const { useStore } = await import("../store");
  let info = { serial: 2, stale: true, unpublished: true, total: 3, synced: 1, refused: [{ pc_name: "PC-02", code: "bad_request" }] };
  vi.mocked(invoke).mockImplementation((command) => {
    if (command === "roster_publish") {
      info = { serial: 3, stale: false, unpublished: false, total: 3, synced: 0, refused: [] };
      return Promise.resolve(3);
    }
    return Promise.resolve(command === "roster_info" ? info : command === "students_list" ? [ali] : null);
  });
  render(<StudentsTab />);
  expect(await screen.findByText("Ro'yxat №2: 1/3 kompyuterga yetkazildi.")).toBeInTheDocument();
  expect(screen.getByText("Nashr qilinmagan o'zgarishlar bor")).toBeInTheDocument();
  expect(screen.getByRole("note")).toHaveTextContent("yangiroq ro'yxat bor");
  expect(screen.getByText("PC-02: So'rov noto'g'ri.")).toBeInTheDocument();
  fireEvent.click(screen.getByRole("button", { name: "Qayta nashr qilish" }));
  await waitFor(() => expect(useStore.getState().notice?.text).toMatch(/№3/));
  expect(await screen.findByText("Ro'yxat №3: 0/3 kompyuterga yetkazildi.")).toBeInTheDocument();
  expect(screen.queryByText("Nashr qilinmagan o'zgarishlar bor")).not.toBeInTheDocument();
  expect(screen.getByRole("note")).not.toHaveTextContent("yangiroq ro'yxat bor");
  expect(screen.getByRole("button", { name: "Ro'yxatni nashr qilish" })).toBeInTheDocument();
});
