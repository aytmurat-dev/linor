/** Reading of the buffers made by `pack_for_ui` and the rules of a receiver (E.6). */
import type { TilesHeader } from "@linor/proto";

/** Side of a tile in pixels, `TILE_SIZE` of the core. */
export const TILE_SIZE = 128;

/** A buffer, or the same bytes as base64 text when `channel_mode` is `base64`. */
export type TileBuffer = ArrayBuffer | string;

export interface Tile {
  tx: number;
  ty: number;
  jpeg: Uint8Array<ArrayBuffer>;
}

export interface TileFrame {
  header: TilesHeader;
  tiles: Tile[];
}

export function toBytes(buffer: TileBuffer): Uint8Array<ArrayBuffer> {
  if (typeof buffer !== "string") return new Uint8Array(buffer);
  return Uint8Array.from(atob(buffer), (c) => c.charCodeAt(0));
}

/** Throws when the buffer is damaged. */
export function parseTiles(buffer: TileBuffer): TileFrame {
  const bytes = toBytes(buffer);
  const view = new DataView(bytes.buffer);
  const start = 4 + view.getUint32(0);
  const header = JSON.parse(new TextDecoder().decode(bytes.subarray(4, start))) as TilesHeader;
  const tiles: Tile[] = [];
  let at = start;
  while (at < bytes.length) {
    const end = at + 8 + view.getUint32(at + 4);
    if (end > bytes.length) throw new RangeError("tile is cut");
    const jpeg = bytes.subarray(at + 8, end);
    tiles.push({ tx: view.getUint16(at), ty: view.getUint16(at + 2), jpeg });
    at = end;
  }
  if (tiles.length !== header.n) throw new RangeError("number of tiles");
  return { header, tiles };
}

/**
 * Decides which frames may be drawn (E.6.6): nothing before the first complete frame and
 * nothing after a gap in `seq` until the next complete one.
 */
export class FrameGate {
  private next: number | null = null;
  private asked = false;

  /** `refresh`: skip this frame and ask for a complete one. It is asked for only once. */
  accept({ seq, full }: Pick<TilesHeader, "seq" | "full">): "draw" | "skip" | "refresh" {
    if (full || seq === this.next) {
      this.next = seq + 1;
      this.asked = false;
      return "draw";
    }
    return this.lost();
  }

  /** The picture is damaged. */
  lost(): "skip" | "refresh" {
    this.next = null;
    if (this.asked) return "skip";
    this.asked = true;
    return "refresh";
  }
}
