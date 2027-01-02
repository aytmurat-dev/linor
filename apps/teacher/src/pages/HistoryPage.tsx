import { Button, Icon, Note, Segments, t } from "@linor/ui-kit";
import { useEffect, useMemo, useState, type ReactNode, type SyntheticEvent } from "react";
import * as api from "../api";
import { DayLine, type Picked, type Seat } from "../components/DayLine";
import { DayPane, PcPane, SittingPane, TopPane } from "../components/HistoryPanes";
import { Attempts, Log, sittingKey, Sittings, topKey, TopTable, type Go, type Tops } from "../components/HistoryTables";
import { BackArrow } from "../components/PageHead";
import { useStore } from "../store";
import { dateInput, dayStart, daysBack, daysText, dayText, weekday, weekdayShort } from "../text";
import { lineOf } from "../timeline";

const VIEWS = ["pcs", "students", "tops", "log"] as const;
type View = (typeof VIEWS)[number];
const TOP_VIEWS = ["sites", "apps", "blocked_all"] as const satisfies Tops[];

const PERIODS = { today: 1, week: 7, month: 30 } as const;
type Period = keyof typeof PERIODS | "own_period";
const GROUPS = ["sites", "apps", "blocks"] as const;

/** The program sends no more rows to the page. */
const MAX_ROWS = 200;
/** A nameless computer without anything new for so long is empty (`UNSIGNED_PAUSE_MS`). */
const EMPTY_MS = 30 * 60_000;
/** In the list of the students: those without a name. */
const NOBODY = "-";
const NAMES_SHOWN = 8;

const FIRST = { offset: 0, max_id: null };

const FIELD = "h-11 min-w-0 rounded-md border-[1.5px] border-field bg-white px-2.5 placeholder:text-muted";
const SCROLL = "min-h-0 flex-1 overflow-y-auto";
const BAR = "flex flex-wrap items-center gap-2 pt-1 pb-3.5";

/** The day that is `plus` days after the one of `ms`. */
const dayFrom = (ms: number, plus = 0) => dayStart(dateInput(ms), plus) ?? ms;

/** Every name comes with its own rows. */
async function fetchView(view: View, tops: Tops, filter: api.ReportFilter, log: Omit<api.LogFilter, keyof api.ReportFilter>) {
  switch (view) {
    case "pcs":
    case "students":
      return { view, rows: await api.reportSittings(filter) };
    case "log":
      return { view, ...(await api.logsQuery({ ...filter, ...log })) };
    case "tops":
      if (tops === "sites") return { view, tops, ...(await api.reportSites(filter)) };
      return { view, tops, no_pages: [], rows: await (tops === "apps" ? api.reportApps : api.reportBlocked)(filter) };
  }
}
type Ask = [...Parameters<typeof fetchView>, number];
interface Shown {
  key: string;
  ask: Ask;
  answer: Awaited<ReturnType<typeof fetchView>>;
  /** When it was asked. */
  at: number;
}

function Choice({ label, value, className, onChange, children }: {
  label: string;
  value: string;
  className: string;
  onChange: (value: string) => void;
  children: ReactNode;
}) {
  return (
    <select
      aria-label={label}
      value={value}
      onChange={(e) => onChange(e.target.value)}
      className={`${FIELD} font-semibold ${className}`}
    >
      {children}
    </select>
  );
}

/** Computers without the extension of the browser; an old room may have many of them. */
function pcList(names: string[]): string {
  const more = names.length - NAMES_SHOWN;
  return names.slice(0, NAMES_SHOWN).join(", ") + (more > 0 ? ` +${more}` : "");
}

/** Seven days with arrows by a week, and any other day. */
function DayStrip({ day, onDay }: { day: number; onDay: (day: number) => void }) {
  const today = daysBack(1);
  // The last day of the strip: it stays while one of the seven is chosen.
  const weeks = Math.floor(Math.round((today - day) / 86_400_000) / 7);
  const last = dayFrom(today, -7 * weeks);
  const arrow = (text: string, icon: "left" | "right", to: number, disabled = false) => (
    <Button kind="secondary" aria-label={text} title={text} disabled={disabled} className="w-11 px-0!" onClick={() => onDay(to)}>
      <Icon name={icon} />
    </Button>
  );
  return (
    <div className={`${BAR} max-[1100px]:gap-1`}>
      {arrow(t("history.week_before"), "left", dayFrom(last, -7))}
      {[6, 5, 4, 3, 2, 1, 0].map((back) => {
        const ms = dayFrom(last, -back);
        const name = `${dayText(ms)}, ${weekday(ms)}`;
        return (
          <button
            key={ms}
            type="button"
            aria-pressed={ms === day}
            aria-label={name}
            title={name}
            onClick={() => onDay(ms)}
            className="group flex h-11 items-center gap-1.75 rounded-md px-3 whitespace-nowrap hover:bg-ground aria-pressed:bg-ink aria-pressed:text-white max-[1100px]:gap-1.25 max-[1100px]:px-1.5"
          >
            <span className="text-muted group-aria-pressed:text-line">{weekdayShort(ms)}</span>
            <b>{ms === today ? t("history.today").toLowerCase() : new Date(ms).getDate()}</b>
          </button>
        );
      })}
      {arrow(t("history.week_after"), "right", dayFrom(last, 7), last === today)}
      <input
        type="date"
        aria-label={t("history.pick_day")}
        title={t("history.pick_day")}
        value={dateInput(day)}
        max={dateInput(today)}
        onChange={(e) => {
          const next = dayStart(e.target.value);
          if (next !== null && next <= today) onDay(next);
        }}
        className={`${FIELD} ml-auto w-38 font-semibold`}
      />
    </div>
  );
}

/** Who sat at the computers of a room and what they did there. */
export function HistoryPage() {
  const { rooms, selectedRoom, snapshot, run, notify } = useStore();
  const [room, setRoom] = useState(selectedRoom ?? rooms[0]?.room_id ?? "");
  const [view, setView] = useState<View>("pcs");
  const [tops, setTops] = useState<Tops>("sites");
  const [people, setPeople] = useState<api.People>();
  // The day of the computers, and what is chosen in it.
  const [day, setDay] = useState(() => daysBack(1));
  const [fresh, setFresh] = useState(0);
  const [picked, setPicked] = useState<Picked | null>(null);
  const [week, setWeek] = useState<{ pk: string; rows: api.Sitting[] }>();
  // What the other sections show; own dates come here with the button, because every look is
  // written down.
  const [period, setPeriod] = useState<Period>("week");
  const [span, setSpan] = useState<{ from_ms: number; to_ms: number | null }>({ from_ms: daysBack(7), to_ms: null });
  const [own, setOwn] = useState({ from: "", to: "" });
  const [student, setStudent] = useState("");
  const [cls, setCls] = useState("");
  const [name, setName] = useState("");
  /** The chosen row of a table. */
  const [row, setRow] = useState<string>();
  // Filters of the lists.
  const [list, setList] = useState({ pc: "", student: "", group: "", text: "" });
  const [typed, setTyped] = useState("");
  const [turn, setTurn] = useState<{ offset: number; max_id: number | null }>(FIRST);
  const [shown, setShown] = useState<Shown>();

  const { from_ms, to_ms } = span;
  useEffect(() => {
    if (room === "") return;
    let current = true;
    void run(async () => {
      const next = await api.reportPeople({ room_id: room, agent_pk: null, student: null, from_ms, to_ms });
      if (!current) return;
      setPeople(next);
      const one = next.students[0];
      setStudent((old) => (next.students.some((s) => s.student_id === old) ? old : (one?.student_id ?? "")));
      setCls((old) => (next.students.some((s) => s.class === old) ? old : (one?.class ?? "")));
    });
    return () => {
      current = false;
    };
  }, [room, from_ms, to_ms, run]);

  const lists = view === "tops" || view === "log";
  const filter: api.ReportFilter = {
    room_id: room,
    agent_pk: (lists && list.pc) || null,
    student: view === "students" ? student : lists && list.student !== "" ? list.student.replace(NOBODY, "") : null,
    ...(view === "pcs" ? { from_ms: day, to_ms: dayFrom(day, 1) } : span),
  };
  // Without a student there is nobody to ask about.
  const ready = room !== "" && people !== undefined && (view !== "students" || student !== "");
  const ask: Ask = [view, tops, filter, { host: list.text, group: GROUPS.find((g) => g === list.group) ?? null, ...turn }, fresh];
  // What does not belong to the section asks no new question.
  if (view !== "tops") ask[1] = "sites";
  if (view !== "log") ask[3] = { host: "", group: null, ...FIRST };
  const key = ready ? JSON.stringify(ask) : "";
  useEffect(() => {
    // One question for a word, not for a letter: each of them is written down.
    const timer = setTimeout(() => {
      setList((old) => (old.text === typed.trim() ? old : { ...old, text: typed.trim() }));
      setTurn(FIRST);
    }, 400);
    return () => clearTimeout(timer);
  }, [typed]);
  useEffect(() => {
    if (key === "") return;
    let current = true;
    void run(async () => {
      const asked = JSON.parse(key) as Ask;
      const at = Date.now();
      const answer = await fetchView(asked[0], asked[1], asked[2], asked[3]);
      if (current) setShown({ key, ask: asked, answer, at });
    });
    return () => {
      current = false;
    };
  }, [key, run]);

  const pickedPc = view === "pcs" && picked !== null && picked.start === undefined ? picked.pk : undefined;
  useEffect(() => {
    if (pickedPc === undefined) return;
    let current = true;
    void run(async () => {
      const asked = { room_id: room, agent_pk: pickedPc, student: null, from_ms: daysBack(7), to_ms: null };
      const rows = await api.reportSittings(asked);
      if (current) setWeek({ pk: pickedPc, rows });
    });
    return () => {
      current = false;
    };
  }, [pickedPc, room, run]);

  const choosePeriod = (next: Period) => {
    setPeriod(next);
    if (next === "own_period") return setOwn({ from: dateInput(from_ms), to: dateInput(to_ms === null ? Date.now() : to_ms - 1) });
    setSpan({ from_ms: daysBack(PERIODS[next]), to_ms: null });
    setTurn(FIRST);
  };
  const go: Go = {
    student: (id, at) => {
      setView("students");
      setStudent(id);
      setName("");
      setRow(undefined);
      setCls((old) => people?.students.find((s) => s.student_id === id)?.class ?? old);
      if (at !== undefined && (at < from_ms || at >= (to_ms ?? Infinity))) choosePeriod("month");
    },
    pc: (pk) => {
      setView("pcs");
      setPicked({ pk });
    },
  };
  const filterBy = (part: Partial<typeof list>) => {
    setList((old) => ({ ...old, ...part }));
    setTurn(FIRST);
  };
  const ownSpan = { from_ms: dayStart(own.from), to_ms: dayStart(own.to, 1) };
  const showOwn = (e: SyntheticEvent) => {
    e.preventDefault();
    if (ownSpan.from_ms === null || ownSpan.to_ms === null) return;
    setSpan({ from_ms: ownSpan.from_ms, to_ms: ownSpan.to_ms });
    setTurn(FIRST);
  };
  const exportFile = () =>
    run(async () => {
      const path = await api.chooseReportTarget(t("history.file_name"));
      if (path === null) return;
      await api.reportExport(filter, path);
      notify(t("history.exported"));
    });

  const answer = shown?.answer.view === view ? shown.answer : undefined;
  const sittings = answer?.view === "pcs" || answer?.view === "students" ? answer.rows : undefined;
  // Who is in the room changes every moment in the store; the line is drawn again only when the
  // people at the computers change.
  const here = JSON.stringify(
    snapshot?.room_id === room ? snapshot.pcs.filter((p) => p.online).map((p) => [p.agent_pk, p.student?.id ?? null]) : [],
  );
  const lines = useMemo(() => {
    if (!sittings || !shown) return [];
    const online = new Map(JSON.parse(here) as [string, string | null][]);
    const met = new Set<string>();
    return sittings.map((s) => {
      // Only the last sitting of a computer can go on: the rows come newest first.
      const last = !met.has(s.agent_pk);
      met.add(s.agent_pk);
      const goesOn =
        last && s.open && online.has(s.agent_pk) && online.get(s.agent_pk) === s.student_id &&
        (s.student_id !== null || shown.at - s.end_ms < EMPTY_MS);
      return lineOf(s, goesOn && s.start_ms >= daysBack(1) ? shown.at : null);
    });
  }, [sittings, shown, here]);
  const seats = useMemo<Seat[]>(
    () =>
      people?.pcs.map((pc) => ({
        pk: pc.agent_pk,
        name: pc.pc_name,
        lines: lines.filter((l) => l.sitting.agent_pk === pc.agent_pk),
      })) ?? [],
    [people, lines],
  );

  const classes = [...new Set(people?.students.map((s) => s.class))];
  const wanted = name.trim().toLowerCase();
  const students = people?.students.filter((s) => (wanted === "" ? s.class === cls : s.name.toLowerCase().includes(wanted)));
  const chosen = people?.students.find((s) => s.student_id === student);
  const dates = daysText(from_ms, to_ms === null ? Date.now() : to_ms - 1);
  const none = view === "pcs" ? people?.pcs.length === 0 : ready ? answer?.rows.length === 0 : people !== undefined;
  const old = shown?.key !== key;
  const filtered = lists && (list.pc !== "" || list.student !== "" || (view === "log" && (list.text !== "" || list.group !== "")));
  const shownDay = shown?.ask[2].from_ms ?? day;

  const periodBar = (
    <>
      <Segments
        label={t("history.period")}
        value={period}
        options={(["today", "week", "month", "own_period"] as const).map((p) => ({ value: p, text: t(`history.${p}`) }))}
        onChange={choosePeriod}
      />
      {period === "own_period" && (
        <form onSubmit={showOwn} className="flex flex-wrap items-center gap-2">
          <input type="date" aria-label={t("journal.from")} value={own.from} onChange={(e) => setOwn({ ...own, from: e.target.value })} className={FIELD} />
          <span aria-hidden>–</span>
          <input type="date" aria-label={t("journal.to")} value={own.to} onChange={(e) => setOwn({ ...own, to: e.target.value })} className={FIELD} />
          <Button
            type="submit"
            kind="secondary"
            disabled={ownSpan.from_ms === null || ownSpan.to_ms === null || ownSpan.from_ms >= ownSpan.to_ms}
          >
            {t("journal.show")}
          </Button>
        </form>
      )}
    </>
  );
  const filters = (
    <>
      <Choice label={t("history.pc")} value={list.pc} className="w-49" onChange={(next) => filterBy({ pc: next })}>
        <option value="">{t("journal.all_pcs")}</option>
        {people?.pcs.map((p) => (
          <option key={p.agent_pk} value={p.agent_pk}>
            {p.pc_name}
          </option>
        ))}
      </Choice>
      <Choice label={t("history.student")} value={list.student} className="w-55" onChange={(next) => filterBy({ student: next })}>
        <option value="">{t("history.all_students")}</option>
        {classes.map((c) => (
          <optgroup key={c} label={t("room.class", { name: c })}>
            {people?.students
              .filter((s) => s.class === c)
              .map((s) => (
                <option key={s.student_id} value={s.student_id}>
                  {s.name}
                </option>
              ))}
          </optgroup>
        ))}
        <option value={NOBODY}>{t("history.unsigned")}</option>
      </Choice>
    </>
  );
  const note = <p className="py-2.5 text-right text-xs text-muted">{t("history.note")}</p>;
  const cut = (max: number) =>
    answer?.rows.length === max && <p className="mt-3 text-muted">{t("history.first_rows", { count: max })}</p>;
  const empty = none && (
    <div role="status" className="flex flex-col items-start gap-3.5 rounded-sm bg-ground p-8">
      <strong className="text-xl">
        {t(
          view === "pcs"
            ? "history.nobody_sat"
            : view === "students"
              ? "history.not_there"
              : view === "tops" && tops === "blocked_all"
                ? "history.blocked_none"
                : "history.empty",
        )}
      </strong>
      {filtered && (
        <Button
          kind="secondary"
          onClick={() => {
            setTyped("");
            filterBy({ pc: "", student: "", group: "", text: "" });
          }}
        >
          {t("history.clear")}
        </Button>
      )}
    </div>
  );

  let body: ReactNode = null;
  let pane: ReactNode = null;
  if (view === "pcs") {
    const seat = seats.find((s) => s.pk === picked?.pk);
    const line = seat?.lines.find((l) => l.from === picked?.start);
    const today = shownDay === daysBack(1);
    body = (
      <>
        <DayStrip
          day={day}
          onDay={(next) => {
            setDay(next);
            setPicked(null);
            // The day of today goes on: a click asks for it again.
            setFresh((n) => n + 1);
          }}
        />
        {empty}
        {!none && answer && (
          <DayLine seats={seats} day={shownDay} now={today && shown ? shown.at : null} picked={picked} onPick={setPicked} />
        )}
      </>
    );
    if (!none && answer)
      pane = line ? (
        <SittingPane
          key={`${line.sitting.agent_pk} ${line.from}`}
          line={line}
          picked={picked?.run}
          go={go}
          onPick={(id) => setPicked({ pk: line.sitting.agent_pk, start: line.from, run: id })}
          onClose={() => setPicked(null)}
        />
      ) : seat && pickedPc !== undefined ? (
        <PcPane
          key={pickedPc}
          name={seat.name}
          rows={week?.pk === pickedPc ? week.rows : undefined}
          onClose={() => setPicked(null)}
          onPick={(s) => {
            setDay(dayFrom(s.start_ms));
            setPicked({ pk: s.agent_pk, start: s.start_ms });
          }}
        />
      ) : (
        <DayPane day={shownDay} seats={seats} onPick={setPicked} />
      );
  } else if (view === "students") {
    const line = lines.find((l) => sittingKey(l.sitting) === row) ?? lines[0];
    body = (
      <>
        <div className={BAR}>{periodBar}</div>
        {chosen && (
          <div className="mb-2 flex flex-wrap items-baseline gap-x-3">
            <h2 className="text-2xl leading-tight font-extrabold wrap-anywhere">{chosen.name}</h2>
            <span className="text-muted">{`${t("room.class", { name: chosen.class })}, ${dates}`}</span>
          </div>
        )}
        <div className={SCROLL}>
          {empty}
          {!none && answer && <Sittings lines={lines} picked={line && sittingKey(line.sitting)} onPick={setRow} />}
        </div>
        {note}
      </>
    );
    if (line) pane = <SittingPane key={sittingKey(line.sitting)} line={line} student go={go} />;
  } else if (view === "tops") {
    const of = answer?.view === "tops" ? answer : undefined;
    const top = of?.rows.find((r) => topKey(r) === row) ?? of?.rows[0];
    const all = filter.student === null;
    body = (
      <>
        <div className={BAR}>
          {periodBar}
          <div className="ml-auto flex flex-wrap gap-2">{filters}</div>
        </div>
        <div role="group" aria-label={t("journal.kind")} className="mb-2.5 flex flex-wrap gap-x-6">
          {TOP_VIEWS.map((id) => (
            <button
              key={id}
              type="button"
              aria-pressed={tops === id}
              onClick={() => {
                setTops(id);
                setRow(undefined);
              }}
              className="min-h-10 border-b-3 border-transparent text-lg font-bold text-muted hover:text-ink aria-pressed:border-ink aria-pressed:text-ink"
            >
              {t(`history.${id}`)}
            </button>
          ))}
        </div>
        {of && of.no_pages.length > 0 && !none && (
          <Note role="note" className="mb-2">
            {t("history.no_pages", { list: pcList(of.no_pages) })}
          </Note>
        )}
        <div className={SCROLL}>
          {empty}
          {of && !none && <TopTable rows={of.rows} name={of.tops} all={all} picked={top && topKey(top)} onPick={setRow} />}
          {cut(MAX_ROWS)}
        </div>
        {note}
      </>
    );
    if (of && top) pane = <TopPane key={topKey(top)} top={top} name={of.tops} all={all} period={dates} go={go} />;
  } else {
    const of = answer?.view === "log" ? answer : undefined;
    body = (
      <>
        <div className={BAR}>
          {periodBar}
          <div className="ml-auto flex flex-wrap gap-2">
            <input
              type="search"
              aria-label={t("history.find")}
              placeholder={t("history.find")}
              value={typed}
              onChange={(e) => setTyped(e.target.value)}
              className={`${FIELD} w-50`}
            />
            <Choice label={t("journal.kind")} value={list.group} className="w-40" onChange={(group) => filterBy({ group })}>
              <option value="">{t("journal.all_kinds")}</option>
              <option value="sites">{t("history.sites")}</option>
              <option value="apps">{t("history.apps")}</option>
              <option value="blocks">{t("history.blocked")}</option>
            </Choice>
            {filters}
          </div>
        </div>
        <div className={SCROLL}>
          {empty}
          {of && !none && <Log rows={of.rows} go={go} />}
        </div>
        <footer className="flex flex-wrap items-center gap-2 py-2.5">
          <span className="mr-auto text-xs text-muted">{t("history.note")}</span>
          {of && (turn.offset > 0 || of.more) && (
            <>
              <span className="text-muted">{t("journal.range", { from: turn.offset + 1, to: turn.offset + of.rows.length })}</span>
              <Button
                kind="secondary"
                icon="left"
                disabled={turn.offset === 0}
                onClick={() => setTurn({ offset: Math.max(0, turn.offset - MAX_ROWS), max_id: of.max_id })}
              >
                {t("journal.newer")}
              </Button>
              <Button
                kind="secondary"
                disabled={!of.more}
                onClick={() => setTurn({ offset: turn.offset + MAX_ROWS, max_id: of.max_id })}
              >
                {t("journal.older")}
                <Icon name="right" />
              </Button>
            </>
          )}
        </footer>
      </>
    );
  }

  return (
    <main className="flex min-h-0 flex-1 flex-col bg-white max-[760px]:overflow-y-auto">
      <header className="flex flex-wrap items-center gap-x-3 gap-y-2.5 px-8 pt-4 pb-3 max-xl:px-5">
        <div className="mr-3 flex items-center gap-1.5">
          <BackArrow />
          <h1 className="text-[2rem] leading-tight font-extrabold tracking-tight">{t("nav.history")}</h1>
        </div>
        <Segments
          label={t("history.look_at")}
          value={view}
          options={VIEWS.map((id) => ({ value: id, text: t(`history.${id}`) }))}
          onChange={(next) => {
            setView(next);
            setPicked(null);
            setRow(undefined);
            setTurn(FIRST);
          }}
        />
        <div className="ml-auto flex gap-2">
          <Choice
            label={t("policy.room")}
            value={room}
            className="w-39"
            onChange={(next) => {
              setRoom(next);
              setPeople(undefined);
              setShown(undefined);
              setPicked(null);
              filterBy({ pc: "", student: "" });
            }}
          >
            {rooms.map((r) => (
              <option key={r.room_id} value={r.room_id}>
                {r.name}
              </option>
            ))}
          </Choice>
          <Button
            kind="secondary"
            icon="collect"
            aria-label={t("history.export")}
            title={t("history.export")}
            disabled={!ready || people.pcs.length === 0}
            onClick={() => void exportFile()}
          >
            <span className="max-[1100px]:hidden">{t("history.export")}</span>
          </Button>
        </div>
      </header>
      <div className="flex min-h-0 flex-1 max-[760px]:flex-col">
        {view === "students" && (
          <section
            aria-label={t("history.students")}
            className="flex w-68 shrink-0 flex-col pl-8 max-xl:w-58 max-xl:pl-5 max-[760px]:max-h-60 max-[760px]:w-auto max-[760px]:pr-5"
          >
            <div className="flex gap-2 pt-1 pb-2.5">
              <input
                type="search"
                aria-label={t("history.find_student")}
                placeholder={t("history.find_student")}
                value={name}
                onChange={(e) => setName(e.target.value)}
                className={`${FIELD} flex-1`}
              />
              {classes.length > 1 && (
                <Choice
                  label={t("history.class")}
                  value={cls}
                  className="w-19.5"
                  onChange={(c) => {
                    setCls(c);
                    setName("");
                  }}
                >
                  {classes.map((c) => (
                    <option key={c}>{c}</option>
                  ))}
                </Choice>
              )}
            </div>
            <div className={`${SCROLL} pb-4`}>
              {students?.map((s) => (
                <button
                  key={s.student_id}
                  type="button"
                  aria-pressed={s.student_id === student}
                  onClick={() => {
                    setStudent(s.student_id);
                    setRow(undefined);
                  }}
                  className="group flex min-h-9 w-full items-center justify-between gap-2 rounded-lg px-2.5 py-1 text-left leading-tight font-semibold hover:bg-ground aria-pressed:bg-ink aria-pressed:text-white"
                >
                  <span className="min-w-0 wrap-anywhere">{s.name}</span>
                  <Attempts count={s.blocked} />
                </button>
              ))}
              {students?.length === 0 && (
                <p role="status" className="mx-2.5 mt-2 font-semibold">
                  {t("history.no_student")}
                </p>
              )}
            </div>
          </section>
        )}
        {/* An answer to the question before stays until the new one comes. */}
        <section
          aria-label={t(`history.${view}`)}
          aria-busy={old}
          className={`flex min-w-0 flex-1 flex-col pr-6 pl-8 transition-opacity max-xl:pr-4 max-xl:pl-5 ${old && answer ? "opacity-60" : ""}`}
        >
          {body}
        </section>
        {pane}
      </div>
    </main>
  );
}
