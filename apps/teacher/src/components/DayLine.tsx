import { Icon, t } from "@linor/ui-kit";
import { useCallback, useEffect, useLayoutEffect, useMemo, useRef, useState, type CSSProperties } from "react";
import { durationText, hourText } from "../text";
import { SIGNS, type Line, type Piece, type Run, type Thing } from "../timeline";

/** One computer and who sat there that day. */
export interface Seat {
  pk: string;
  name: string;
  lines: Line[];
}

/** A computer, or something that was done there. */
export interface Picked {
  pk: string;
  start?: number;
  run?: string;
}

export const runId = (run: Run): string => `${run.key} ${run.from}`;

const MINUTE = 60_000;
/** Pixels of one minute: to begin with, and from the closest. */
const FIRST_SCALE = 12;
const MAX_SCALE = 60;
const STEPS = [5, 10, 15, 30, 60];
/** The line with the hours, above the rows. */
const HEAD = 42;

const between = (low: number, value: number, high: number) => Math.min(high, Math.max(low, value));
const still = () => window.matchMedia?.("(prefers-reduced-motion: reduce)").matches ?? false;

/** `13:05 – 13:20` */
export const spanText = ({ from, to }: { from: number; to: number }, now: number | null): string =>
  `${hourText(from)} – ${now !== null && to >= now ? t("history.now") : hourText(to)}`;

/** The hours that hold everything of the day. */
function hoursOf(seats: Seat[], day: number, now: number | null): [number, number] {
  const lines = seats.flatMap((seat) => seat.lines);
  const first = Math.min(...lines.map((l) => l.from), now ?? Infinity, ...(lines.length === 0 ? [day + 480 * MINUTE] : []));
  const last = Math.max(...lines.map((l) => l.to), now === null ? 0 : now + 10 * MINUTE);
  const from = day + Math.floor((first - day) / (60 * MINUTE)) * 60 * MINUTE;
  return [from, Math.max(from + 60 * MINUTE, day + Math.ceil((last - day) / (30 * MINUTE)) * 30 * MINUTE)];
}

/** Everything that was open at one time; it stays at its button while the line moves. */
function Together({ piece, now, chip, box, side, onClose }: {
  piece: Piece;
  now: number | null;
  chip: () => Element | null;
  box: HTMLElement | null;
  side: number;
  onClose: () => void;
}) {
  const popup = useRef<HTMLDivElement>(null);
  const place = useCallback(() => {
    const el = popup.current;
    const at = chip()?.getBoundingClientRect();
    const view = box?.getBoundingClientRect();
    if (!el || !view) return;
    if (!at || at.left < view.left + side || at.right > view.right + 4 || at.top < view.top + HEAD - 4 || at.bottom > view.bottom)
      return onClose();
    const middle = at.left + at.width / 2;
    const left = between(12, middle - el.offsetWidth / 2, window.innerWidth - el.offsetWidth - 12);
    const up = at.bottom + 10 + el.offsetHeight > window.innerHeight - 8;
    el.style.left = `${left}px`;
    el.style.top = `${up ? at.top - 10 - el.offsetHeight : at.bottom + 10}px`;
    el.style.setProperty("--tip", `${middle - left}px`);
    el.toggleAttribute("data-up", up);
  }, [chip, box, side, onClose]);
  // After every drawing: the button may have moved.
  useLayoutEffect(place);
  useEffect(() => {
    const away = (e: Event) => {
      if (e instanceof KeyboardEvent ? e.key === "Escape" : !(e.target as Element).closest("[data-together]")) onClose();
    };
    box?.addEventListener("scroll", place);
    window.addEventListener("resize", place);
    document.addEventListener("pointerdown", away);
    document.addEventListener("keydown", away);
    return () => {
      box?.removeEventListener("scroll", place);
      window.removeEventListener("resize", place);
      document.removeEventListener("pointerdown", away);
      document.removeEventListener("keydown", away);
    };
  }, [box, place, onClose]);
  const many = piece.together.length > 1;
  const title = many ? t("history.together", { count: piece.together.length }) : t("history.open_then");
  const item = (thing: Thing, time: string, bad = false) => (
    <li
      key={`${thing.key} ${thing.from}`}
      className={`grid min-h-10 grid-cols-[1.25rem_minmax(0,1fr)_auto] items-center gap-2.5 border-line ${bad ? "text-danger" : "border-t"}`}
    >
      <Icon name={SIGNS[thing.sign][0]} />
      <b className="leading-tight wrap-anywhere">{thing.name}</b>
      <time className="text-xs text-muted">{time}</time>
    </li>
  );
  return (
    <div
      ref={popup}
      data-together
      role="dialog"
      aria-label={title}
      className="fixed top-0 left-0 z-20 w-75 rounded-lg border-[1.5px] border-ink bg-white px-4 pt-3.5 pb-2 shadow-pop before:absolute before:-top-[7.5px] before:left-(--tip) before:-ml-1.5 before:size-3 before:rotate-45 before:border-t-[1.5px] before:border-l-[1.5px] before:border-ink before:bg-white data-up:before:top-auto data-up:before:-bottom-[7.5px] data-up:before:rotate-225"
    >
      <b className="block text-[1.0625rem] font-extrabold">{title}</b>
      <span className="text-xs text-muted">{spanText(piece, now)}</span>
      <div className="mt-2 max-h-76 overflow-y-auto">
        <ul>{piece.together.map((thing) => item(thing, spanText(thing, now)))}</ul>
        {piece.tries.length > 0 && (
          <>
            <h4 className="mt-2 border-t border-line pt-2.5 text-xs font-bold text-danger">{t("history.attempt")}</h4>
            <ul>{piece.tries.map((run) => item(run, hourText(run.from) + (run.count > 1 ? `, × ${run.count}` : ""), true))}</ul>
          </>
        )}
      </div>
    </div>
  );
}

const CHIP =
  "absolute top-1/2 z-1 inline-flex h-5.5 -translate-y-1/2 translate-x-[calc(-100%-8px)] items-center justify-center gap-1.25 rounded-full border-[1.5px] text-xs leading-none font-bold after:absolute after:-inset-1.25";

/** One block of the line and, at its end, the button with everything that was open then. */
function Block({ pc, line, piece, scale, from, picked, open, onPick, onOpen }: {
  pc: string;
  line: Line;
  piece: Piece;
  scale: number;
  from: number;
  picked: Picked | null;
  open: boolean;
  onPick: () => void;
  onOpen: () => void;
}) {
  const { run, together, tries } = piece;
  const bad = run.kind === "bad";
  const mine = picked !== null;
  const on = picked?.run === runId(run);
  const wide = ((piece.to - piece.from) / MINUTE) * scale;
  const tried = tries.length > 0;
  const count = together.length > 1 && wide >= (tried ? 92 : 66);
  const more = !bad && (count || (tried && wide >= 30));
  const room = more ? (count ? 28 : 0) + (tried ? 26 : 0) : 0;
  const name = piece.more > 0 ? `${run.name} +${piece.more}` : run.name;
  const text = wide > Math.min(96, name.length * 8.5 + 46) + room;
  const place = (ms: number) => `calc(var(--z) * ${(ms - from) / MINUTE}px)`;
  const others = together.slice(1).map((thing) => thing.name);
  const openThen = others.length > 0 && `${t("history.open_then")}: ${others.join(", ")}`;
  const attempts = tried && `${t("history.attempt")}: ${tries.map((r) => r.name).join(", ")}`;
  const who = line.sitting.name ?? t(line.sitting.student_id === null ? "history.unsigned" : "history.gone");
  const say = [
    `${pc}, ${name} (${t(SIGNS[run.sign][1])}), ${bad ? `${t("history.refused")}, ` : ""}${spanText(piece, line.live ? line.to : null)}, ${who}`,
    openThen,
    attempts,
  ].filter(Boolean).join(". ");
  const look = bad
    ? "border-transparent bg-danger text-white"
    : run.kind === "site"
      ? "border-[#b9bab5] bg-white"
      : "border-transparent bg-sunk";
  const inside = on && !bad ? "bg-ink text-white" : "";
  const sign = <Icon name={SIGNS[run.sign][0]} className={`size-4.5 ${bad || on ? "" : "opacity-70"}`} />;
  return (
    <>
      <button
        type="button"
        aria-pressed={on}
        aria-label={say}
        title={say}
        onClick={onPick}
        style={{ left: place(piece.from), width: `calc(var(--z) * ${(piece.to - piece.from) / MINUTE}px - 2px)` }}
        className={`absolute inset-y-0.5 flex min-w-0.5 cursor-[inherit] overflow-clip rounded-lg border-[1.5px] p-0 text-left text-[0.9375rem] font-bold whitespace-nowrap hover:z-1 hover:border-ink aria-pressed:z-1 aria-pressed:border-ink aria-pressed:ring-[1.5px] aria-pressed:ring-ink ${look} ${mine && !bad ? "border-ink" : ""}`}
      >
        <span
          className={`flex min-w-0 flex-1 items-center ${inside} ${text ? "px-2" : "justify-center"}`}
          style={more && (text || wide >= 66) ? { paddingRight: room + 14 } : undefined}
        >
          {text ? (
            <span className="sticky left-[calc(var(--pc)+9px)] flex min-w-0 items-center gap-1.5">
              {sign}
              <span className="truncate">{name}</span>
              {run.kind === "app" && wide > 220 && run.note !== "" && (
                <small className={`truncate text-xs font-medium ${on ? "text-line" : "text-muted"}`}>{run.note}</small>
              )}
            </span>
          ) : (
            wide >= 22 && (!more || wide >= 66) && sign
          )}
        </span>
      </button>
      {more && (
        <button
          type="button"
          data-together
          aria-haspopup="dialog"
          aria-expanded={open}
          aria-label={[`${t("history.open_then")}: ${together.map((thing) => thing.name).join(", ")}`, attempts].filter(Boolean).join(". ")}
          title={[openThen, attempts].filter(Boolean).join(". ")}
          onClick={onOpen}
          style={{ left: place(piece.to) }}
          className={`${CHIP} ${count ? `min-w-7.5 bg-white px-1.25 text-ink hover:bg-ground ${tried ? "border-danger" : on ? "border-white" : "border-field hover:border-ink"}` : `w-6 bg-danger text-white hover:bg-danger-strong ${on ? "border-white" : "border-danger"}`}`}
        >
          {tried && <Icon name="ban" className={count ? "-ml-1.25 h-4.75 w-5 rounded-l-full bg-danger p-0.5 text-white" : "size-4"} />}
          {count && `+${together.length - 1}`}
        </button>
      )}
    </>
  );
}

/** A long name is cut in the middle: names of one school often differ at the end. */
function PcName({ name }: { name: string }) {
  const cut = name.length > 12 ? name.length - 8 : name.length;
  return (
    <>
      <span className="truncate whitespace-pre">{name.slice(0, cut)}</span>
      <span className="shrink-0">{name.slice(cut)}</span>
    </>
  );
}

const STEP = "flex h-8.5 w-10 items-center justify-center rounded-lg bg-ground hover:bg-sunk disabled:opacity-40";

/** One day of a room as a line of time: a row for every computer. `now` only for today. */
export function DayLine({ seats, day, now, picked, onPick }: {
  seats: Seat[];
  day: number;
  now: number | null;
  picked: Picked | null;
  onPick: (picked: Picked | null) => void;
}) {
  const [box, setBox] = useState<HTMLDivElement | null>(null);
  const [wanted, setScale] = useState(FIRST_SCALE);
  const [size, setSize] = useState({ width: 984, height: 648, window: 1440 });
  const [pop, setPop] = useState<string>();
  const closePop = useCallback(() => setPop(undefined), []);
  const chip = useCallback(() => box?.querySelector("[aria-expanded=true]") ?? null, [box]);

  const [from, to] = useMemo(() => hoursOf(seats, day, now), [seats, day, now]);
  const minutes = (to - from) / MINUTE;
  const longest = Math.max(0, ...seats.map((seat) => seat.name.length));
  const side = between(112, Math.round(longest * 9.5 + 24), size.window < 1100 ? 132 : 190);
  /** The whole day in the window. */
  const fit = between(0.5, (size.width - side - 2) / minutes, 8);
  const scale = between(fit, wanted, MAX_SCALE);
  const rowHeight = between(32, Math.floor((size.height - HEAD - 14) / Math.max(1, seats.length)), 46);

  // What the listeners of the mouse need, always the last of it.
  const last = useRef({ scale, fit, side });
  const move = useRef({ current: FIRST_SCALE, goal: 0, x: 0, frame: 0, drawn: 0, dragged: false });
  useLayoutEffect(() => {
    last.current = { scale, fit, side };
    if (move.current.goal === 0) move.current.current = scale;
  }, [scale, fit, side]);

  /** Closer or farther; the minute at `x` of the window stays where it is. */
  const zoom = useCallback(
    (next: number, x?: number) => {
      const m = move.current;
      if (!box) return;
      // Between two drawings only the scale changes, so the line moves smoothly; names are
      // drawn again a few times a second.
      const step = (time: number) => {
        const left = m.goal - m.current;
        const near = still() || Math.abs(left) < m.current * 0.02;
        const scaled = near ? m.goal : m.current + left * 0.4;
        const minute = (box.scrollLeft + m.x) / m.current;
        m.current = scaled;
        (box.firstElementChild as HTMLElement).style.setProperty("--z", String(scaled));
        box.scrollLeft = minute * scaled - m.x;
        m.frame = near ? 0 : requestAnimationFrame(step);
        if (near) m.goal = 0;
        if (near || time - m.drawn > 160) {
          m.drawn = time;
          setScale(scaled);
        }
      };
      m.goal = between(last.current.fit, next, MAX_SCALE);
      m.x = Math.max(0, (x ?? (box.clientWidth + last.current.side) / 2) - last.current.side);
      if (m.frame === 0) m.frame = requestAnimationFrame(step);
    },
    [box],
  );
  const aim = () => move.current.goal || scale;

  useEffect(() => {
    if (!box) return;
    const m = move.current;
    const measure = () => setSize({ width: box.clientWidth, height: box.offsetHeight, window: window.innerWidth });
    const wheel = (e: WheelEvent) => {
      if (e.shiftKey || Math.abs(e.deltaX) > Math.abs(e.deltaY) || (e.target as Element).closest("[data-pc]")) return;
      e.preventDefault();
      const delta = between(-200, e.deltaY * (e.deltaMode === 0 ? 1 : 33), 200);
      const x = e.clientX - box.getBoundingClientRect().left;
      zoom((m.goal || last.current.scale) * Math.exp(-delta * (e.ctrlKey ? 0.01 : 0.002)), x);
    };
    // The line can also be pulled with the mouse.
    const grab = (e: PointerEvent) => {
      m.dragged = false;
      if (e.button !== 0 || e.pointerType !== "mouse" || e.target === box) return;
      if ((e.target as Element).closest("[data-pc], [data-together]")) return;
      const at = { x: e.clientX, y: e.clientY, left: box.scrollLeft, top: box.scrollTop };
      const pull = (now: PointerEvent) => {
        if (!m.dragged && Math.hypot(now.clientX - at.x, now.clientY - at.y) < 5) return;
        m.dragged = true;
        box.scrollLeft = at.left + at.x - now.clientX;
        box.scrollTop = at.top + at.y - now.clientY;
      };
      const done = () => {
        window.removeEventListener("pointermove", pull);
        window.removeEventListener("pointerup", done);
        window.removeEventListener("pointercancel", done);
      };
      window.addEventListener("pointermove", pull);
      window.addEventListener("pointerup", done);
      window.addEventListener("pointercancel", done);
    };
    const click = (e: MouseEvent) => {
      if (!m.dragged) return;
      m.dragged = false;
      e.stopPropagation();
    };
    measure();
    box.addEventListener("wheel", wheel, { passive: false });
    box.addEventListener("pointerdown", grab);
    box.addEventListener("click", click, true);
    window.addEventListener("resize", measure);
    return () => {
      cancelAnimationFrame(m.frame);
      m.frame = 0;
      box.removeEventListener("wheel", wheel);
      box.removeEventListener("pointerdown", grab);
      box.removeEventListener("click", click, true);
      window.removeEventListener("resize", measure);
    };
  }, [box, zoom]);

  // What is chosen, or the last thing of today, comes into view.
  const seen = useRef<{ day?: number; picked?: Picked | null }>({});
  useLayoutEffect(() => {
    // New data of the same day leave the line where the teacher has pulled it.
    if (!box || (seen.current.day === day && seen.current.picked === picked)) return;
    const sameDay = seen.current.day === day;
    seen.current = { day, picked };
    const { scale, side } = last.current;
    const see = box.clientWidth - side;
    const at = (ms: number) => ((ms - from) / MINUTE) * scale;
    const row = seats.findIndex((seat) => seat.pk === picked?.pk);
    const run = seats[row]?.lines.find((l) => l.from === picked?.start)?.runs.find((r) => runId(r) === picked?.run);
    if (run) {
      const line = box.querySelectorAll<HTMLElement>("[data-row]")[row];
      if (line && (line.offsetTop < box.scrollTop + HEAD || line.offsetTop + line.offsetHeight > box.scrollTop + box.clientHeight))
        box.scrollTop = line.offsetTop - box.clientHeight / 2;
      if (at(run.from) < box.scrollLeft || at(run.to) > box.scrollLeft + see)
        box.scrollLeft = Math.max(0, (at(run.from) + at(run.to) - see) / 2);
    } else if (!sameDay) {
      box.scrollLeft = now === null ? 0 : at(to) - see;
    }
  }, [box, seats, picked, day, now, from, to]);

  const step = STEPS.find((n) => n * scale >= 200) ?? 60;
  const width = (ms: number) => `calc(var(--z) * ${ms / MINUTE}px)`;
  const slots = Array.from({ length: Math.ceil(minutes / step) }, (_, i) => {
    const begin = from + i * step * MINUTE;
    const end = Math.min(to, begin + step * MINUTE);
    const covered = now !== null && now >= begin && ((now - begin) / MINUTE) * scale < 150;
    const short = ((to - begin) / MINUTE) * scale < 115;
    return { begin, end, text: covered ? "" : short ? hourText(begin) : `${hourText(begin)} – ${hourText(end)}` };
  });
  const dayWidth = { width: width(to - from) };
  const inView = durationText(Math.min(minutes, (size.width - side) / scale) * MINUTE);
  const hour = (by: number) => box?.scrollBy({ left: by * 60 * scale, behavior: still() ? "auto" : "smooth" });
  const shown = pop === undefined ? undefined : seats
    .flatMap((seat) => seat.lines.flatMap((line) => line.pieces.map((piece) => ({ id: pieceId(seat, piece), piece }))))
    .find((p) => p.id === pop)?.piece;

  return (
    <>
      <div
        ref={setBox}
        role="region"
        aria-label={t("history.day_line")}
        tabIndex={0}
        className="relative min-h-0 flex-1 overflow-auto [scrollbar-gutter:stable] [scrollbar-color:#b9bab5_transparent] [scrollbar-width:thin]"
      >
        <div
          className="flex min-h-full w-max min-w-full cursor-grab flex-col select-none active:cursor-grabbing"
          style={{ "--pc": `${side}px`, "--z": scale } as CSSProperties}
        >
          <div className="sticky top-0 z-4 flex h-10 shrink-0 border-b-2 border-ink bg-white">
            <div data-pc className="sticky left-0 z-3 flex w-(--pc) shrink-0 gap-1 border-r border-[#b9bab5] bg-white pb-1">
              <button type="button" className={STEP} aria-label={t("history.hour_before")} title={t("history.hour_before")} onClick={() => hour(-1)}>
                <Icon name="left" />
              </button>
              <button type="button" className={STEP} aria-label={t("history.hour_after")} title={t("history.hour_after")} onClick={() => hour(1)}>
                <Icon name="right" />
              </button>
            </div>
            <div className="relative shrink-0" style={dayWidth}>
              {slots.map((slot) => (
                <span
                  key={slot.begin}
                  className="absolute inset-y-0 border-l border-[#b9bab5] pt-1.75 pl-2.25 font-bold whitespace-nowrap"
                  style={{ left: width(slot.begin - from), width: width(slot.end - slot.begin) }}
                >
                  <span className="sticky left-[calc(var(--pc)+9px)]">{slot.text}</span>
                </span>
              ))}
              {now !== null && (
                <span
                  className="absolute top-1.5 z-1 -translate-x-1/2 rounded-sm bg-green px-1.75 py-0.5 text-xs font-bold text-white"
                  style={{ left: width(now - from) }}
                >
                  {hourText(now)}
                </span>
              )}
            </div>
          </div>
          {seats.map((seat) => {
            const on = picked?.pk === seat.pk && picked.start === undefined;
            return (
              <div key={seat.pk} data-row className="flex shrink-0 border-b border-sunk" style={{ height: rowHeight }}>
                <button
                  type="button"
                  data-pc
                  aria-pressed={on}
                  aria-label={t("history.who_at", { name: seat.name })}
                  title={t("history.who_at", { name: seat.name })}
                  onClick={() => onPick(on ? null : { pk: seat.pk })}
                  className={`sticky left-0 z-3 flex w-(--pc) shrink-0 items-center overflow-hidden border-r border-[#b9bab5] bg-white pr-2 text-left text-[0.96875rem] whitespace-nowrap underline-offset-3 hover:underline aria-pressed:rounded-lg aria-pressed:bg-ink aria-pressed:pl-2 aria-pressed:text-white aria-pressed:no-underline ${seat.lines.length > 0 ? "font-bold" : "font-medium text-muted"}`}
                >
                  <PcName name={seat.name} />
                </button>
                <div className="relative shrink-0" style={dayWidth}>
                  {slots.map((slot) => (
                    <span key={slot.begin} className="absolute inset-y-0 w-px bg-line" style={{ left: width(slot.begin - from) }} />
                  ))}
                  {now !== null && <span className="absolute inset-y-0 w-0.5 bg-green" style={{ left: width(now - from) }} />}
                  {seat.lines.map((line) => {
                    const mine = picked?.pk === seat.pk && picked.start === line.from ? picked : null;
                    return line.pieces.map((piece) => {
                      const id = pieceId(seat, piece);
                      const pick = { pk: seat.pk, start: line.from, run: runId(piece.run) };
                      return (
                        <Block
                          key={id}
                          pc={seat.name}
                          line={line}
                          piece={piece}
                          scale={scale}
                          from={from}
                          picked={mine}
                          open={pop === id}
                          onPick={() => onPick(mine?.run === pick.run ? null : pick)}
                          onOpen={() => {
                            setPop(pop === id ? undefined : id);
                            onPick(pick);
                          }}
                        />
                      );
                    });
                  })}
                </div>
              </div>
            );
          })}
        </div>
      </div>
      {shown && <Together piece={shown} now={now} chip={chip} box={box} side={side} onClose={closePop} />}
      <div className="flex min-h-10 flex-wrap items-center gap-x-5.5 gap-y-1 pt-1 pb-1.5 text-xs text-muted">
        <Legend look="bg-sunk" text={t("history.program")} />
        <Legend look="border-[1.5px] border-[#b9bab5]" text={t("history.site")} />
        <Legend look="bg-danger" text={t("history.attempt")} />
        {now !== null && <Legend look="w-0.5! bg-green" text={t("history.now_line")} />}
        <span>{t("history.note")}</span>
        <div role="group" aria-label={t("history.scale")} className="ml-auto flex items-center gap-1.5 text-ink">
          <button
            type="button"
            disabled={scale <= fit + 0.01}
            onClick={() => zoom(0)}
            className={`${STEP} w-auto px-3 text-[0.9375rem] font-bold`}
          >
            {t("history.whole_day")}
          </button>
          <button
            type="button"
            className={STEP}
            aria-label={t("history.farther")}
            title={t("history.farther")}
            disabled={scale <= fit + 0.01}
            onClick={() => zoom(aim() / 1.5)}
          >
            <Icon name="minus" />
          </button>
          <input
            type="range"
            min="0"
            max="100"
            aria-label={t("history.scale")}
            aria-valuetext={t("history.in_view", { time: inView })}
            title={t("history.in_view", { time: inView })}
            value={Math.round((Math.log(scale / fit) / Math.log(MAX_SCALE / fit)) * 100)}
            onChange={(e) => zoom(fit * (MAX_SCALE / fit) ** (Number(e.target.value) / 100))}
            className="w-30 cursor-pointer accent-ink"
          />
          <button
            type="button"
            className={STEP}
            aria-label={t("history.closer")}
            title={t("history.closer")}
            disabled={scale >= MAX_SCALE}
            onClick={() => zoom(aim() * 1.5)}
          >
            <Icon name="plus" />
          </button>
        </div>
      </div>
    </>
  );
}

const pieceId = (seat: Seat, piece: Piece) => `${seat.pk} ${runId(piece.run)} ${piece.from}`;

function Legend({ look, text }: { look: string; text: string }) {
  return (
    <span className="inline-flex items-center gap-2">
      <i className={`h-3.5 w-5.5 rounded-sm ${look}`} />
      {text}
    </span>
  );
}
