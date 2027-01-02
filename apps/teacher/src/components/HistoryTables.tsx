import { Icon, t, type TextKey } from "@linor/ui-kit";
import type { ReactNode } from "react";
import type * as api from "../api";
import { dayText, durationText, hourText, reasonText, weekday } from "../text";
import { spanText } from "./DayLine";
import type { Line } from "../timeline";

const TH =
  "sticky top-0 z-2 border-b-2 border-ink bg-white px-3 pt-1.5 pb-2 text-left text-xs font-semibold whitespace-nowrap text-muted max-[1100px]:px-2";
const TD = "h-12 border-b border-sunk px-3 py-1.5 max-[1100px]:px-2";
const NUM = "text-right whitespace-nowrap";
/** Not in a narrow window. */
const WIDE = "max-xl:hidden";
const LINK =
  "min-h-9 text-left font-bold underline-offset-3 hover:underline disabled:font-medium disabled:text-muted disabled:no-underline";

/** Whom a name or a computer opens. `at`: a moment that has to be in the period. */
export interface Go {
  student: (id: string, at?: number) => void;
  pc: (pk: string) => void;
}

export const whoText = (who: { student_id: string | null; name: string | null }) =>
  who.name ?? t(who.student_id === null ? "history.unsigned" : "history.gone");

export function Attempts({ count }: { count: number }) {
  if (count === 0) return null;
  return (
    <span
      title={t("history.blocked_all")}
      className="inline-flex shrink-0 items-center gap-0.75 text-xs font-bold text-danger group-aria-pressed:text-[#ffb3a1]"
    >
      <Icon name="ban" className="size-3.5" />
      <span className="sr-only">{t("history.blocked_all")}: </span>
      {count}
    </span>
  );
}

interface Column {
  text: string;
  className?: string;
  /** Only for those who do not see the bars. */
  hidden?: boolean;
}

/** A table whose rows are chosen; what is in the row stands at the right of the page. */
function PickTable({ head, rows, picked, onPick }: {
  head: Column[];
  rows: { key: string; name: string; under?: string; cells: ReactNode[] }[];
  picked: string | undefined;
  onPick: (key: string) => void;
}) {
  return (
    <table className="w-full border-separate border-spacing-0 tabular-nums">
      <thead>
        <tr>
          {head.map((c) => (
            <th key={c.text} scope="col" className={`${TH} ${c.className ?? ""}`}>
              {c.hidden ? <span className="sr-only">{c.text}</span> : c.text}
            </th>
          ))}
          <td className={`${TH} w-8`} />
        </tr>
      </thead>
      <tbody>
        {rows.map((row) => {
          const on = row.key === picked;
          return (
            <tr key={row.key} className={`relative ${on ? "*:bg-sunk" : "hover:*:bg-ground"}`}>
              <td className={TD}>
                <button
                  type="button"
                  aria-pressed={on}
                  onClick={() => onPick(row.key)}
                  className="text-left font-bold wrap-anywhere after:absolute after:inset-0"
                >
                  {row.name}
                </button>
                {row.under !== undefined && <div className="text-xs leading-tight text-muted">{row.under}</div>}
              </td>
              {row.cells.map((cell, i) => (
                <td key={head[i + 1]?.text} className={`${TD} ${head[i + 1]?.className ?? ""}`}>
                  {cell}
                </td>
              ))}
              <td className={`${TD} pl-0`}>{on && <Icon name="right" />}</td>
            </tr>
          );
        })}
      </tbody>
    </table>
  );
}

const SHOWN = 4;

/** At which computers a student sat, and what was opened there. */
export function Sittings({ lines, picked, onPick }: {
  lines: Line[];
  picked: string | undefined;
  onPick: (key: string) => void;
}) {
  return (
    <PickTable
      head={[
        { text: t("history.day"), className: "w-[30%]" },
        { text: t("history.pc"), className: "w-[18%]" },
        { text: t("history.opened_what"), className: WIDE },
        { text: t("history.blocked"), className: `${NUM} xl:w-[12%]` },
      ]}
      picked={picked}
      onPick={onPick}
      rows={lines.map((line) => {
        const s = line.sitting;
        const names = [...new Set(line.runs.filter((run) => run.kind !== "bad").map((run) => run.name))];
        const more = names.length - SHOWN;
        return {
          key: sittingKey(s),
          name: `${dayText(s.start_ms)}, ${weekday(s.start_ms)}`,
          under: spanText(line, line.live ? line.to : null),
          cells: [
            <span className="wrap-anywhere">{s.pc_name}</span>,
            names.slice(0, SHOWN).join(", ") + (more > 0 ? ` +${more}` : ""),
            <Attempts count={s.blocked} />,
          ],
        };
      })}
    />
  );
}

export const sittingKey = (s: api.Sitting): string => `${s.agent_pk} ${s.start_ms}`;

export type Tops = "sites" | "apps" | "blocked_all";

export const TOPS = {
  sites: { what: "history.site", count: "history.opened", value: String },
  apps: { what: "history.program", count: "journal.time", value: durationText },
  blocked_all: { what: "history.item", count: "history.attempts", value: String },
} as const satisfies Record<Tops, { what: TextKey; count: TextKey; value: (n: number) => string }>;

export const topKey = (top: api.Top): string => `${top.app} ${top.name} ${top.note}`;

/** Why a site is closed, or where the forbidden program lies. */
export function whyText(top: api.Top, name: Tops): string {
  if (name !== "blocked_all") return "";
  return top.app ? [t("history.forbidden_app"), top.note].filter(Boolean).join(", ") : reasonText(top.note ?? "");
}

/** Sites, programs or forbidden attempts with their bars. `all`: of every student. */
export function TopTable({ rows, name, all, picked, onPick }: {
  rows: api.Top[];
  name: Tops;
  all: boolean;
  picked: string | undefined;
  onPick: (key: string) => void;
}) {
  const { what, count, value } = TOPS[name];
  const max = Math.max(1, ...rows.map((r) => r.value));
  return (
    <PickTable
      head={[
        { text: t(what), className: "w-[40%]" },
        { text: t("history.share"), className: WIDE, hidden: true },
        { text: t(count), className: `${NUM} xl:w-[17%]` },
        ...(all ? [{ text: t("history.students"), className: `${NUM} xl:w-[12%]` }] : []),
      ]}
      picked={picked}
      onPick={onPick}
      rows={rows.map((r) => ({
        key: topKey(r),
        name: r.name,
        ...(name === "blocked_all" && { under: whyText(r, name) }),
        cells: [
          <div
            className={`h-2.5 rounded-sm ${name === "blocked_all" ? "bg-danger" : "bg-field"}`}
            style={{ width: `${Math.max(1, (r.value / max) * 100)}%` }}
          />,
          <b>{value(r.value)}</b>,
          ...(all ? [r.students] : []),
        ],
      }))}
    />
  );
}

/** What the student did; the rest the computer does by itself. */
const DONE = ["page", "dns_ok", "app", "dns_block", "app_block"];

export function eventText(kind: string): string {
  const key = `event.${kind}` as TextKey;
  const text = t(key);
  return text === key ? kind : text;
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
    <table className="w-full border-separate border-spacing-0 tabular-nums">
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
            <tr key={row.id} className="select-text hover:bg-ground">
              <td className={`${TD} whitespace-nowrap text-muted`}>{`${dayText(row.ts_ms)}, ${hourText(row.ts_ms)}`}</td>
              <td className={TD}>
                {/* What the computer does by itself belongs to nobody. */}
                {(row.student_id !== null || DONE.includes(row.kind)) && (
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
                <button type="button" className={`${LINK} font-medium wrap-anywhere`} onClick={() => go.pc(row.agent_pk)}>
                  {row.pc_name}
                </button>
              </td>
              <td className={`${TD} ${WIDE} ${red}`}>{eventText(row.kind)}</td>
              <td className={`${TD} font-semibold wrap-anywhere ${red}`}>
                {item.name}
                {item.note && <span className="block text-xs leading-tight font-normal text-muted">{item.note}</span>}
              </td>
            </tr>
          );
        })}
      </tbody>
    </table>
  );
}
