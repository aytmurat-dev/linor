import { act, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { expect, test, vi } from "vitest";
import { AttendanceModal } from "./AttendanceModal";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn(), Channel: vi.fn() }));
vi.mock("@tauri-apps/plugin-dialog", () => ({ save: vi.fn(() => Promise.resolve("D:\\d.xlsx")), open: vi.fn() }));
const { invoke } = await import("@tauri-apps/api/core");

test("the class of the last lesson, changed by hand", async () => {
  let present = false;
  vi.mocked(invoke).mockImplementation((cmd, args) => {
    if (cmd === "attendance_lessons") {
      const all = [
        { lesson_id: "l2", class: "5-A", started_ms: 2000 },
        { lesson_id: "l1", class: "5-B", started_ms: 1000 },
      ];
      const { period } = args as { period: { class: string | null } };
      const lessons = all.filter((l) => period.class === null || l.class === period.class);
      return Promise.resolve({ classes: ["5-A", "5-B"], lessons });
    }
    if (cmd === "attendance_set") present = (args as { present: boolean }).present;
    return Promise.resolve([
      { student_id: "a", name: "Ali", present: true, guest: false, shared: false, pc_name: "PC-01", ts_ms: 3000 },
      { student_id: "v", name: "Vali", present, guest: false, shared: false, pc_name: null, ts_ms: null },
      { student_id: "g", name: "Guli", present: false, guest: true, shared: false, pc_name: "PC-02", ts_ms: 3000 },
    ]);
  });
  render(<AttendanceModal roomId="r1" news="" onClose={vi.fn()} />);
  expect(await screen.findByText("Bor: 1 / 3")).toBeInTheDocument();
  expect(screen.getByText(/^PC-02, .*boshqa sinfdan$/)).toBeInTheDocument();
  expect(invoke).toHaveBeenCalledWith("attendance_list", { lessonId: "l2" });
  await act(() => fireEvent.click(screen.getByRole("button", { name: "Vali: yo'q" })));
  expect(invoke).toHaveBeenCalledWith("attendance_set", { lessonId: "l2", studentId: "v", present: true });
  expect(await screen.findByText("Bor: 2 / 3")).toBeInTheDocument();

  fireEvent.change(screen.getByLabelText("Sinf"), { target: { value: "5-B" } });
  await waitFor(() => expect(invoke).toHaveBeenCalledWith("attendance_list", { lessonId: "l1" }));
  fireEvent.click(screen.getByRole("button", { name: "Hamma darslarni Excel'ga saqlash" }));
  await waitFor(() =>
    expect(invoke).toHaveBeenCalledWith("attendance_export_period", {
      roomId: "r1",
      period: { class: "5-B", from_ms: null, to_ms: null },
      tzOffsetMin: -new Date().getTimezoneOffset(),
      path: "D:\\d.xlsx",
    }),
  );
});
