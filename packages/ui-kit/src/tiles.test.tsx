import { act, fireEvent, render, screen } from "@testing-library/react";
import { useLayoutEffect, useRef } from "react";
import { afterEach, beforeEach, expect, test, vi } from "vitest";
import { FrameGate, parseTiles, TileCanvas, type TileBuffer, type TileSource } from "./index";

const header = { ev: "tiles", seq: 1, w: 200, h: 100, full: true, n: 1, ts_ms: 0, cx: 50, cy: 25 };

/** The same layout as `pack_for_ui`. */
function pack(change: Partial<typeof header>, tiles: [number, number, number[]][]): ArrayBuffer {
  const head = new TextEncoder().encode(JSON.stringify({ ...header, n: tiles.length, ...change }));
  const body = tiles.flatMap(([tx, ty, jpeg]) => [0, tx, 0, ty, 0, 0, 0, jpeg.length, ...jpeg]);
  return new Uint8Array([0, 0, 0, head.length, ...head, ...body]).buffer;
}

const frame = (seq: number, full = false) => pack({ seq, full }, [[1, 0, [9]]]);

test("reads a buffer and its base64 form", () => {
  const buffer = pack({}, [[0, 0, [1, 2, 3]], [1, 0, []]]);
  const text = btoa(String.fromCharCode(...new Uint8Array(buffer)));
  for (const form of [buffer, text]) {
    const { header: head, tiles } = parseTiles(form);
    expect(head).toEqual({ ...header, n: 2 });
    expect(tiles.map((t) => [t.tx, t.ty, [...t.jpeg]])).toEqual([[0, 0, [1, 2, 3]], [1, 0, []]]);
  }
});

test("damaged buffers are errors", () => {
  const good = pack({}, [[0, 0, [1, 2, 3]]]);
  expect(() => parseTiles(good.slice(0, good.byteLength - 1))).toThrow();
  expect(() => parseTiles(pack({ n: 2 }, [[0, 0, [1]]]))).toThrow();
  expect(() => parseTiles(new ArrayBuffer(2))).toThrow();
});

test("a gap stops the drawing until the next complete frame", () => {
  const gate = new FrameGate();
  const accept = (seq: number, full: boolean) => gate.accept({ seq, full });
  expect(accept(3, false)).toBe("refresh");
  expect(accept(4, false)).toBe("skip");
  expect(accept(5, true)).toBe("draw");
  expect(accept(6, false)).toBe("draw");
  expect(accept(8, false)).toBe("refresh");
  expect(accept(9, false)).toBe("skip");
  expect(accept(10, true)).toBe("draw");
  expect(accept(12, false)).toBe("refresh");
});

const drawImage = vi.fn();
beforeEach(() => {
  drawImage.mockReset();
  vi.stubGlobal("createImageBitmap", vi.fn(async () => ({ close: vi.fn() })));
  vi.spyOn(HTMLCanvasElement.prototype, "getContext").mockReturnValue({ drawImage } as never);
});
afterEach(() => {
  vi.unstubAllGlobals();
  vi.restoreAllMocks();
});

test("draws in order, places the cursor and asks for a refresh", async () => {
  let push: (buffer: TileBuffer) => void = () => undefined;
  const stop = vi.fn();
  const source: TileSource = (to) => {
    push = to;
    return stop;
  };
  const onNeedRefresh = vi.fn();
  const { container, unmount } = render(
    <TileCanvas source={source} onNeedRefresh={onNeedRefresh} />,
  );
  const send = (...buffers: ArrayBuffer[]) => act(async () => {
    buffers.forEach((buffer) => push(buffer));
    await new Promise((resolve) => setTimeout(resolve, 10));
  });

  await send(frame(1));
  expect(drawImage).not.toHaveBeenCalled();
  expect(onNeedRefresh).toHaveBeenCalledOnce();

  await send(frame(2, true), frame(3));
  expect(drawImage).toHaveBeenCalledTimes(2);
  expect(drawImage).toHaveBeenLastCalledWith(expect.anything(), 128, 0);
  const canvas = container.querySelector("canvas")!;
  expect([canvas.width, canvas.height]).toEqual([200, 100]);
  const cursor = screen.getByTestId("cursor");
  expect(cursor).toBeVisible();
  expect(cursor.style.left).toBe("25%");

  await send(pack({ seq: 4, full: false, cx: -1, cy: -1 }, [[0, 0, [1]]]));
  expect(cursor).not.toBeVisible();

  // A tile that cannot be opened.
  vi.mocked(createImageBitmap).mockRejectedValueOnce(new Error("bad"));
  await send(frame(5), frame(6));
  expect(onNeedRefresh).toHaveBeenCalledTimes(2);
  expect(drawImage).toHaveBeenCalledTimes(3);

  unmount();
  expect(stop).toHaveBeenCalledOnce();
});

test("the first key after the control is shown as on is not lost", () => {
  const sent = vi.fn();
  // Runs when the page is on the screen, before the effects that React puts off.
  const Student = () => {
    const page = useRef<HTMLDivElement>(null);
    useLayoutEffect(() => {
      fireEvent.keyDown(page.current!.querySelector("[tabindex]")!, { code: "KeyA", key: "a" });
    }, []);
    return (
      <div ref={page}>
        <TileCanvas source={() => () => undefined} onInput={sent} />
      </div>
    );
  };
  render(<Student />);
  expect(sent).toHaveBeenCalledWith({ k: "key", vk: 65, down: true });
});
