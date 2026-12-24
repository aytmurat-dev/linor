// Mouse and keyboard over a picture of a screen as events for that computer (7.8.5).
import type { InputEvent, MouseButton } from "@linor/proto";
import { vkOf } from "./vk";

/** Whole milliseconds, for at most 30 moves in a second. */
const MOVE_MS = 34;
const BUTTONS: (MouseButton | undefined)[] = ["left", "middle", "right"];

/** Place on a screen as Windows counts it: 0 to 65535 in both directions. */
export function pointOf(rect: Pick<DOMRect, "left" | "top" | "width" | "height">, x: number, y: number) {
  const part = (at: number, size: number) => Math.round(Math.min(1, Math.max(0, at / size || 0)) * 65535);
  return { x: part(x - rect.left, rect.width), y: part(y - rect.top, rect.height) };
}

/** Listens until the returned function is called; it also releases what is still pressed. */
export function listenInput(box: HTMLElement, send: (event: InputEvent) => void): () => void {
  const stop = new AbortController();
  const keys = new Set<number>();
  const buttons = new Set<MouseButton>();
  /** The newest move that waits for its turn. */
  let waiting: InputEvent | undefined;
  let timer: ReturnType<typeof setTimeout> | undefined;

  const flush = () => {
    if (waiting) send(waiting);
    waiting = undefined;
  };
  const turn = () => {
    timer = waiting && setTimeout(turn, MOVE_MS);
    flush();
  };
  const move = (e: MouseEvent) => {
    waiting = { k: "move", ...pointOf(box.getBoundingClientRect(), e.clientX, e.clientY) };
    if (timer === undefined) turn();
  };
  const release = () => {
    keys.forEach((vk) => send({ k: "key", vk, down: false }));
    buttons.forEach((b) => send({ k: "up", b }));
    keys.clear();
    buttons.clear();
  };
  const on = <K extends keyof HTMLElementEventMap>(name: K, f: (e: HTMLElementEventMap[K]) => void) =>
    box.addEventListener(
      name,
      (e) => {
        e.preventDefault();
        f(e);
      },
      { signal: stop.signal, passive: false },
    );

  on("pointermove", move);
  // Not through `on`: a prevented `pointerdown` makes no `mousedown` and `mouseup`.
  box.addEventListener(
    "pointerdown",
    (e) => {
      box.focus();
      // The button may go up outside of the picture.
      box.setPointerCapture?.(e.pointerId);
    },
    { signal: stop.signal },
  );
  // A second button makes no `pointerdown`, but it makes this event.
  on("mousedown", (e) => {
    const b = BUTTONS[e.button];
    if (b === undefined) return;
    move(e);
    flush();
    buttons.add(b);
    send({ k: "down", b });
  });
  on("mouseup", (e) => {
    const b = BUTTONS[e.button];
    if (b === undefined || !buttons.delete(b)) return;
    move(e);
    flush();
    send({ k: "up", b });
  });
  on("contextmenu", () => undefined);
  on("wheel", (e) => {
    // 100 pixels are one step of the wheel, 120 for Windows, where up is positive.
    const pixels = e.deltaMode === 0 ? e.deltaY : e.deltaY * 33;
    const dy = Math.round(Math.min(1200, Math.max(-1200, -pixels * 1.2)));
    if (dy !== 0) send({ k: "wheel", dy });
  });
  on("keydown", (e) => {
    const vk = vkOf(e.code);
    if (vk !== undefined) {
      keys.add(vk);
      send({ k: "key", vk, down: true });
    } else if ([...e.key].length === 1) {
      send({ k: "text", s: e.key });
    }
  });
  on("keyup", (e) => {
    const vk = vkOf(e.code);
    if (vk !== undefined && keys.delete(vk)) send({ k: "key", vk, down: false });
  });
  // After Alt+Tab the page does not see the end of Alt.
  box.addEventListener("blur", release, { signal: stop.signal });
  return () => {
    stop.abort();
    clearTimeout(timer);
    release();
  };
}
