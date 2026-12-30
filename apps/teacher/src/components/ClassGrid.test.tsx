import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { beforeEach, expect, test, vi } from "vitest";
import type { PcInfo } from "../api";
import { useStore } from "../store";
import { pc } from "../testing";
import { seatOrder, useDrag, useSeats } from "./ClassGrid";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn(() => Promise.resolve()) }));
const { invoke } = await import("@tauri-apps/api/core");

const pcs = [
  pc({ agent_pk: "c", pc_name: "PC-03", seat: [0, 200] }),
  pc({ agent_pk: "n", pc_name: "PC-04" }),
  pc({ agent_pk: "b", pc_name: "PC-02", seat: [205, 10] }),
  pc({ agent_pk: "a", pc_name: "PC-01", seat: [0, 0] }),
];
const click = vi.fn();
function Room({ list }: { list: PcInfo[] }) {
  const seats = useSeats(list);
  const drag = useDrag((from, to) => void seats.swap(from, to));
  return seats.list.map((x) => (
    <div key={x.agent_pk} {...drag.props(x.agent_pk)}>
      <button type="button" onClick={click} onKeyDown={(e) => seats.keyDown(e, x.agent_pk)}>
        {x.pc_name}
      </button>
    </div>
  ));
}
const names = () => screen.getAllByRole("button").map((x) => x.textContent);
const at = (name: string) => screen.getByRole("button", { name });
/** Presses on one, and goes to another one, as the browser tells it. */
const drag = (from: string, to: string, by = 50) => {
  document.elementsFromPoint = () => [at(from), at(to)];
  fireEvent.pointerDown(at(from), { button: 0, clientX: 0, clientY: 0, pointerId: 1 });
  fireEvent.pointerMove(window, { buttons: 1, clientX: by, clientY: 0 });
  fireEvent.pointerUp(window);
  fireEvent.click(at(from));
};

beforeEach(() => {
  HTMLElement.prototype.setPointerCapture = vi.fn();
  vi.mocked(invoke).mockClear();
  click.mockClear();
  useStore.setState({ notice: null });
});

test("the order of the room: row by row, and those without a place last", () => {
  expect(seatOrder(pcs).map((x) => x.pc_name)).toEqual(["PC-01", "PC-02", "PC-03", "PC-04"]);
});

test("the mouse exchanges two places, and this can be taken back", async () => {
  render(<Room list={pcs} />);
  drag("PC-01", "PC-03");
  // At once, before the backend answers.
  expect(names()).toEqual(["PC-03", "PC-02", "PC-01", "PC-04"]);
  expect(click).not.toHaveBeenCalled();
  await waitFor(() => expect(useStore.getState().notice?.text).toBe("PC-01 va PC-03 joyi almashdi"));
  // Every computer has its own place now.
  expect(vi.mocked(invoke).mock.calls).toEqual([
    ["pc_seat_set", { agentPk: "c", seat: [0, 0] }],
    ["pc_seat_set", { agentPk: "b", seat: [200, 0] }],
    ["pc_seat_set", { agentPk: "a", seat: [400, 0] }],
    ["pc_seat_set", { agentPk: "n", seat: [600, 0] }],
  ]);
  vi.mocked(invoke).mockClear();
  useStore.getState().notice!.action!.run();
  await waitFor(() =>
    expect(vi.mocked(invoke).mock.calls).toEqual([
      ["pc_seat_set", { agentPk: "a", seat: [0, 0] }],
      ["pc_seat_set", { agentPk: "c", seat: [400, 0] }],
    ]),
  );
});

test("a small movement is a click", () => {
  render(<Room list={pcs} />);
  drag("PC-01", "PC-03", 3);
  expect(click).toHaveBeenCalledOnce();
  expect(invoke).not.toHaveBeenCalled();
});

test("Shift and an arrow do what the mouse does; a refusal puts them back", async () => {
  vi.mocked(invoke).mockRejectedValueOnce({ code: "internal", params: {} });
  render(<Room list={pcs} />);
  fireEvent.keyDown(at("PC-01"), { key: "ArrowRight" });
  expect(names()[0]).toBe("PC-01");
  fireEvent.keyDown(at("PC-01"), { key: "ArrowRight", shiftKey: true });
  expect(names().slice(0, 2)).toEqual(["PC-02", "PC-01"]);
  await waitFor(() => expect(names().slice(0, 2)).toEqual(["PC-01", "PC-02"]));
  expect(useStore.getState().notice?.kind).toBe("error");
});
