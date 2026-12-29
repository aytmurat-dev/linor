import { Button, Icon, Segments, SelectField, t, TextField, type TextKey } from "@linor/ui-kit";
import { useCallback, useEffect, useRef, useState, type SyntheticEvent } from "react";
import * as api from "../api";
import { HistoryHead } from "../components/HistoryHead";
import { PAGE } from "../components/PageHead";
import { TD, TH } from "../components/table";
import { useStore } from "../store";
import { dateTime, reasonText } from "../text";

const PAGE_ROWS = 200;
const GROUPS: api.EventGroup[] = ["sites", "blocks", "apps", "system"];

/** Local midnight of a `YYYY-MM-DD` date, `plus` days later. */
export function dayStart(date: string, plus = 0): number | null {
  const [y, m, d] = date.split("-").map(Number);
  if (!y || !m || !d) return null;
  return new Date(y, m - 1, d + plus).getTime();
}

function eventText(kind: string): string {
  const key = `event.${kind}` as TextKey;
  const text = t(key);
  return text === key ? kind : text;
}

export function detailText(row: api.JournalRow): string {
  let detail: Record<string, unknown>;
  try {
    // It comes from the computer of a student: `null` and numbers are JSON too.
    const parsed: unknown = JSON.parse(row.detail ?? "{}");
    if (typeof parsed !== "object" || parsed === null) return row.detail ?? "";
    detail = parsed as Record<string, unknown>;
  } catch {
    return row.detail ?? "";
  }
  if (typeof detail.rule === "string") return reasonText(detail.rule);
  if (row.kind === "power") {
    const key = `power.do_${String(detail.action)}` as TextKey;
    return t(key);
  }
  return ["owner_name", "name", "exe", "path", "title", "serial", "from", "to", "mode", "by"]
    .map((field) => detail[field])
    .filter((v) => (typeof v === "string" && v !== "") || typeof v === "number")
    .join(" - ");
}

export function JournalPage() {
  const { rooms, selectedRoom, run } = useStore();
  const [form, setForm] = useState({
    room: selectedRoom ?? rooms[0]?.room_id ?? "",
    pc: "",
    from: "",
    to: "",
    group: "",
    host: "",
  });
  const [shown, setShown] = useState<{ filter: api.LogFilter; page: api.JournalPage }>();
  const [working, setWorking] = useState(false);
  // An answer to an older question must not replace a newer one: it may be another room.
  const asked = useRef(0);
  const set = (change: Partial<typeof form>) => setForm({ ...form, ...change });

  const load = useCallback(
    async (filter: api.LogFilter) => {
      const mine = ++asked.current;
      setWorking(true);
      await run(async () => {
        const page = await api.logsQuery(filter);
        if (mine === asked.current) setShown({ filter, page });
      });
      if (mine === asked.current) setWorking(false);
    },
    [run],
  );
  const query = (next: typeof form) =>
    load({
      room_id: next.room,
      agent_pk: next.pc || null,
      from_ms: dayStart(next.from),
      to_ms: dayStart(next.to, 1),
      group: GROUPS.find((g) => g === next.group) ?? null,
      host: next.host.trim(),
      offset: 0,
      max_id: null,
    });
  const submit = (e: SyntheticEvent) => {
    e.preventDefault();
    void query(form);
  };
  const [first] = useState(form.room);
  useEffect(() => {
    if (first === "") return;
    void load({
      room_id: first,
      agent_pk: null,
      from_ms: null,
      to_ms: null,
      group: null,
      host: "",
      offset: 0,
      max_id: null,
    });
  }, [first, load]);

  const page = shown?.page;
  const offset = shown?.filter.offset ?? 0;
  const pcs = shown?.filter.room_id === form.room ? shown.page.pcs : [];
  const turn = (to: number) => shown && void load({ ...shown.filter, offset: to, max_id: shown.page.max_id });
  return (
    <main className={PAGE}>
      <HistoryHead>
        <span className="text-sm text-muted">{t("journal.note")}</span>
      </HistoryHead>
      <form onSubmit={submit} className="grid grid-cols-3 items-end gap-3 xl:grid-cols-6">
        <SelectField
          label={t("policy.room")}
          value={form.room}
          options={rooms.map((r) => ({ value: r.room_id, text: r.name }))}
          onChange={(room) => {
            // The computers of the other room come with its first page.
            const next = { ...form, room, pc: "" };
            setForm(next);
            setShown(undefined);
            void query(next);
          }}
        />
        <SelectField
          label={t("journal.pc")}
          value={form.pc}
          options={[
            { value: "", text: t("journal.all_pcs") },
            ...pcs.map((p) => ({ value: p.agent_pk, text: p.pc_name })),
          ]}
          onChange={(pc) => set({ pc })}
        />
        <TextField
          type="date"
          label={t("journal.from")}
          value={form.from}
          onChange={(from) => set({ from })}
        />
        <TextField
          type="date"
          label={t("journal.to")}
          value={form.to}
          onChange={(to) => set({ to })}
        />
        <TextField
          label={t("journal.host")}
          value={form.host}
          placeholder="example.com"
          onChange={(host) => set({ host })}
        />
        <Button type="submit" disabled={working || form.room === ""}>
          {t("journal.show")}
        </Button>
      </form>
      <div className="mt-4 mb-5">
        <Segments
          label={t("journal.kind")}
          value={form.group}
          options={[
            { value: "", text: t("journal.all_kinds") },
            ...GROUPS.map((g) => ({ value: g, text: t(`journal.${g}`) })),
          ]}
          onChange={(group) => {
            const next = { ...form, group };
            setForm(next);
            void query(next);
          }}
        />
      </div>
      {page?.rows.length === 0 && <p className="text-muted">{t("journal.empty")}</p>}
      {page !== undefined && page.rows.length > 0 && (
        <table className="w-full table-fixed">
          <thead>
            <tr>
              <th className={`${TH} w-44 max-lg:w-28`}>{t("journal.time")}</th>
              <th className={`${TH} w-24 max-lg:w-20`}>{t("journal.pc")}</th>
              <th className={`${TH} w-44 max-lg:w-32`}>{t("journal.student")}</th>
              <th className={`${TH} w-44 max-lg:w-32`}>{t("journal.event")}</th>
              <th className={TH}>{t("policy.rule")}</th>
              <th className={TH}>{t("journal.detail")}</th>
            </tr>
          </thead>
          <tbody>
            {page.rows.map((row) => (
              <tr key={row.id} className="select-text">
                <td className={`${TD} text-muted`}>{dateTime(row.ts_ms)}</td>
                <td className={`${TD} truncate`}>{row.pc_name}</td>
                <td className={`${TD} truncate font-bold`}>{row.student}</td>
                <td className={`${TD} ${row.kind.includes("block") ? "font-semibold text-danger" : ""}`}>{eventText(row.kind)}</td>
                <td className={`${TD} break-all`}>{row.host}</td>
                <td className={`${TD} break-words`}>{detailText(row)}</td>
              </tr>
            ))}
          </tbody>
        </table>
      )}
      {page !== undefined && (offset > 0 || page.more) && (
        <footer className="mt-4 flex items-center gap-2">
          <span className="mr-auto text-muted">
            {t("journal.range", { from: offset + 1, to: offset + page.rows.length })}
          </span>
          <Button
            kind="secondary"
            icon="left"
            disabled={working || offset === 0}
            onClick={() => turn(Math.max(0, offset - PAGE_ROWS))}
          >
            {t("journal.newer")}
          </Button>
          <Button kind="secondary" disabled={working || !page.more} onClick={() => turn(offset + PAGE_ROWS)}>
            {t("journal.older")}
            <Icon name="right" />
          </Button>
        </footer>
      )}
    </main>
  );
}
