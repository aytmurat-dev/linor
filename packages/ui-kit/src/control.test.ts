import type { InputEvent as Input } from "@linor/proto";
import { fireEvent } from "@testing-library/react";
import { afterEach, beforeEach, expect, test, vi } from "vitest";
import { listenInput, pointOf } from "./control";
import { vkOf } from "./vk";

test("keys", () => {
  const same = { KeyA: 0x41, KeyZ: 0x5a, Digit0: 0x30, Digit9: 0x39, Numpad7: 0x67, F1: 0x70, F12: 0x7b };
  const named = { Enter: 0x0d, Escape: 0x1b, Space: 0x20, ArrowDown: 0x28, Delete: 0x2e, ControlRight: 0xa3, AltLeft: 0xa4 };
  for (const [code, vk] of Object.entries({ ...same, ...named })) expect(vkOf(code), code).toBe(vk);
  for (const code of ["", "KeyAB", "Key1", "Digit10", "F0", "F25", "BrowserBack", "toString"]) {
    expect(vkOf(code), code).toBeUndefined();
  }
});

test("a place on the picture is a place on the screen", () => {
  const rect = { left: 100, top: 50, width: 200, height: 100 };
  expect(pointOf(rect, 100, 50)).toEqual({ x: 0, y: 0 });
  expect(pointOf(rect, 300, 150)).toEqual({ x: 65535, y: 65535 });
  expect(pointOf(rect, 200, 75)).toEqual({ x: 32768, y: 16384 });
  expect(pointOf(rect, 0, 1000)).toEqual({ x: 0, y: 65535 });
  expect(pointOf({ left: 0, top: 0, width: 0, height: 0 }, 0, 0)).toEqual({ x: 0, y: 0 });
});

let box: HTMLElement;
let sent: Input[];
let stop: () => void;
beforeEach(() => {
  vi.useFakeTimers();
  box = document.body.appendChild(document.createElement("div"));
  box.getBoundingClientRect = () => new DOMRect(0, 0, 65535, 65535);
  sent = [];
  stop = listenInput(box, (event) => sent.push(event));
});
afterEach(() => {
  stop();
  box.remove();
  vi.useRealTimers();
});

test("no more than thirty moves in a second, and the last one arrives", () => {
  for (let i = 1; i <= 1000; i++) {
    fireEvent.mouseMove(box);
    box.dispatchEvent(new MouseEvent("pointermove", { clientX: i, clientY: 0 }));
    vi.advanceTimersByTime(1);
  }
  vi.advanceTimersByTime(100);
  expect(sent.length).toBeGreaterThan(20);
  expect(sent.length).toBeLessThanOrEqual(31);
  expect(sent.at(-1)).toEqual({ k: "move", x: 1000, y: 0 });
});

test("a click happens at its place", () => {
  // Browsers make no mouse events after a prevented `pointerdown`.
  box.setPointerCapture = () => undefined;
  expect(fireEvent.pointerDown(box)).toBe(true);
  fireEvent.mouseDown(box, { button: 2, clientX: 5, clientY: 6 });
  fireEvent.mouseUp(box, { button: 2, clientX: 5, clientY: 6 });
  expect(sent.filter((e) => e.k !== "move").map((e) => e.k)).toEqual(["down", "up"]);
  expect(sent[0]).toEqual({ k: "move", x: 5, y: 6 });
  sent.length = 0;
  fireEvent.wheel(box, { deltaY: 100 });
  expect(sent).toEqual([{ k: "wheel", dy: -120 }]);
});

test("nothing stays pressed", () => {
  fireEvent.keyDown(box, { code: "AltLeft", key: "Alt" });
  fireEvent.mouseDown(box, { button: 0 });
  sent.length = 0;
  fireEvent.blur(box);
  expect(sent).toEqual([{ k: "key", vk: 0xa4, down: false }, { k: "up", b: "left" }]);
  fireEvent.keyUp(box, { code: "AltLeft", key: "Alt" });
  expect(sent).toHaveLength(2);
  fireEvent.keyDown(box, { code: "", key: "ў" });
  expect(sent.at(-1)).toEqual({ k: "text", s: "ў" });
});
