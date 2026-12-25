import { Button, Card, t, type TextKey } from "@linor/ui-kit";
import { useCallback, useEffect, useState } from "react";
import * as api from "../api";
import { useStore } from "../store";
import { dateText, dateTime } from "../text";

const PAGE = 200;

/** The text of a key that comes from the database, or the value itself. */
function known(prefix: string, value: string): string {
  const key = `${prefix}.${value}` as TextKey;
  const text = t(key);
  return text === key ? value : text;
}

export function auditDetail(detail: string | null): string {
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

/** What people did in this application: who looked at the journal, changed the attendance and so on. */
export function AuditTab() {
  const run = useStore((s) => s.run);
  const [rows, setRows] = useState<api.AuditRow[]>();
  const [more, setMore] = useState(false);
  const load = useCallback(
    (before: number | null) =>
      run(async () => {
        const next = await api.auditList(before);
        setRows((old) => (before === null ? next : [...(old ?? []), ...next]));
        setMore(next.length === PAGE);
      }),
    [run],
  );
  useEffect(() => void load(null), [load]);
  if (!rows) return null;
  return (
    <Card>
      <p className="mb-3 text-muted">{t("audit.help")}</p>
      {rows.length === 0 ? (
        <p className="text-muted">{t("journal.empty")}</p>
      ) : (
        <table className="w-full table-fixed text-left">
          <thead className="text-xs text-muted">
            <tr>
              <th className="w-40 py-1 pr-3 font-normal">{t("journal.time")}</th>
              <th className="w-72 py-1 pr-3 font-normal">{t("journal.event")}</th>
              <th className="py-1 pr-3 font-normal">{t("audit.target")}</th>
              <th className="py-1 font-normal">{t("journal.detail")}</th>
            </tr>
          </thead>
          <tbody>
            {rows.map((row) => (
              <tr key={row.id} className="border-t border-line align-top select-text">
                <td className="py-1.5 pr-3 tabular-nums">{dateTime(row.ts_ms)}</td>
                <td className="py-1.5 pr-3">{known("audit", row.action)}</td>
                <td className="py-1.5 pr-3 break-words">{row.target}</td>
                <td className="py-1.5 break-words">{auditDetail(row.detail)}</td>
              </tr>
            ))}
          </tbody>
        </table>
      )}
      {more && (
        <Button kind="secondary" className="mt-3" onClick={() => void load(rows.at(-1)?.id ?? null)}>
          {t("journal.older")}
        </Button>
      )}
    </Card>
  );
}
