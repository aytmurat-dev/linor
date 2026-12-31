import { Button, Icon, SelectField, t, TextField, type TextKey } from "@linor/ui-kit";
import { useEffect, useState, type SyntheticEvent } from "react";
import * as api from "../api";
import { Empty, PageHead } from "../components/PageHead";
import { TD, TH } from "../components/table";
import { useStore } from "../store";
import { dateInput, dateText, daysBack, dayStart, whenText } from "../text";

/** The program sends no more rows at once. */
const PAGE = 50;

/** The text of a key that comes from the database, or the value itself. */
function known(prefix: string, value: string): string {
  const key = `${prefix}.${value}` as TextKey;
  const text = t(key);
  return text === key ? value : text;
}

const COUNTS = ["students_pins", "students_import"];

export function auditDetail(detail: string | null, action = ""): string {
  if (detail !== null && action === "policy_publish") return t("audit.serial", { serial: detail });
  if (detail !== null && COUNTS.includes(action)) return t("students.count", { count: detail });
  let parsed: unknown;
  try {
    parsed = JSON.parse(detail ?? "null");
  } catch {
    return detail ?? "";
  }
  if (typeof parsed !== "object") return detail ?? "";
  const { report, group, host, from_ms, to_ms, mode, present, class: cls, serial } = (parsed ?? {}) as Record<string, unknown>;
  return [
    typeof report === "string" && report !== "all" && known("report", report),
    typeof group === "string" && known("journal", group),
    cls,
    host,
    typeof from_ms === "number" && dateText(from_ms),
    typeof to_ms === "number" && dateText(to_ms - 1),
    mode,
    typeof present === "boolean" && t(present ? "attendance.present" : "attendance.absent"),
    serial,
  ]
    .filter((v) => (typeof v === "string" && v !== "") || typeof v === "number")
    .join(", ");
}

/** The key of something that has no name here any more, or never had one. */
const isKey = (text: string) => /^[0-9a-f-]{32,}$/i.test(text);

/** Whom or what a row is about. */
export function auditTarget({ target, detail, action }: api.AuditRow): string {
  const name = target !== null && !isKey(target) ? target : "";
  return [name, auditDetail(detail, action)].filter(Boolean).join(", ");
}

const FILTER = (): Omit<api.AuditFilter, "before"> => ({
  who: null,
  action: null,
  from_ms: daysBack(7),
  to_ms: dayStart(dateInput(Date.now()), 1),
});

/** What people did in this application: who looked at the journal, published the rules and so on. */
export function AuditTab() {
  const run = useStore((s) => s.run);
  const [answer, setAnswer] = useState<Awaited<ReturnType<typeof api.auditList>>>();
  const [who, setWho] = useState("");
  const [action, setAction] = useState("");
  const [from, setFrom] = useState(() => dateInput(daysBack(7)));
  const [to, setTo] = useState(() => dateInput(Date.now()));
  /** What the table shows; `before`: the starts of this page and of the newer ones. */
  const [shown, setShown] = useState<{ filter: Omit<api.AuditFilter, "before">; before: (number | null)[] }>(() => ({
    filter: FILTER(),
    before: [null],
  }));
  useEffect(() => {
    let old = false;
    void run(async () => {
      const next = await api.auditList({ ...shown.filter, before: shown.before.at(-1) ?? null });
      if (!old) setAnswer(next);
    });
    return () => void (old = true);
  }, [run, shown]);
  if (!answer) return null;
  const { rows, people, actions } = answer;
  const show = (e: SyntheticEvent) => {
    e.preventDefault();
    setShown({
      filter: { who: who || null, action: action || null, from_ms: dayStart(from), to_ms: dayStart(to, 1) },
      before: [null],
    });
  };
  const names = actions
    .map((value) => ({ value, text: known("audit", value) }))
    .sort((a, b) => a.text.localeCompare(b.text));
  return (
    <>
      <PageHead title={t("admin.tab_audit")} help={t("audit.help")} />
      <form onSubmit={show} className="mb-5 flex flex-wrap items-end gap-2.5">
        <SelectField
          className="w-50"
          label={t("audit.who")}
          value={who}
          onChange={setWho}
          options={[{ value: "", text: t("audit.everybody") }, ...people.map((name) => ({ value: name, text: name }))]}
        />
        <SelectField
          className="w-66"
          label={t("audit.action")}
          value={action}
          onChange={setAction}
          options={[{ value: "", text: t("audit.all_actions") }, ...names]}
        />
        <TextField label={t("journal.from")} type="date" value={from} onChange={setFrom} />
        <TextField label={t("journal.to")} type="date" value={to} onChange={setTo} />
        <Button type="submit" icon="search">
          {t("journal.show")}
        </Button>
      </form>
      {rows.length === 0 ? (
        <Empty icon="log" title={t("audit.empty_title")} text={t("audit.empty_text")} />
      ) : (
        <table className="w-full table-fixed tabular-nums">
          <thead>
            <tr>
              <th className={`${TH} w-36 pl-2`}>{t("journal.time")}</th>
              <th className={TH}>{t("audit.who")}</th>
              <th className={`${TH} w-[34%]`}>{t("audit.action")}</th>
              <th className={TH}>{t("audit.target")}</th>
            </tr>
          </thead>
          <tbody>
            {rows.map((row) => (
              <tr key={row.id} className="select-text">
                <td className={`${TD} pl-2 text-muted`}>{whenText(row.ts_ms)}</td>
                <td className={`${TD} font-semibold break-words`}>{row.who ?? "–"}</td>
                <td className={`${TD} break-words`}>{known("audit", row.action)}</td>
                <td className={`${TD} break-words`}>{auditTarget(row)}</td>
              </tr>
            ))}
          </tbody>
        </table>
      )}
      {(rows.length === PAGE || shown.before.length > 1) && (
        <div className="mt-5 flex justify-end gap-2">
          <Button
            kind="secondary"
            icon="left"
            disabled={shown.before.length === 1}
            onClick={() => setShown({ ...shown, before: shown.before.slice(0, -1) })}
          >
            {t("journal.newer")}
          </Button>
          <Button
            kind="secondary"
            disabled={rows.length < PAGE}
            onClick={() => setShown({ ...shown, before: [...shown.before, rows.at(-1)?.id ?? null] })}
          >
            {t("journal.older")} <Icon name="right" />
          </Button>
        </div>
      )}
    </>
  );
}
