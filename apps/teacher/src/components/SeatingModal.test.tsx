import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { expect, test, vi } from "vitest";
import type { Pupil, Seating } from "../api";
import { pc } from "../testing";
import { alphabetical, SeatingPage } from "./SeatingModal";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));
const { invoke } = await import("@tauri-apps/api/core");

const pupil = (student_id: string, name: string, cls = "5-A"): Pupil => ({ student_id, name, class: cls });
const pcs = [pc(), pc({ agent_pk: "a2", pc_name: "PC-02" })];

test("names go onto the computers in order", () => {
  const rooms = ["PC-10", "PC-2", "PC-1"].map((name) => pc({ agent_pk: name, pc_name: name }));
  const students = [pupil("v", "Vali"), pupil("a", "ali"), pupil("b", "Bek"), pupil("z", "Zafar")];
  // The last student has no computer.
  expect(alphabetical(rooms, students)).toEqual({ "PC-1": "a", "PC-2": "b", "PC-10": "v" });
  expect(alphabetical(rooms, students.slice(0, 1))).toEqual({ "PC-1": "v" });
});

test("a class is seated and saved", async () => {
  const seating: Seating = {
    students: [pupil("v", "Vali"), pupil("a", "Ali"), pupil("b", "Bek"), pupil("g", "Guli", "5-B")],
    seats: { "5-A": { a1: "v" } },
    last_class: null,
    by_seats: false,
  };
  vi.mocked(invoke).mockImplementation((command) =>
    Promise.resolve(command === "seats_get" ? seating : undefined),
  );
  const onClose = vi.fn();
  render(<SeatingPage roomId="r1" pcs={pcs} onClose={onClose} />);
  expect(await screen.findByLabelText("PC-01")).toHaveValue("v");
  expect(screen.getByRole("button", { name: "Saqlash" })).toBeDisabled();

  // The student moves and leaves the first place free.
  fireEvent.change(screen.getByLabelText("PC-02"), { target: { value: "v" } });
  expect(screen.getByLabelText("PC-01")).toHaveValue("");
  expect(screen.getByText("Joysiz qolganlar: 2")).toBeInTheDocument();
  fireEvent.click(screen.getByRole("button", { name: "Alifbo bo'yicha o'tqazish" }));
  fireEvent.change(screen.getByLabelText("Sinf"), { target: { value: "5-B" } });
  fireEvent.change(screen.getByLabelText("PC-02"), { target: { value: "g" } });
  fireEvent.click(screen.getByRole("button", { name: "Saqlash" }));
  await waitFor(() => expect(onClose).toHaveBeenCalled());
  expect(invoke).toHaveBeenCalledWith("seats_set", {
    roomId: "r1",
    seats: { "5-A": { a1: "a", a2: "b" }, "5-B": { a2: "g" } },
  });
});
