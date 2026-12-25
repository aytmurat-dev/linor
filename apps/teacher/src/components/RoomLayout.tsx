import { t } from "@linor/ui-kit";
import { useRef, useState, type KeyboardEvent, type PointerEvent, type ReactNode } from "react";
import type { PcInfo } from "../api";

export type Place = [number, number];

const STEP = 20;
const COLUMNS = 5;
/** A shorter movement is a click. */
const DRAG_FROM = 4;
const ARROWS: Record<string, Place> = {
  ArrowLeft: [-STEP, 0],
  ArrowRight: [STEP, 0],
  ArrowUp: [0, -STEP],
  ArrowDown: [0, STEP],
};

/** The nearest point of the grid inside the room. */
export function snap([x, y]: Place): Place {
  const one = (n: number) => Math.max(0, Math.round(n / STEP) * STEP);
  return [one(x), one(y)];
}

/** The cards stand as the computers in the room; the mouse or the arrow keys move them (7.2.1). */
export function RoomLayout({ pcs, width, picture, card, onMove }: {
  pcs: PcInfo[];
  width: number;
  picture: boolean;
  card: (pc: PcInfo) => ReactNode;
  /** `false` when the place was not stored. */
  onMove: (pk: string, place: Place) => Promise<boolean>;
}) {
  // Places that the backend has not reported back yet.
  const [moved, setMoved] = useState<Record<string, Place>>({});
  const drag = useRef<{ pk: string; from: Place; start: Place; active: boolean }>(null);
  const dragged = useRef(false);
  const height = 160 + (picture ? Math.round((width * 9) / 16) : 0);

  const place = (pc: PcInfo, index: number): Place =>
    moved[pc.agent_pk] ??
    pc.seat ??
    snap([(index % COLUMNS) * (width + STEP), Math.floor(index / COLUMNS) * height]);
  const putBack = (pk: string) =>
    setMoved((old) => Object.fromEntries(Object.entries(old).filter(([key]) => key !== pk)));
  const put = async (pk: string, to: Place) => {
    const target = snap(to);
    setMoved((old) => ({ ...old, [pk]: target }));
    if (!(await onMove(pk, target))) putBack(pk);
  };
  const at = (e: PointerEvent): Place => {
    const { from, start } = drag.current!;
    return [start[0] + e.clientX - from[0], start[1] + e.clientY - from[1]];
  };

  const down = (e: PointerEvent, pk: string, start: Place) => {
    dragged.current = false;
    if (e.button === 0) drag.current = { pk, from: [e.clientX, e.clientY], start, active: false };
  };
  const move = (e: PointerEvent<HTMLElement>) => {
    const now = drag.current;
    if (!now) return;
    // The button went up outside the card, before the pointer was captured.
    if ((e.buttons & 1) === 0) return cancel();
    const far = Math.hypot(e.clientX - now.from[0], e.clientY - now.from[1]) >= DRAG_FROM;
    if (!now.active && far) {
      now.active = true;
      // Not before: a captured pointer takes the click away from the card.
      e.currentTarget.setPointerCapture(e.pointerId);
    }
    const to = at(e);
    if (now.active) setMoved((old) => ({ ...old, [now.pk]: to }));
  };
  const up = (e: PointerEvent) => {
    const now = drag.current;
    if (now?.active) {
      dragged.current = true;
      void put(now.pk, at(e));
    }
    drag.current = null;
  };
  const cancel = () => {
    const now = drag.current;
    drag.current = null;
    if (now?.active) putBack(now.pk);
  };
  const key = (e: KeyboardEvent, pk: string, [x, y]: Place) => {
    const by = ARROWS[e.key];
    if (!by) return;
    e.preventDefault();
    void put(pk, [x + by[0], y + by[1]]);
  };

  const places = pcs.map(place);
  return (
    <>
      <p className="mb-2 text-xs text-muted">{t("room.layout_help")}</p>
      <div
        className="relative"
        style={{
          width: Math.max(0, ...places.map(([x]) => x)) + width,
          height: Math.max(0, ...places.map(([, y]) => y)) + height,
        }}
      >
        {pcs.map((pc, i) => {
          const [x, y] = places[i]!;
          return (
            <div
              key={pc.agent_pk}
              data-testid={`place-${pc.agent_pk}`}
              className="absolute grid cursor-move touch-none select-none"
              style={{ left: x, top: y, width }}
              onPointerDown={(e) => down(e, pc.agent_pk, [x, y])}
              onPointerMove={move}
              onPointerUp={up}
              onPointerCancel={cancel}
              onKeyDown={(e) => key(e, pc.agent_pk, [x, y])}
              onClickCapture={(e) => {
                if (dragged.current) e.stopPropagation();
                dragged.current = false;
              }}
            >
              {card(pc)}
            </div>
          );
        })}
      </div>
    </>
  );
}
