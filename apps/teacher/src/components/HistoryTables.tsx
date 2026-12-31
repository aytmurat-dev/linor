import { Icon, t, type IconName, type TextKey } from "@linor/ui-kit";
import { Fragment, useState, type ReactNode } from "react";
import type * as api from "../api";
import { dayText, durationText, hourText, reasonText } from "../text";

const TH = "border-b-[1.5px] border-ink px-3 py-2 text-left text-sm font-semibold whitespace-nowrap text-muted";
const TD = "h-12 border-b border-line px-3";
const NUM = "text-right whitespace-nowrap";
/** Not in a narrow window. */
const WIDE = "max-[860px]:hidden";
const LINK =
  "relative z-1 min-h-10 text-left font-bold hover:text-link hover:underline disabled:font-normal disabled:text-muted disabled:no-underline";

/** Whom a name or a computer opens. */
export interface Go {
  student: (id: string) => void;
  pc: (pk: string) => void;
}

interface Column {
  text: string;
  className?: string;
  /** Only for those who do not see the bars. */
  hidden?: boolean;
}

interface OpenRow {
  key: string;
  cells: ReactNode[];
  /** What the row holds; it is shown under it. */
  inside: ReactNode;
}

/** A table whose rows open; the first cell is the button. */
function OpenTable({ head, rows, first = false }: { head: Column[]; rows: OpenRow[]; first?: boolean }) {
  // Null: nobody has touched the rows yet.
  const [open, setOpen] = useState<string | null>(null);
  return (
    <table className="w-full tabular-nums">
      <thead>
        <tr>
          {head.map((c) => (
            <th key={c.text} scope="col" className={`${TH} ${c.className ?? ""}`}>
              {c.hidden ? <span className="sr-only">{c.text}</span> : c.text}
            </th>
          ))}
        </tr>
      </thead>
      <tbody>
        {rows.map((row, n) => {
          const on = open === null ? first && n === 0 : open === row.key;
          return (
            <Fragment key={row.key}>
              <tr className={`relative hover:bg-ground/60 ${on ? "bg-ground/60" : ""}`}>
                {row.cells.map((cell, i) => (
                  <td key={head[i]?.text} className={`${TD} ${on ? "border-b-transparent" : ""} ${head[i]?.className ?? ""}`}>
                    {i > 0 ? (
                      cell
                    ) : (
                      <button
                        type="button"
                        aria-expanded={on}
                        onClick={() => setOpen(on ? "" : row.key)}
                        className="flex w-full items-center gap-2.5 text-left font-bold after:absolute after:inset-0"
                      >
                        <Icon name="right" className={`size-5 transition-transform ${on ? "rotate-90" : ""}`} />
                        <span className="min-w-0 wrap-anywhere">{cell}</span>
                      </button>
                    )}
                  </td>
                ))}
              </tr>
              {on && (
                <tr className="bg-ground/60">
                  <td colSpan={head.length} className="border-b border-line pt-1 pr-3 pb-4.5 pl-10.5 select-text">
                    {row.inside}
                  </td>
                </tr>
              )}
            </Fragment>
          );
        })}
      </tbody>
    </table>
  );
}

const whoText = (who: { student_id: string | null; name: string | null }) =>
  who.name ?? t(who.student_id === null ? "history.unsigned" : "history.gone");

const WHO = "grid grid-cols-[repeat(auto-fill,minmax(16.875rem,1fr))] gap-x-7 text-[0.96875rem]";
const WHO_ITEM = "flex min-h-10 min-w-0 items-center gap-2 border-b border-line text-left";

function People({ who, value, go }: { who: api.Who[]; value?: (n: number) => string; go: Go }) {
  return (
    <div className={WHO}>
      {who.map(({ student_id: id, name, ...w }) => (
        <button
          key={id ?? w.pcs.join()}
          type="button"
          disabled={id === null || name === null}
          onClick={() => id !== null && go.student(id)}
          className={`${WHO_ITEM} group`}
        >
          <span className="min-w-0 font-semibold wrap-anywhere group-enabled:group-hover:text-link group-enabled:group-hover:underline">
            {whoText({ student_id: id, name })}
          </span>
          <span className="text-sm text-muted">{w.pcs.join(", ")}</span>
          {value && <span className="ml-auto font-bold whitespace-nowrap">{value(w.value)}</span>}
        </button>
      ))}
    </div>
  );
}

const LOOKS: Record<string, IconName> = {
  page: "web",
  dns_ok: "web",
  app: "apps",
  dns_block: "ban",
  app_block: "ban",
};

export function eventText(kind: string): string {
  const key = `event.${kind}` as TextKey;
  const text = t(key);
  return text === key ? kind : text;
}

/** What was done during one sitting, one under the other. */
function Acts({ of }: { of: api.Sitting }) {
  return (
    <>
      <ol>
        {of.acts.map((act, i) => {
          const bad = act.kind.endsWith("_block");
          return (
            <li
              key={i}
              className="relative grid min-h-9.5 grid-cols-[3.25rem_2rem_fit-content(70%)_1fr] items-center gap-2.5 text-[0.96875rem] before:absolute before:inset-y-0 before:left-19.25 before:w-0.5 before:bg-line first:before:top-1/2 last:before:bottom-1/2"
            >
              <time className="text-muted">{hourText(act.ts_ms)}</time>
              <span
                className={`relative flex size-7.5 items-center justify-center rounded-full border-[1.5px] ${bad ? "border-danger bg-danger text-white" : "border-line bg-white"}`}
              >
                <Icon name={LOOKS[act.kind] ?? "list"} className="size-4" />
              </span>
              <strong className={`font-semibold wrap-anywhere ${bad ? "text-danger" : ""}`}>
                {act.name}
                {act.count > 1 && ` × ${act.count}`}
              </strong>
              <span className="text-[0.90625rem] whitespace-nowrap text-muted">{eventText(act.kind)}</span>
            </li>
          );
        })}
      </ol>
      {of.more && <p className="mt-2 text-muted">{t("history.first_acts", { count: of.acts.length })}</p>}
    </>
  );
}

const bad = (count: number) => (count > 0 ? "font-bold text-danger" : "text-muted");

/** Who sat at a computer, or at which computers a student sat. `goesOn`: they are there now. */
export function Sittings({ rows, by, goesOn, go }: {
  rows: api.Sitting[];
  by: "pc" | "student";
  goesOn: (sitting: api.Sitting) => boolean;
  go: Go;
}) {
  return (
    <OpenTable
      first
      head={[
        { text: t("journal.time") },
        { text: t(by === "pc" ? "history.who_sat" : "history.pc") },
        { text: t("history.duration"), className: `${WIDE} whitespace-nowrap` },
        { text: t("history.sites") },
        { text: t("history.apps") },
        { text: t("history.blocked") },
      ]}
      rows={rows.map((s) => {
        const now = goesOn(s);
        return {
          key: `${s.agent_pk} ${s.start_ms}`,
          cells: [
            <>
              <span className="whitespace-nowrap">{dayText(s.start_ms)}</span>{" "}
              <span className="font-normal whitespace-nowrap text-muted">
                {hourText(s.start_ms)} – {now ? t("history.now") : hourText(s.end_ms)}
              </span>
            </>,
            by === "pc" ? (
              <>
                <button
                  type="button"
                  className={LINK}
                  disabled={s.student_id === null || s.name === null}
                  onClick={() => s.student_id !== null && go.student(s.student_id)}
                >
                  {whoText(s)}
                </button>
                <span className="ml-2 text-sm text-muted">{s.class}</span>
              </>
            ) : (
              <button type="button" className={LINK} onClick={() => go.pc(s.agent_pk)}>
                {s.pc_name}
              </button>
            ),
            durationText((now ? Date.now() : s.end_ms) - s.start_ms),
            <b>{s.sites}</b>,
            <b>{s.apps}</b>,
            <span className={bad(s.blocked)}>{s.blocked}</span>,
          ],
          inside: <Acts of={s} />,
        };
      })}
    />
  );
}

/** Sites, programs or forbidden attempts with their bars. `all`: of every student. */
export function Tops({ rows, name, all, go }: {
  rows: api.Top[];
  name: "sites" | "apps" | "blocked";
  all: boolean;
  go: Go;
}) {
  const value = name === "apps" ? durationText : String;
  const max = Math.max(1, ...rows.map((r) => r.value));
  const [what, count] = ({
    sites: ["history.site", "history.opened"],
    apps: ["history.program", "journal.time"],
    blocked: ["history.item", "history.attempts"],
  } as const)[name];
  const why = (r: api.Top) =>
    r.app ? [t("history.forbidden_app"), r.note].filter(Boolean).join(", ") : r.note && reasonText(r.note);
  return (
    <OpenTable
      head={[
        { text: t(what), className: "w-[34%]" },
        { text: t("history.share"), className: `${WIDE} w-[38%]`, hidden: true },
        { text: t(count), className: NUM },
        ...(all ? [{ text: t("history.students"), className: NUM }] : []),
      ]}
      rows={rows.map((r) => ({
        key: `${r.app} ${r.name}`,
        cells: [
          <>
            {r.name}
            {name === "blocked" && <span className="block text-sm leading-tight font-normal text-muted">{why(r)}</span>}
          </>,
          <div
            className={`h-4.5 origin-left animate-[grow_0.5s_cubic-bezier(0.16,1,0.3,1)] motion-reduce:animate-none ${name === "blocked" ? "bg-danger" : "bg-link"}`}
            style={{ width: `${Math.max(1, (r.value / max) * 100)}%` }}
          />,
          <b>{value(r.value)}</b>,
          ...(all ? [r.students] : []),
        ],
        inside: all ? (
          <People who={r.who} value={value} go={go} />
        ) : (
          <div className={WHO}>
            {r.days.map((d) => (
              <div key={d.day_ms} className={WHO_ITEM}>
                <span className="font-semibold">{dayText(d.day_ms)}</span>
                <span className="ml-auto font-bold">{value(d.value)}</span>
              </div>
            ))}
          </div>
        ),
      }))}
    />
  );
}

export function Lessons({ rows, go }: { rows: api.LessonRow[]; go: Go }) {
  return (
    <OpenTable
      head={[
        { text: t("history.began") },
        { text: t("history.class") },
        { text: t("history.duration") },
        { text: t("history.students"), className: NUM },
        { text: t("history.top_sites"), className: WIDE },
        { text: t("history.blocked"), className: NUM },
      ]}
      rows={rows.map((r) => ({
        key: r.lesson_id,
        cells: [
          `${dayText(r.started_ms)}, ${hourText(r.started_ms)}`,
          r.class,
          r.running
            ? t("history.goes_on")
            : r.ended_ms === null
              ? t("history.no_end")
              : durationText(r.ended_ms - r.started_ms),
          r.who.filter((w) => w.student_id !== null).length,
          r.sites
            .slice(0, 3)
            .map((s) => s.site)
            .join(", "),
          <span className={bad(r.blocked)}>{r.blocked}</span>,
        ],
        inside: <People who={r.who} go={go} />,
      }))}
    />
  );
}

/** What was opened or refused, in one line, and why. */
export function itemOf(row: api.JournalRow): { name: string; note?: string } {
  let detail: Record<string, unknown> = {};
  try {
    // It comes from the computer of a student: `null` and numbers are JSON too.
    const parsed: unknown = JSON.parse(row.detail ?? "{}");
    if (typeof parsed !== "object" || parsed === null) return { name: row.detail ?? "" };
    detail = parsed as Record<string, unknown>;
  } catch {
    return { name: row.host ?? row.detail ?? "" };
  }
  const text = (field: string) => {
    const value = detail[field];
    return typeof value === "string" || typeof value === "number" ? String(value) : "";
  };
  if (row.host) return { name: row.host + text("path").replace(/\/+$/, ""), note: text("rule") && reasonText(text("rule")) };
  if (row.kind === "app_block") {
    const at = text("exe").lastIndexOf("\\");
    return { name: text("exe").slice(at + 1), note: text("exe").slice(0, Math.max(0, at)) };
  }
  if (row.kind === "power") return { name: t(`power.do_${text("action")}` as TextKey) };
  const fields = ["owner_name", "name", "exe", "title", "path", "serial", "from", "to", "mode", "by"];
  return { name: fields.map(text).filter(Boolean).join(", ") };
}

export function Log({ rows, go }: { rows: api.JournalRow[]; go: Go }) {
  return (
    <table className="w-full tabular-nums">
      <thead>
        <tr>
          <th scope="col" className={TH}>{t("journal.time")}</th>
          <th scope="col" className={TH}>{t("history.student")}</th>
          <th scope="col" className={TH}>{t("history.pc")}</th>
          <th scope="col" className={`${TH} ${WIDE}`}>{t("history.what")}</th>
          <th scope="col" className={TH}>{t("history.item")}</th>
        </tr>
      </thead>
      <tbody>
        {rows.map((row) => {
          const item = itemOf(row);
          const red = row.kind.endsWith("_block") ? "text-danger" : "";
          return (
            <tr key={row.id} className="select-text hover:bg-ground/60">
              <td className={`${TD} whitespace-nowrap text-muted`}>{`${dayText(row.ts_ms)}, ${hourText(row.ts_ms)}`}</td>
              <td className={TD}>
                {/* What the computer does by itself belongs to nobody. */}
                {(row.student_id !== null || row.kind in LOOKS) && (
                  <button
                    type="button"
                    className={LINK}
                    disabled={row.student_id === null || row.student === null}
                    onClick={() => row.student_id !== null && go.student(row.student_id)}
                  >
                    {whoText({ student_id: row.student_id, name: row.student })}
                  </button>
                )}
              </td>
              <td className={TD}>
                <button type="button" className={`${LINK} font-normal`} onClick={() => go.pc(row.agent_pk)}>
                  {row.pc_name}
                </button>
              </td>
              <td className={`${TD} ${WIDE} ${red && `${red} font-bold`}`}>{eventText(row.kind)}</td>
              <td className={`${TD} wrap-anywhere ${red}`}>
                {item.name}
                {item.note && <span className="block text-sm leading-tight text-muted">{item.note}</span>}
              </td>
            </tr>
          );
        })}
      </tbody>
    </table>
  );
}
