import { useEffect, useRef, useState, type KeyboardEvent, type PointerEvent, type ReactNode } from "react";
import { t } from "@linor/ui-kit";
import * as api from "../api";
import { useStore } from "../store";

// shortcut: every room is drawn with six computers in a row, until somebody asks for another number
export const COLUMNS = 6;
/** Between the places in pixels, as they are stored. */
const STEP = 200;
/** A shorter movement is a click. */
const DRAG_FROM = 6;
const KEYS: Record<string, number> = { ArrowLeft: -1, ArrowRight: 1, ArrowUp: -COLUMNS, ArrowDown: COLUMNS };

const place = (i: number): [number, number] => [(i % COLUMNS) * STEP, Math.floor(i / COLUMNS) * STEP];
const same = (a: string[], b: string[]) => a.length === b.length && a.every((x, i) => x === b[i]);

/** The computers as they stand in the room, row by row; those without a place come last. */
export function seatOrder<T extends Pick<api.PcInfo, "seat">>(pcs: T[]): T[] {
  const row = (pc: T) => (pc.seat ? Math.round(pc.seat[1] / STEP) : Infinity);
  return [...pcs].sort((a, b) => (row(a) === row(b) ? (a.seat?.[0] ?? 0) - (b.seat?.[0] ?? 0) : row(a) - row(b)));
}

/** The computer beside this one, as the arrow says. */
export const neighbour = (list: api.PcInfo[], pk: string, key: string): api.PcInfo | undefined => {
  const by = KEYS[key];
  return by === undefined ? undefined : list[list.findIndex((pc) => pc.agent_pk === pk) + by];
};

/** The computers in the order of the room and the exchange of two places. */
export function useSeats(pcs: api.PcInfo[]) {
  const { run, notify } = useStore();
  /** What the backend has not reported back yet. */
  const [wanted, setWanted] = useState<string[]>();
  const stored = seatOrder(pcs);
  const at = (pc: api.PcInfo) => {
    const i = wanted?.indexOf(pc.agent_pk) ?? 0;
    return i < 0 ? Infinity : i;
  };
  const list = wanted === undefined ? stored : [...stored].sort((a, b) => (at(a) === at(b) ? 0 : at(a) - at(b)));
  const keys = (l: api.PcInfo[]) => l.map((pc) => pc.agent_pk);
  if (wanted !== undefined && same(keys(stored), keys(list))) setWanted(undefined);

  const put = async (order: string[]) => {
    setWanted(order);
    const done = await run(async () => {
      for (const [i, pk] of order.entries()) {
        const [x, y] = place(i);
        const now = pcs.find((pc) => pc.agent_pk === pk)?.seat;
        if (now?.[0] !== x || now[1] !== y) await api.pcSeatSet(pk, [x, y]);
      }
    });
    if (!done) setWanted(undefined);
    return done;
  };
  const swap = async (a: string, b: string) => {
    const before = keys(list);
    const order = before.map((pk) => (pk === a ? b : pk === b ? a : pk));
    const name = (pk: string) => pcs.find((pc) => pc.agent_pk === pk)?.pc_name ?? pk;
    if (a === b || !(await put(order))) return;
    notify(t("room.swapped", { a: name(a), b: name(b) }), "info", {
      text: t("common.undo"),
      run: () => {
        // The places may have changed since: the same exchange takes it back.
        void run(async () => {
          await api.pcSeatSet(a, place(before.indexOf(a)));
          await api.pcSeatSet(b, place(before.indexOf(b)));
        });
      },
    });
  };
  /** An arrow does what the mouse does: with Shift where the arrows alone are in use. */
  const keyDown = (e: KeyboardEvent, pk: string, shift = true) => {
    const other = shift && !e.shiftKey ? undefined : neighbour(list, pk, e.key);
    if (!other) return;
    e.preventDefault();
    void swap(pk, other.agent_pk);
  };
  return { list, swap, keyDown };
}

/** Moves a thing with the mouse onto another one: both have the attributes of `props(id)`. */
export function useDrag(onDrop: (from: string, to: string) => void) {
  const [held, setHeld] = useState<{ id: string; x: number; y: number; to: string | undefined }>();
  const drop = useRef(onDrop);
  useEffect(() => {
    drop.current = onDrop;
  });
  const taken = useRef<Event>(undefined);
  /** The click after a movement must not choose anything. */
  const moved = useRef(false);
  const start = (id: string, e: PointerEvent<HTMLElement>) => {
    // A smaller thing inside this one has taken it already.
    if (taken.current === e.nativeEvent || e.button !== 0 || e.pointerType === "touch") return;
    taken.current = e.nativeEvent;
    moved.current = false;
    const { currentTarget: thing, clientX, clientY, pointerId } = e;
    let to: string | undefined;
    // A fast mouse leaves the thing before its first movement is seen there.
    const events = new AbortController();
    const end = () => {
      events.abort();
      setHeld(undefined);
    };
    const move = (now: globalThis.PointerEvent) => {
      // The button went up outside of the window.
      if ((now.buttons & 1) === 0) return end();
      const [x, y] = [now.clientX - clientX, now.clientY - clientY];
      if (!moved.current) {
        if (Math.hypot(x, y) < DRAG_FROM) return;
        moved.current = true;
        // Not before: a captured pointer takes the click away from the buttons inside.
        thing.setPointerCapture(pointerId);
      }
      // The held thing itself is on top there.
      const under = document.elementsFromPoint(now.clientX, now.clientY).filter((el) => !thing.contains(el));
      to = under.map((el) => el.closest<HTMLElement>("[data-drop]")?.dataset["drop"]).find((x) => x !== undefined);
      setHeld({ id, x, y, to });
    };
    const up = () => {
      end();
      if (to !== undefined && to !== id) drop.current(id, to);
    };
    window.addEventListener("pointermove", move, events);
    window.addEventListener("pointerup", up, events);
    window.addEventListener("pointercancel", end, events);
  };
  const props = (id: string) => ({
    "data-drop": id,
    onPointerDown: (e: PointerEvent<HTMLElement>) => start(id, e),
    onClickCapture: (e: { stopPropagation: () => void }) => {
      if (moved.current) e.stopPropagation();
      moved.current = false;
    },
    style:
      held?.id === id ? { transform: `translate(${held.x}px, ${held.y}px)`, zIndex: 30, opacity: 0.85 } : {},
  });
  return { props, aim: held?.to, holds: held?.id };
}

const GRID_COLUMN = ["col-start-1", "col-start-2", "col-start-4", "col-start-5", "col-start-7", "col-start-8"];
/** The place of the computer number `i`: they stand in pairs. */
export const column = (i: number): string => GRID_COLUMN[i % COLUMNS] ?? "";

/** The class from above. The line is its front. */
export function ClassGrid({ label, width, children }: {
  label: string;
  /** Of one tile in pixels; without it all of them fit. */
  width?: number | undefined;
  children: ReactNode;
}) {
  const tile = width === undefined ? "minmax(0, 1fr)" : `${width}px`;
  const pair = `repeat(2, ${tile})`;
  return (
    <div style={{ minWidth: "100%", width: width === undefined ? undefined : "max-content" }}>
      <div aria-hidden className="mb-4.5 h-1.25 bg-ink" />
      <div
        role="group"
        aria-label={label}
        className="grid gap-x-3.5 gap-y-5"
        style={{ gridTemplateColumns: `${pair} 10px ${pair} 10px ${pair}` }}
      >
        {children}
      </div>
    </div>
  );
}

/** Long names of computers differ at their end, so the middle is cut out. */
export function CutName({ text }: { text: string }) {
  const at = text.length > 8 ? text.length - 4 : text.length;
  return (
    <span className="flex min-w-0 whitespace-nowrap" title={at < text.length ? text : undefined}>
      <span className="truncate">{text.slice(0, at)}</span>
      {at < text.length && <span className="shrink-0">{text.slice(at)}</span>}
    </span>
  );
}

const TONES = {
  plain: "border-transparent bg-sunk text-ink",
  off: "border-dashed border-field bg-white text-muted",
  out: "border-line bg-white text-muted",
  bad: "border-danger bg-danger-soft text-danger-strong",
};
const FILLS = { link: "bg-link", green: "bg-green", pink: "bg-pink" };

/** One computer of the class without its picture. */
export function SeatTile({ i, pc, tone = "plain", fill, big, text, pressed, disabled = false, onClick }: {
  i: number;
  pc: api.PcInfo;
  tone?: keyof typeof TONES;
  /** A colour that rises over the tile. */
  fill?: keyof typeof FILLS | undefined;
  big?: string | undefined;
  text?: string;
  pressed?: boolean;
  disabled?: boolean;
  onClick?: () => void;
}) {
  const inside = (
    <>
      <span
        aria-hidden
        className={`absolute -inset-px origin-bottom transition-transform duration-500 ease-[cubic-bezier(.16,1,.3,1)] ${fill ? FILLS[fill] : ""}`}
        style={{ transform: fill ? "scaleY(1)" : "scaleY(0)" }}
      />
      <span className="relative flex items-start justify-between gap-2 font-tall text-[1.75rem] leading-none font-extrabold max-xl:text-[1.5rem]">
        <CutName text={pc.pc_name} />
        {big !== undefined && <span className="animate-pop">{big}</span>}
      </span>
      <span className="relative min-w-0 leading-tight">
        <span className="line-clamp-2 text-[0.9375rem] font-bold break-words max-xl:text-sm" title={pc.student?.name}>
          {pc.student?.name}
        </span>
        <span className="line-clamp-2 min-h-4.5 text-sm break-words">{text}</span>
      </span>
    </>
  );
  const look = `relative flex min-h-26 w-full min-w-0 flex-col justify-between gap-2 overflow-hidden rounded-lg border-[1.5px] px-3 py-2.5 text-left max-xl:px-2 ${fill ? "border-transparent text-white" : TONES[tone]} ${column(i)}`;
  return onClick ? (
    <button
      type="button"
      aria-pressed={pressed}
      disabled={disabled}
      onClick={onClick}
      className={`${look} hover:not-disabled:outline-2 hover:not-disabled:outline-ink`}
    >
      {inside}
    </button>
  ) : (
    <div className={look}>{inside}</div>
  );
}
