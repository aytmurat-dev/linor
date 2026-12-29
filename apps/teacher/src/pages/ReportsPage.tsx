import { Button, Note, Segments, SelectField, t, TextField } from "@linor/ui-kit";
import { useEffect, useRef, useState, type ReactNode, type SyntheticEvent } from "react";
import * as api from "../api";
import { BarList } from "../components/BarList";
import { HistoryHead } from "../components/HistoryHead";
import { PAGE } from "../components/PageHead";
import { TD, TH } from "../components/table";
import { useStore } from "../store";
import { dateTime } from "../text";
import { dayStart } from "./JournalPage";

type Name = keyof api.Reports;
type Shown = { [K in Name]: { name: K; data: api.Reports[K] } }[Name];

const NAMES: Name[] = ["top_sites", "blocked", "apps", "lessons", "applocker"];
/** The program sends no more rows to the page. */
const MAX_ROWS = 200;
const PERIODS = { today: 1, week: 7, month: 30 } as const;
type Period = keyof typeof PERIODS | "own_period";

const minutes = (ms: number) => Math.round(ms / 6000) / 10;

/** Local midnight `days` - 1 days ago: the period of `days` days ends today. */
function daysBack(days: number): number {
  const now = new Date();
  return new Date(now.getFullYear(), now.getMonth(), now.getDate() - days + 1).getTime();
}

async function fetchReport(name: Name, filter: api.ReportFilter): Promise<Shown> {
  // Every name comes with its own rows.
  return { name, data: await api.report(name, filter) } as Shown;
}

function Table({ head, rows }: { head: string[]; rows: { key: string; cells: ReactNode[] }[] }) {
  return (
    <table className="w-full">
      <thead>
        <tr>
          {head.map((text) => (
            <th key={text} className={TH}>
              {text}
            </th>
          ))}
        </tr>
      </thead>
      <tbody>
        {rows.map((row) => (
          <tr key={row.key} className="select-text">
            {row.cells.map((cell, i) => (
              <td key={head[i]} className={`${TD} break-all first:font-bold`}>
                {cell}
              </td>
            ))}
          </tr>
        ))}
      </tbody>
    </table>
  );
}

function sitesText(rows: api.SiteRow[]): string {
  return rows.map((r) => `${r.site} (${r.count})`).join(", ");
}

/** Bars and table of one report. */
function parts(shown: Shown) {
  const site = t("report.site");
  const count = t("report.attempts");
  switch (shown.name) {
    case "top_sites": {
      const visits = t("report.visits");
      const { rows } = shown.data;
      return {
        unit: visits,
        bars: rows.map((r) => ({ name: r.site, value: r.count })),
        head: [site, visits],
        rows: rows.map((r) => ({ key: r.site, cells: [r.site, r.count] })),
      };
    }
    case "blocked":
      return {
        unit: count,
        bars: shown.data.map((r) => ({ name: `${r.host}, ${r.pc_name}`, value: r.count })),
        head: [site, t("report.pc"), count],
        rows: shown.data.map((r, i) => ({ key: String(i), cells: [r.host, r.pc_name, r.count] })),
      };
    case "apps": {
      const unit = t("report.minutes");
      return {
        unit,
        bars: shown.data.map((r) => ({ name: r.exe, value: minutes(r.ms) })),
        head: [t("report.program"), unit],
        rows: shown.data.map((r) => ({ key: r.exe, cells: [r.exe, minutes(r.ms)] })),
      };
    }
    case "lessons":
      return {
        unit: "",
        bars: [],
        head: ["began", "minutes", "pcs", "top_sites", "blocks"].map((k) =>
          t(`report.${k}` as "report.began"),
        ),
        rows: shown.data.map((r) => ({
          key: r.lesson_id,
          cells: [
            dateTime(r.started_ms),
            r.ended_ms === null ? t("report.no_end") : minutes(r.ended_ms - r.started_ms),
            r.pcs,
            sitesText(r.sites),
            r.blocked,
          ],
        })),
      };
    case "applocker":
      return {
        unit: count,
        bars: shown.data.map((r) => ({ name: r.exe.split("\\").pop() ?? r.exe, value: r.count })),
        head: [t("report.program"), t("report.pcs"), count, t("report.last")],
        rows: shown.data.map((r) => ({
          key: r.exe,
          cells: [r.exe, r.pcs, r.count, dateTime(r.last_ms)],
        })),
      };
  }
}

export function ReportsPage() {
  const { rooms, selectedRoom, run, notify } = useStore();
  const [form, setForm] = useState({
    room: selectedRoom ?? rooms[0]?.room_id ?? "",
    pc: "",
    period: "week" as Period,
    from: "",
    to: "",
  });
  const [name, setName] = useState<Name>("top_sites");
  const [pcs, setPcs] = useState<api.JournalPage["pcs"]>([]);
  const [shown, setShown] = useState<Shown>();
  const [working, setWorking] = useState(false);
  // An answer to an older question must not replace a newer one.
  const asked = useRef(0);

  const filterOf = (f: typeof form): api.ReportFilter => ({
    room_id: f.room,
    agent_pk: f.pc || null,
    from_ms: f.period === "own_period" ? dayStart(f.from) : daysBack(PERIODS[f.period]),
    to_ms: f.period === "own_period" ? dayStart(f.to, 1) : null,
  });
  const load = async (next: typeof form, report: Name) => {
    const mine = ++asked.current;
    setWorking(true);
    await run(async () => {
      const answer = await fetchReport(report, filterOf(next));
      if (mine === asked.current) setShown(answer);
    });
    if (mine === asked.current) setWorking(false);
  };
  const change = (part: Partial<typeof form>) => {
    const next = { ...form, ...part };
    setForm(next);
    // The table and the file of the export have the same filter.
    setShown(undefined);
    // Own dates are asked with the button: every question is audited.
    if (next.period !== "own_period") void load(next, name);
  };
  const open = (report: Name) => {
    setName(report);
    setShown(undefined);
    void load(form, report);
  };
  const submit = (e: SyntheticEvent) => {
    e.preventDefault();
    void load(form, name);
  };
  const exportFile = () =>
    run(async () => {
      const path = await api.chooseReportTarget(t("report.file_name"));
      if (path === null) return;
      await api.reportExport(filterOf(form), path);
      notify(t("report.exported"));
    });

  const first = useRef(() => {
    if (form.room !== "") void load(form, name);
  });
  useEffect(() => first.current(), []);
  const room = form.room;
  useEffect(() => {
    if (room === "") return;
    let current = true;
    void run(async () => {
      const list = await api.reportPcs(room);
      if (current) setPcs(list);
    });
    return () => {
      current = false;
      setPcs([]);
    };
  }, [room, run]);

  const view = shown && parts(shown);
  return (
    <main className={PAGE}>
      <HistoryHead>
        <Button icon="collect" disabled={form.room === ""} onClick={() => void exportFile()}>
          {t("report.export")}
        </Button>
      </HistoryHead>
      <div className="flex items-start gap-8 max-lg:gap-5">
        <div className="w-52 shrink-0 max-lg:w-40">
          <div role="tablist" aria-label={t("report.title")} aria-orientation="vertical">
            {NAMES.map((n) => (
              <button
                key={n}
                type="button"
                role="tab"
                aria-selected={n === name}
                onClick={() => open(n)}
                className="flex min-h-11 w-full items-center border-b border-line px-3 py-2 text-left leading-tight font-bold hover:bg-ground aria-selected:bg-accent aria-selected:text-white"
              >
                {t(`report.${n}`)}
              </button>
            ))}
          </div>
          <p className="mt-3 text-xs text-muted">{t("report.note")}</p>
        </div>
        <div className="min-w-0 flex-1">
          <form onSubmit={submit} className="mb-7 flex flex-wrap items-end gap-3">
            <SelectField
              className="w-44"
              label={t("policy.room")}
              value={form.room}
              options={rooms.map((r) => ({ value: r.room_id, text: r.name }))}
              onChange={(r) => change({ room: r, pc: "" })}
            />
            <SelectField
              className="w-52"
              label={t("report.pc")}
              value={form.pc}
              options={[
                { value: "", text: t("journal.all_pcs") },
                ...pcs.map((p) => ({ value: p.agent_pk, text: p.pc_name })),
              ]}
              onChange={(pc) => change({ pc })}
            />
            <Segments
              label={t("report.period")}
              value={form.period}
              options={(["today", "week", "month", "own_period"] as const).map((p) => ({
                value: p,
                text: t(`report.${p}`),
              }))}
              onChange={(period) => change({ period })}
            />
            {form.period === "own_period" && (
              <>
                <TextField
                  type="date"
                  label={t("journal.from")}
                  value={form.from}
                  onChange={(from) => change({ from })}
                />
                <TextField type="date" label={t("journal.to")} value={form.to} onChange={(to) => change({ to })} />
                <Button type="submit" disabled={working || form.room === ""}>
                  {t("journal.show")}
                </Button>
              </>
            )}
          </form>
          <div role="tabpanel" aria-busy={working}>
            {shown?.name === "top_sites" && !shown.data.pages && shown.data.rows.length > 0 && (
              <Note role="note" className="mb-5">
                {t("report.from_dns")}
              </Note>
            )}
            {view?.rows.length === 0 && <p className="text-muted">{t("journal.empty")}</p>}
            {view && view.bars.length > 1 && (
              <BarList title={t(`report.${name}`)} unit={view.unit} rows={view.bars} />
            )}
            {view && view.rows.length > 0 && <Table head={view.head} rows={view.rows} />}
            {view?.rows.length === MAX_ROWS && (
              <p className="mt-3 text-muted">{t("report.first_rows", { count: MAX_ROWS })}</p>
            )}
          </div>
        </div>
      </div>
    </main>
  );
}
