import { fireEvent, render, screen } from "@testing-library/react";
import { expect, test, vi } from "vitest";
import * as api from "../api";
import { useStore } from "../store";
import { RoomsTab } from "./RoomsTab";

test("the classes of a room", async () => {
  const students = [
    { class: "10-A", active: true },
    { class: "5-A", active: true },
    { class: "4-A", active: false },
  ];
  vi.spyOn(api, "studentsList").mockResolvedValue(students as api.StudentInfo[]);
  const save = vi.spyOn(api, "roomClasses").mockResolvedValue();
  useStore.setState({ rooms: [{ room_id: "r1", name: "9-xona", active: 1, classes: ["3-B"], online: 0, busy: null }] });
  render(<RoomsTab />);
  fireEvent.click(screen.getByRole("button", { name: "Sinflar" }));
  await screen.findByLabelText("5-A");
  const names = screen.getAllByRole("checkbox").map((c) => c.closest("label")?.textContent);
  expect(names).toEqual(["3-B", "5-A", "10-A"]);
  fireEvent.click(screen.getByLabelText("3-B"));
  fireEvent.click(screen.getByLabelText("10-A"));
  fireEvent.click(screen.getByText("Saqlash"));
  expect(save).toHaveBeenCalledWith("r1", ["10-A"]);
});
