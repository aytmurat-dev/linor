import { fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { beforeEach, expect, test, vi } from "vitest";
import type { Pupil, Seating } from "../api";
import { pc } from "../testing";
import { alphabetical, SeatsPage } from "./SeatingModal";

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

const seating: Seating = {
  students: [pupil("v", "Vali"), pupil("a", "Ali"), pupil("b", "Bek"), pupil("g", "Guli", "5-B")],
  seats: { "5-A": { a1: "v" } },
  last_class: null,
  by_seats: false,
};
const button = (name: string | RegExp) => screen.getByRole("button", { name });
/** The computer and who sits there. */
const seat = (name: string) => button(`${name}: strelkalar joyini almashtiradi`).closest("[data-drop]")!;

beforeEach(() =>
  vi.mocked(invoke).mockReset().mockImplementation((command) =>
    Promise.resolve(command === "seats_get" ? seating : undefined),
  ),
);

test("a class is seated and saved", async () => {
  render(<SeatsPage roomId="r1" pcs={pcs} cls={null} onAssign={vi.fn()} />);
  await screen.findByText("Joysiz qolganlar: 2");
  expect(seat("PC-01")).toHaveTextContent("Vali");
  expect(button("Saqlash")).toBeDisabled();

  // The student moves and leaves the first place free; an arrow does what the mouse does.
  fireEvent.keyDown(button("Vali"), { key: "ArrowRight" });
  expect(seat("PC-01")).toHaveTextContent("Bo'sh");
  expect(seat("PC-02")).toHaveTextContent("Vali");
  // One without a place takes the first free one, and two students change places.
  fireEvent.keyDown(button("Bek"), { key: "ArrowLeft" });
  expect(seat("PC-01")).toHaveTextContent("Bek");
  fireEvent.keyDown(button("Vali"), { key: "ArrowLeft" });
  expect(seat("PC-02")).toHaveTextContent("Bek");

  fireEvent.click(button("Alifbo bo'yicha o'tqazish"));
  // The places that are taken change only after the answer.
  expect(seat("PC-01")).toHaveTextContent("Vali");
  fireEvent.click(within(screen.getByRole("dialog")).getByRole("button", { name: "Alifbo bo'yicha o'tqazish" }));
  fireEvent.change(screen.getByLabelText("Sinf"), { target: { value: "5-B" } });
  fireEvent.keyDown(button("Guli"), { key: "ArrowRight" });
  fireEvent.click(button("Saqlash"));
  await waitFor(() =>
    expect(invoke).toHaveBeenCalledWith("seats_set", {
      roomId: "r1",
      seats: { "5-A": { a1: "a", a2: "b" }, "5-B": { a1: "g" } },
    }),
  );
  await waitFor(() => expect(button("Saqlash")).toBeDisabled());
});

test("the class of the lesson comes first, and another student sits there today", async () => {
  const assign = vi.fn();
  render(<SeatsPage roomId="r1" pcs={[pc({ student: { id: "x", name: "Mehmon" } })]} cls="5-B" onAssign={assign} />);
  expect(await screen.findByLabelText("Sinf")).toHaveValue("5-B");
  expect(seat("PC-01")).toHaveTextContent("Hozir: Mehmon");
  fireEvent.click(button("O'quvchini belgilash: PC-01"));
  expect(assign).toHaveBeenCalledOnce();
});
