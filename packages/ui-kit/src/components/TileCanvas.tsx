import type { InputEvent } from "@linor/proto";
import { useEffect, useLayoutEffect, useRef, type ReactNode } from "react";
import { listenInput } from "../control";
import { FrameGate, parseTiles, TILE_SIZE, type TileBuffer } from "../tiles";

/** Starts to deliver buffers and returns the function that ends it. */
export type TileSource = (push: (buffer: TileBuffer) => void) => () => void;

const USUAL = { aspectRatio: "16 / 9", width: "min(100cqw, 177.78cqh)" };

async function openTiles(tiles: { jpeg: Uint8Array<ArrayBuffer> }[]): Promise<ImageBitmap[]> {
  return Promise.all(
    tiles.map(({ jpeg }) => createImageBitmap(new Blob([jpeg], { type: "image/jpeg" }))),
  );
}

/**
 * Shows a tile stream (4.3.7). The picture fills its container and keeps its proportions.
 * The functions must stay the same between renders. With `onInput` the picture takes the mouse
 * and the keyboard for the computer that it shows (7.8.5). `children` lie on the picture,
 * `className` is for its edge.
 */
export function TileCanvas({ source, onNeedRefresh, onInput, className = "", children }: {
  source: TileSource;
  onNeedRefresh?: () => void;
  onInput?: (event: InputEvent) => void;
  className?: string;
  children?: ReactNode;
}) {
  const boxRef = useRef<HTMLDivElement>(null);
  const canvasRef = useRef<HTMLCanvasElement>(null);
  const cursorRef = useRef<HTMLSpanElement>(null);

  useEffect(() => {
    let active = true;
    const gate = new FrameGate();
    const refresh = (answer: string) => {
      if (answer === "refresh") onNeedRefresh?.();
    };

    const show = async (buffer: TileBuffer) => {
      const { header, tiles } = parseTiles(buffer);
      const answer = gate.accept(header);
      if (answer !== "draw") return refresh(answer);
      const images = await openTiles(tiles);
      const [box, canvas, cursor] = [boxRef.current, canvasRef.current, cursorRef.current];
      if (active && box && canvas && cursor) {
        const { w, h, cx, cy } = header;
        if (canvas.width !== w || canvas.height !== h) {
          canvas.width = w;
          canvas.height = h;
          box.style.aspectRatio = `${w} / ${h}`;
          box.style.width = `min(100cqw, 100cqh * ${w / h})`;
        }
        const context = canvas.getContext("2d");
        images.forEach((image, i) => {
          const { tx, ty } = tiles[i]!;
          context?.drawImage(image, tx * TILE_SIZE, ty * TILE_SIZE);
        });
        cursor.hidden = cx < 0 || cy < 0;
        cursor.style.left = `${(cx / w) * 100}%`;
        cursor.style.top = `${(cy / h) * 100}%`;
      }
      images.forEach((image) => image.close());
    };

    // One after another, so an older tile never covers a newer one.
    let queue = Promise.resolve();
    const stop = source((buffer) => {
      queue = queue.then(async () => {
        if (!active) return;
        try {
          await show(buffer);
        } catch {
          refresh(gate.lost());
        }
      });
    });
    return () => {
      active = false;
      stop();
    };
  }, [source, onNeedRefresh]);

  // Together with the page that says so: the first key after that must not be lost.
  useLayoutEffect(() => {
    if (!onInput || !boxRef.current) return;
    boxRef.current.focus();
    return listenInput(boxRef.current, onInput);
  }, [onInput]);

  return (
    <div className="flex h-full w-full items-center justify-center overflow-clip [container-type:size] [overflow-clip-margin:0.5rem]">
      {/* Until the first picture it has the size of a usual one. */}
      <div ref={boxRef} tabIndex={onInput && 0} className={`relative outline-none ${className}`} style={USUAL}>
        <canvas ref={canvasRef} width={0} height={0} className="block h-full w-full" />
        <span
          ref={cursorRef}
          hidden
          data-testid="cursor"
          className="pointer-events-none absolute size-3 -translate-x-1/2 -translate-y-1/2 rounded-full border-2 border-white bg-danger"
        />
        {children}
      </div>
    </div>
  );
}
