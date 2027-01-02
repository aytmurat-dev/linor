import { Button, Icon, Note, t, type IconName } from "@linor/ui-kit";
import type { ReactNode } from "react";
import type * as api from "../api";
import { dayText, durationText, hourText, weekday } from "../text";
import { SIGNS, type Line } from "../timeline";
import { runId, spanText, type Picked, type Seat } from "./DayLine";
import { Attempts, TOPS, whoText, whyText, type Go, type Tops } from "./HistoryTables";

const ROW =
  "grid min-h-11 w-full items-center gap-x-2.5 border-b border-line py-1.25 text-left enabled:hover:bg-sunk enabled:hover:shadow-[-8px_0_0_var(--color-sunk),8px_0_0_var(--color-sunk)]";
const SMALL = "block text-xs leading-tight text-muted wrap-anywhere";
const NAME = "leading-tight font-bold wrap-anywhere";

/** What is open at the right of a page. */
export function Pane({ children }: { children: ReactNode }) {
  return (
    <aside
      aria-label={t("history.detail")}
      className="w-100 shrink-0 overflow-y-auto border-t border-l border-line bg-ground px-6 pt-5 pb-6 select-text max-xl:w-84 max-xl:px-4.5 max-[1100px]:w-75 max-[1100px]:px-4 max-[760px]:w-auto"
    >
      {children}
    </aside>
  );
}

function Title({ text, onClose, children }: { text: string; onClose?: () => void; children?: ReactNode }) {
  return (
    <>
      <div className="flex items-start gap-2">
        <h2 className="text-2xl leading-tight font-extrabold wrap-anywhere">{text}</h2>
        {onClose && (
          <button
            type="button"
            aria-label={t("common.close")}
            title={t("common.close")}
            onClick={onClose}
            className="-mt-2 -mr-2.5 ml-auto flex size-11 shrink-0 items-center justify-center rounded-md hover:bg-sunk"
          >
            <Icon name="x" className="size-5.5" />
          </button>
        )}
      </div>
      <div className="mt-1 text-muted">{children}</div>
    </>
  );
}

const Head = ({ text, side }: { text: string; side?: string }) => (
  <h3 className="mt-6 mb-1.5 flex justify-between gap-2 font-extrabold">
    {text}
    {side !== undefined && <span className="font-semibold text-muted">{side}</span>}
  </h3>
);

const weekText = (ms: number) => `${dayText(ms)}, ${weekday(ms)}`;

/** Sites that were only asked for by name: the browser tells no pages. */
const noPages = (sittings: api.Sitting[]) => sittings.some((s) => s.acts.some((act) => act.kind === "dns_ok"));

const NoPages = ({ pc }: { pc: string }) => (
  <Note role="note" className="mt-4">
    {t("history.no_pages", { list: pc })}
  </Note>
);

/** Nothing is chosen on the line: the day in short, and what the signs mean. */
export function DayPane({ day, seats, onPick }: { day: number; seats: Seat[]; onPick: (picked: Picked) => void }) {
  const used = seats.filter((seat) => seat.lines.length > 0);
  const students = new Set(used.flatMap((seat) => seat.lines.map((l) => l.sitting.student_id)).filter(Boolean));
  const attempts = used.flatMap((seat) =>
    seat.lines.flatMap((line) => {
      const runs = line.runs.filter((run) => run.kind === "bad");
      // The same thing in one sitting is one row.
      return [...new Set(runs.map((run) => run.full))].map((name) => {
        const same = runs.filter((run) => run.full === name);
        return { seat, line, run: same[0]!, count: same.reduce((sum, run) => sum + run.count, 0) };
      });
    }),
  );
  return (
    <Pane>
      <Title text={weekText(day)}>{t("history.day_sum", { pcs: used.length, students: students.size })}</Title>
      <Head text={t("history.blocked_all")} />
      {attempts.length === 0 && (
        <p className="flex items-center gap-2 font-semibold text-green">
          <Icon name="check" />
          {t("history.blocked_none")}
        </p>
      )}
      {attempts
        .sort((a, b) => b.run.from - a.run.from)
        .map(({ seat, line, run, count }) => (
          <button
            key={`${seat.pk} ${runId(run)}`}
            type="button"
            onClick={() => onPick({ pk: seat.pk, start: line.from, run: runId(run) })}
            className={`${ROW} grid-cols-[2.75rem_minmax(0,1fr)_auto]`}
          >
            <time className="text-[0.9375rem] text-muted">{hourText(run.from)}</time>
            <span>
              <b className={NAME}>{run.name}</b>
              <small className={SMALL}>{`${whoText(line.sitting)}, ${seat.name}`}</small>
            </span>
            {count > 1 && <b>{`× ${count}`}</b>}
          </button>
        ))}
      <Head text={t("history.signs")} />
      <ul className="grid grid-cols-2 gap-x-3 gap-y-2.5 pt-1 text-[0.9375rem]">
        {Object.values(SIGNS).map(([icon, text]) => (
          <li key={icon} className="flex items-center gap-2.5">
            <Icon name={icon} className="size-4.5" />
            {t(text)}
          </li>
        ))}
      </ul>
    </Pane>
  );
}

/** Who sat at a computer in the last days. `rows` come newest first. */
export function PcPane({ name, rows, onPick, onClose }: {
  name: string;
  rows: api.Sitting[] | undefined;
  onPick: (sitting: api.Sitting) => void;
  onClose: () => void;
}) {
  const days = [...new Set(rows?.map((s) => weekText(s.start_ms)))];
  return (
    <Pane>
      <Title text={name} onClose={onClose}>{t("history.last_week")}</Title>
      {rows && noPages(rows) && <NoPages pc={name} />}
      {rows?.length === 0 && <p role="status" className="mt-6 font-semibold">{t("history.nobody_sat")}</p>}
      {days.map((day) => (
        <section key={day}>
          <Head text={day} />
          {rows?.filter((s) => weekText(s.start_ms) === day).toReversed().map((s) => (
            <button
              key={s.start_ms}
              type="button"
              onClick={() => onPick(s)}
              className={`${ROW} grid-cols-[6.5rem_minmax(0,1fr)_auto]`}
            >
              <time className="text-[0.9375rem] text-muted">{`${hourText(s.start_ms)} – ${hourText(s.end_ms)}`}</time>
              <b className={NAME}>{whoText(s)}</b>
              <Attempts count={s.blocked} />
            </button>
          ))}
        </section>
      ))}
    </Pane>
  );
}

interface Did {
  id: string;
  at: number;
  icon: IconName;
  name: string;
  note: string;
  count: number;
  bad: boolean;
}

/** What one student did at one computer. `student`: the page is about them, so the day is told. */
export function SittingPane({ line, picked, student = false, go, onPick, onClose }: {
  line: Line;
  picked?: string | undefined;
  student?: boolean;
  go: Go;
  onPick?: (run: string) => void;
  onClose?: () => void;
}) {
  const s = line.sitting;
  const now = line.live ? line.to : null;
  const time = `${spanText(line, now)}, ${durationText(line.to - line.from)}`;
  const list: Did[] = [
    ...line.runs.map((run) => {
      const bad = run.kind === "bad";
      return {
        id: runId(run),
        at: run.from,
        icon: SIGNS[run.sign][0],
        name: run.full,
        note: bad
          ? `${t("history.refused")}. ${run.note}`
          : [run.note, durationText(run.to - run.from)].filter(Boolean).join(", "),
        count: run.count,
        bad,
      };
    }),
    ...s.acts
      .filter((act) => act.kind === "dns_ok")
      .map((act) => ({ id: `dns ${act.ts_ms}`, at: act.ts_ms, icon: "web" as const, name: act.name, note: "", count: 1, bad: false })),
  ].sort((a, b) => a.at - b.at);
  return (
    <Pane>
      <Title text={student ? weekText(line.from) : whoText(s)} {...(onClose && { onClose })}>
        {student ? (
          `${s.pc_name}, ${time}`
        ) : (
          <>
            <p>{[s.class !== null && t("room.class", { name: s.class }), s.pc_name].filter(Boolean).join(", ")}</p>
            <p>{`${dayText(line.from)}, ${time}`}</p>
          </>
        )}
      </Title>
      <div className="mt-3.5 flex flex-wrap gap-2">
        {!student && s.student_id !== null && s.name !== null && (
          <Button small kind="secondary" icon="person" onClick={() => s.student_id !== null && go.student(s.student_id, line.from)}>
            {t("history.of_student")}
          </Button>
        )}
        <Button small kind="secondary" icon="room" className="max-w-full" onClick={() => go.pc(s.agent_pk)}>
          <span className="truncate">{t("history.of_pc", { name: s.pc_name })}</span>
        </Button>
      </div>
      {noPages([s]) && <NoPages pc={s.pc_name} />}
      <Head text={t("history.did")} />
      <ol>
        {list.map((did) => {
          const on = picked === did.id;
          const tone = on ? "" : did.bad ? "text-danger" : "";
          return (
            <li key={did.id}>
              <button
                type="button"
                aria-pressed={on}
                disabled={!onPick || did.id.startsWith("dns")}
                onClick={() => onPick?.(did.id)}
                className={`${ROW} grid-cols-[2.75rem_1.25rem_minmax(0,1fr)_auto] aria-pressed:border-ink aria-pressed:bg-ink aria-pressed:text-white aria-pressed:shadow-[-10px_0_0_var(--color-ink),10px_0_0_var(--color-ink)]`}
              >
                <time className={`text-[0.9375rem] ${on ? "" : "text-muted"}`}>{hourText(did.at)}</time>
                <Icon name={did.icon} className={`size-4.5 ${tone}`} />
                <span>
                  <b className={`${NAME} ${tone}`}>{did.name}</b>
                  {did.note !== "" && <small className={`${SMALL} ${on ? "text-white!" : ""}`}>{did.note}</small>}
                </span>
                {did.count > 1 && <b className={tone}>{`× ${did.count}`}</b>}
              </button>
            </li>
          );
        })}
      </ol>
      {s.more && <p className="mt-2 text-muted">{t("history.first_acts", { count: s.acts.length })}</p>}
    </Pane>
  );
}

/** Who opened a site or a program, or on which days one student did. */
export function TopPane({ top, name, all, period, go }: {
  top: api.Top;
  name: Tops;
  all: boolean;
  period: string;
  go: Go;
}) {
  const row = `${ROW} grid-cols-[minmax(0,1fr)_auto]`;
  const { count, value } = TOPS[name];
  return (
    <Pane>
      <Title text={top.name}>{[whyText(top, name), period].filter(Boolean).join(", ")}</Title>
      <Head text={t(all ? "history.who" : "history.day")} side={t(count)} />
      {all
        ? top.who.map(({ student_id: id, name, class: cls, pcs, value: n }) => (
            <button
              key={id ?? pcs.join()}
              type="button"
              disabled={id === null || name === null}
              onClick={() => id !== null && go.student(id)}
              className={row}
            >
              <span>
                <b className={NAME}>{whoText({ student_id: id, name })}</b>
                <small className={SMALL}>{[cls, pcs.join(", ")].filter(Boolean).join(", ")}</small>
              </span>
              <b className="whitespace-nowrap">{value(n)}</b>
            </button>
          ))
        : top.days.map((d) => (
            <div key={d.day_ms} className={row}>
              <span>
                <b className={NAME}>{dayText(d.day_ms)}</b>
                <small className={SMALL}>{weekday(d.day_ms)}</small>
              </span>
              <b className="whitespace-nowrap">{value(d.value)}</b>
            </div>
          ))}
    </Pane>
  );
}
