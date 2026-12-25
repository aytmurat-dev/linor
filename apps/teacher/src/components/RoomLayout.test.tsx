import { fireEvent, render, screen } from "@testing-library/react";
import { expect, test, vi } from "vitest";
import { pc } from "../testing";
import { RoomLayout, snap } from "./RoomLayout";

test("places stay on the grid and inside the room", () => {
  expect(snap([9, 10])).toEqual([0, 20]);
  expect(snap([31, 129])).toEqual([40, 120]);
  expect(snap([-50, 205])).toEqual([0, 200]);
});

// The events of the tests have no real pointer.
Element.prototype.setPointerCapture = vi.fn();

test("a card is dragged, clicked and moved with the keys", () => {
  const onMove = vi.fn(() => Promise.resolve(true));
  const onClick = vi.fn();
  const pcs = [pc({ seat: [40, 60] }), pc({ agent_pk: "a2", pc_name: "PC-02" })];
  render(
    <RoomLayout
      pcs={pcs}
      width={180}
      picture={false}
      onMove={onMove}
      card={(p) => <button onClick={onClick}>{p.pc_name}</button>}
    />,
  );
  const place = screen.getByTestId("place-a1");
  expect(place).toHaveStyle({ left: "40px", top: "60px" });
  // Without a stored place: the second one of the first row.
  expect(screen.getByTestId("place-a2")).toHaveStyle({ left: "200px", top: "0px" });

  const card = screen.getByRole("button", { name: "PC-01" });
  fireEvent.pointerDown(card, { button: 0, clientX: 100, clientY: 100 });
  fireEvent.pointerMove(card, { buttons: 1, clientX: 133, clientY: 148 });
  fireEvent.pointerUp(card, { clientX: 133, clientY: 148 });
  fireEvent.click(card);
  expect(onMove).toHaveBeenCalledExactlyOnceWith("a1", [80, 100]);
  expect(place).toHaveStyle({ left: "80px", top: "100px" });
  expect(onClick).not.toHaveBeenCalled();

  fireEvent.pointerDown(card, { button: 0, clientX: 100, clientY: 100 });
  fireEvent.pointerMove(card, { buttons: 1, clientX: 101, clientY: 101 });
  fireEvent.pointerUp(card, { clientX: 101, clientY: 101 });
  fireEvent.click(card);
  expect(onMove).toHaveBeenCalledTimes(1);
  expect(onClick).toHaveBeenCalledTimes(1);

  // Released outside: the card does not follow the mouse.
  fireEvent.pointerDown(card, { button: 0, clientX: 100, clientY: 100 });
  fireEvent.pointerMove(card, { buttons: 0, clientX: 150, clientY: 150 });
  expect(place).toHaveStyle({ left: "80px", top: "100px" });

  fireEvent.keyDown(card, { key: "ArrowLeft" });
  expect(onMove).toHaveBeenLastCalledWith("a1", [60, 100]);
});
