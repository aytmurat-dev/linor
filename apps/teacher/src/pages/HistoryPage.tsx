import { Button, Icon, Note, Segments, t, TextField, type IconName, type TextKey } from "@linor/ui-kit";
import { Fragment, useEffect, useMemo, useState, type ReactNode, type SyntheticEvent } from "react";
import * as api from "../api";
import { Lessons, Log, Sittings, Tops, type Go } from "../components/HistoryTables";
import { BackArrow, PAGE } from "../components/PageHead";
import { useStore } from "../store";
import { dateInput, daysBack, dayStart, daysText } from "../text";

const VIEWS = [
  ["pcs", "room"],
  ["students", "person"],
  ["sites", "web"],
  ["apps", "apps"],
  ["blocked_all", "ban"],
  ["lessons", "clock"],
  ["log", "list"],
] as const satisfies [string, IconName][];
type View = (typeof VIEWS)[number][0];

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

const FIELD = "h-11 min-w-0 rounded-md border-[1.5px] border-field bg-white px-2.5";

/** Every name comes with its own rows. */
async function fetchView(view: View, filter: api.ReportFilter, log: Omit<api.LogFilter, keyof api.ReportFilter>) {
  switch (view) {
    case "pcs":
    case "students":
      return { view, rows: await api.reportSittings(filter) };
    case "sites": {
      const { no_pages, rows } = await api.reportSites(filter);
      return { view, rows, no_pages };
    }
    case "apps":
      return { view, rows: await api.reportApps(filter) };
    case "blocked_all":
      return { view, rows: await api.reportBlocked(filter) };
    case "lessons":
      return { view, rows: await api.reportLessons(filter) };
    case "log":
      return { view, ...(await api.logsQuery({ ...filter, ...log })) };
  }
}
type Shown = Awaited<ReturnType<typeof fetchView>>;
type Ask = Parameters<typeof fetchView>;

/** One of the computers or students. */
function Pick({ text, blocked, on, onClick }: { text: string; blocked: number; on: boolean; onClick: () => void }) {
  return (
    <button
      type="button"
      aria-pressed={on}
      onClick={onClick}
      className="group flex min-h-11 items-center justify-between gap-2 rounded-md border-[1.5px] border-line bg-white px-2.5 py-1 text-left leading-tight font-bold hover:border-ink aria-pressed:border-ink aria-pressed:bg-ink aria-pressed:text-white"
    >
      <span className="min-w-0 wrap-anywhere">{text}</span>
      {blocked > 0 && (
        <span
          title={t("history.blocked_all")}
          className="flex shrink-0 items-center gap-1 text-sm text-danger group-aria-pressed:text-[#ff9c86]"
        >
          <Icon name="ban" className="size-3.5" />
          <span className="sr-only">{t("history.blocked_all")}: </span>
          {blocked}
        </span>
      )}
    </button>
  );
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

/** Who sat at the computers of a room and what they did there. */
export function HistoryPage() {
  const { rooms, selectedRoom, snapshot, run, notify } = useStore();
  const [room, setRoom] = useState(selectedRoom ?? rooms[0]?.room_id ?? "");
  const [period, setPeriod] = useState<Period>("week");
  // What is shown; own dates come here with the button, because every look is written down.
  const [span, setSpan] = useState<{ from_ms: number; to_ms: number | null }>({ from_ms: daysBack(7), to_ms: null });
  const [own, setOwn] = useState({ from: "", to: "" });
  const [view, setView] = useState<View>("pcs");
  const [people, setPeople] = useState<api.People>();
  // The open computer and the open student.
  const [pc, setPc] = useState("");
  const [student, setStudent] = useState("");
  const [cls, setCls] = useState("");
  const [name, setName] = useState("");
  // Filters of the lists.
  const [list, setList] = useState({ pc: "", student: "", group: "", text: "" });
  const [typed, setTyped] = useState("");
  const [turn, setTurn] = useState<{ offset: number; max_id: number | null }>(FIRST);
  const [shown, setShown] = useState<{ key: string; answer: Shown }>();

  const { from_ms, to_ms } = span;
  useEffect(() => {
    if (room === "") return;
    let current = true;
    void run(async () => {
      const next = await api.reportPeople({ room_id: room, agent_pk: null, student: null, from_ms, to_ms });
      if (!current) return;
      setPeople(next);
      const pcOf = next.pcs[0]?.agent_pk ?? "";
      setPc((old) => (next.pcs.some((p) => p.agent_pk === old) ? old : pcOf));
      const one = next.students[0];
      setStudent((old) => (next.students.some((s) => s.student_id === old) ? old : (one?.student_id ?? "")));
      setCls((old) => (next.students.some((s) => s.class === old) ? old : (one?.class ?? "")));
    });
    return () => {
      current = false;
    };
  }, [room, from_ms, to_ms, run]);

  const lists = view !== "pcs" && view !== "students";
  const filter: api.ReportFilter = {
    room_id: room,
    agent_pk: (view === "pcs" ? pc : lists ? list.pc : "") || null,
    student: view === "students" ? student : lists && list.student !== "" ? list.student.replace(NOBODY, "") : null,
    from_ms,
    to_ms,
  };
  const ask: Ask = [
    view,
    filter,
    { host: list.text, group: GROUPS.find((g) => g === list.group) ?? null, ...turn },
  ];
  // Without a computer or a student there is nobody to ask about.
  const ready = room !== "" && people !== undefined && (view !== "pcs" || pc !== "") && (view !== "students" || student !== "");
  const key = ready ? JSON.stringify(view === "log" ? ask : ask.slice(0, 2)) : "";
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
      const [of, asked, log] = JSON.parse(key) as Ask;
      const answer = await fetchView(of, asked, log);
      if (current) setShown({ key, answer });
    });
    return () => {
      current = false;
    };
  }, [key, run]);

  const go = useMemo<Go>(
    () => ({
      student: (id) => {
        setView("students");
        setStudent(id);
        setName("");
        setCls((old) => people?.students.find((s) => s.student_id === id)?.class ?? old);
      },
      pc: (pk) => {
        setView("pcs");
        setPc(pk);
      },
    }),
    [people],
  );
  const filterBy = (part: Partial<typeof list>) => {
    setList((old) => ({ ...old, ...part }));
    setTurn(FIRST);
  };
  const choosePeriod = (next: Period) => {
    setPeriod(next);
    if (next === "own_period") return setOwn({ from: dateInput(from_ms), to: dateInput(to_ms === null ? Date.now() : to_ms - 1) });
    setSpan({ from_ms: daysBack(PERIODS[next]), to_ms: null });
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

  const classes = [...new Set(people?.students.map((s) => s.class))];
  const wanted = name.trim().toLowerCase();
  const students = people?.students.filter((s) =>
    wanted === "" ? s.class === cls : s.name.toLowerCase().includes(wanted),
  );
  const chosen = people?.students.find((s) => s.student_id === student);
  const answer = shown?.answer.view === view ? shown.answer : undefined;
  const none = ready ? answer?.rows.length === 0 : people !== undefined;
  const sat = answer?.view === "pcs" ? new Set(answer.rows.map((s) => s.student_id).filter(Boolean)).size : 0;
  const noPages =
    answer?.view === "sites"
      ? answer.no_pages
      : answer?.view === "pcs" && answer.rows.some((s) => s.acts.some((a) => a.kind === "dns_ok"))
        ? answer.rows.slice(0, 1).map((s) => s.pc_name)
        : [];
  const title =
    view === "pcs"
      ? people?.pcs.find((p) => p.agent_pk === pc)?.pc_name
      : view === "students"
        ? chosen?.name
        : t(`history.${view}`);
  const under = [
    view === "students" && chosen && t("room.class", { name: chosen.class }),
    daysText(from_ms, to_ms === null ? Date.now() : to_ms - 1),
    sat > 0 && t("history.sat", { count: sat }),
  ];
  const goesOn = (s: api.Sitting) => {
    const now = snapshot?.room_id === room ? snapshot.pcs.find((p) => p.agent_pk === s.agent_pk) : undefined;
    if (!s.open || !now?.online || (now.student?.id ?? null) !== s.student_id) return false;
    // Only the last sitting of a computer can go on: the rows come newest first.
    if (answer?.view === "pcs" && answer.rows[0] !== s) return false;
    return s.student_id !== null || Date.now() - s.end_ms < EMPTY_MS;
  };
  const filtered = lists && (list.pc !== "" || list.student !== "" || (view === "log" && (list.text !== "" || list.group !== "")));
  const emptyText: TextKey =
    view === "pcs"
      ? "history.nobody_sat"
      : view === "students"
        ? "history.not_there"
        : view === "blocked_all"
          ? "history.blocked_none"
          : "history.empty";

  return (
    <main className={PAGE}>
      <header className="mb-7 flex flex-wrap items-center gap-3">
        <div className="mr-4 flex items-center gap-1.5">
          <BackArrow />
          <h1 className="text-[2rem] leading-tight font-extrabold tracking-tight">{t("nav.history")}</h1>
        </div>
        <Choice
          label={t("policy.room")}
          value={room}
          className="w-40"
          onChange={(next) => {
            setRoom(next);
            setPeople(undefined);
            setShown(undefined);
            filterBy({ pc: "", student: "" });
          }}
        >
          {rooms.map((r) => (
            <option key={r.room_id} value={r.room_id}>
              {r.name}
            </option>
          ))}
        </Choice>
        <Segments
          label={t("history.period")}
          value={period}
          options={(["today", "week", "month", "own_period"] as const).map((p) => ({ value: p, text: t(`history.${p}`) }))}
          onChange={choosePeriod}
        />
        <Button icon="collect" className="ml-auto" disabled={!ready} onClick={() => void exportFile()}>
          {t("history.export")}
        </Button>
      </header>
      {period === "own_period" && (
        <form onSubmit={showOwn} className="-mt-3 mb-7 flex flex-wrap items-end gap-2.5">
          <TextField type="date" label={t("journal.from")} value={own.from} onChange={(from) => setOwn({ ...own, from })} />
          <TextField type="date" label={t("journal.to")} value={own.to} onChange={(to) => setOwn({ ...own, to })} />
          <Button
            type="submit"
            kind="secondary"
            disabled={ownSpan.from_ms === null || ownSpan.to_ms === null || ownSpan.from_ms >= ownSpan.to_ms}
          >
            {t("journal.show")}
          </Button>
        </form>
      )}
      <div className="flex items-start gap-10 max-[1040px]:flex-col max-[1040px]:items-stretch max-[1040px]:gap-5">
        <nav
          aria-label={t("nav.history")}
          className="flex w-60 shrink-0 flex-col gap-0.5 max-[1040px]:w-auto max-[1040px]:flex-row max-[1040px]:flex-wrap"
        >
          {VIEWS.map(([id, icon], i) => (
            <Fragment key={id}>
              {i === 2 && <hr className="my-2 w-full border-line" />}
              <button
                type="button"
                aria-pressed={view === id}
                onClick={() => {
                  setView(id);
                  setTurn(FIRST);
                }}
                className="flex min-h-11.5 items-center gap-3 rounded-md px-3 text-left leading-tight font-bold hover:bg-ground aria-pressed:bg-ink aria-pressed:text-white"
              >
                <Icon name={icon} className="size-5.5" />
                {t(`history.${id}`)}
              </button>
            </Fragment>
          ))}
          <p className="mx-3 mt-3.5 text-sm text-muted max-[1040px]:w-full max-[1040px]:mt-1">{t("history.note")}</p>
        </nav>
        <section aria-label={title} aria-busy={shown?.key !== key} className="w-full min-w-0 flex-1">
          {view === "pcs" && (
            <div role="group" aria-label={t("history.pcs")} className="mb-6.5 grid grid-cols-[repeat(auto-fill,minmax(7.25rem,1fr))] gap-1.5">
              {people?.pcs.map((p) => (
                <Pick key={p.agent_pk} text={p.pc_name} blocked={p.blocked} on={p.agent_pk === pc} onClick={() => setPc(p.agent_pk)} />
              ))}
            </div>
          )}
          {view === "students" && (
            <>
              <div className="mb-3 flex flex-wrap gap-3">
                <input
                  type="search"
                  aria-label={t("history.find_student")}
                  placeholder={t("history.find_student")}
                  value={name}
                  onChange={(e) => setName(e.target.value)}
                  className={`${FIELD} w-65`}
                />
                {classes.length > 1 && (
                  <Segments
                    label={t("history.class")}
                    value={wanted === "" ? cls : undefined}
                    options={classes.map((c) => ({ value: c, text: c }))}
                    onChange={(c) => {
                      setCls(c);
                      setName("");
                    }}
                  />
                )}
              </div>
              <div
                role="group"
                aria-label={t("history.students")}
                className="mb-6.5 grid grid-cols-[repeat(auto-fill,minmax(12.25rem,1fr))] gap-1.5"
              >
                {students?.map((s) => (
                  <Pick
                    key={s.student_id}
                    text={s.name}
                    blocked={s.blocked}
                    on={s.student_id === student}
                    onClick={() => setStudent(s.student_id)}
                  />
                ))}
              </div>
              {students?.length === 0 && (
                <p role="status" className="-mt-3.5 mb-6.5 font-semibold">
                  {t("history.no_student")}
                </p>
              )}
            </>
          )}
          {title !== undefined && (
            <div className="mb-3.5 flex flex-wrap items-center gap-x-3.5 gap-y-2.5">
              <h2 className="text-2xl leading-tight font-extrabold wrap-anywhere">{title}</h2>
              <span className="text-muted">{under.filter(Boolean).join(", ")}</span>
              {lists && (
                <div className="ml-auto flex flex-wrap gap-2">
                  <Choice label={t("history.pc")} value={list.pc} className="w-50" onChange={(next) => filterBy({ pc: next })}>
                    <option value="">{t("journal.all_pcs")}</option>
                    {people?.pcs.map((p) => (
                      <option key={p.agent_pk} value={p.agent_pk}>
                        {p.pc_name}
                      </option>
                    ))}
                  </Choice>
                  <Choice
                    label={t("history.student")}
                    value={list.student}
                    className="w-60"
                    onChange={(next) => filterBy({ student: next })}
                  >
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
                </div>
              )}
            </div>
          )}
          {view === "log" && (
            <div className="mb-3 flex flex-wrap items-center gap-3">
              <input
                type="search"
                aria-label={t("history.find")}
                placeholder={t("history.find")}
                value={typed}
                onChange={(e) => setTyped(e.target.value)}
                className={`${FIELD} w-65`}
              />
              <Segments
                label={t("journal.kind")}
                value={list.group}
                options={[
                  { value: "", text: t("journal.all_kinds") },
                  { value: "sites", text: t("history.sites") },
                  { value: "apps", text: t("history.apps") },
                  { value: "blocks", text: t("history.blocked") },
                ]}
                onChange={(group) => filterBy({ group })}
              />
            </div>
          )}
          {noPages.length > 0 && !none && (
            <Note role="note" className="mb-3.5">
              {t("history.no_pages", { list: pcList(noPages) })}
            </Note>
          )}
          {/* An answer to the question before stays until the new one comes. */}
          <div key={view === "log" ? view : shown?.key} className={shown?.key === key ? "" : "opacity-50"}>
            {none && (
              <div role="status" className="flex flex-col items-start gap-3.5 rounded-sm bg-ground px-8 py-10">
                <strong className="text-xl">{t(emptyText)}</strong>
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
            )}
            {answer && !none && <Answer of={answer} all={filter.student === null} goesOn={goesOn} go={go} />}
            {answer?.view !== "log" && answer?.rows.length === MAX_ROWS && (
              <p className="mt-3 text-muted">{t("history.first_rows", { count: MAX_ROWS })}</p>
            )}
          </div>
          {answer?.view === "log" && (turn.offset > 0 || answer.more) && (
            <footer className="mt-4 flex items-center justify-end gap-2">
              <span className="mr-auto text-muted">
                {t("journal.range", { from: turn.offset + 1, to: turn.offset + answer.rows.length })}
              </span>
              <Button
                kind="secondary"
                icon="left"
                disabled={turn.offset === 0}
                onClick={() => setTurn({ offset: Math.max(0, turn.offset - MAX_ROWS), max_id: answer.max_id })}
              >
                {t("journal.newer")}
              </Button>
              <Button
                kind="secondary"
                disabled={!answer.more}
                onClick={() => setTurn({ offset: turn.offset + MAX_ROWS, max_id: answer.max_id })}
              >
                {t("journal.older")}
                <Icon name="right" />
              </Button>
            </footer>
          )}
        </section>
      </div>
    </main>
  );
}

function Answer({ of, all, goesOn, go }: {
  of: Shown;
  all: boolean;
  goesOn: (sitting: api.Sitting) => boolean;
  go: Go;
}) {
  switch (of.view) {
    case "pcs":
    case "students":
      return <Sittings rows={of.rows} by={of.view === "pcs" ? "pc" : "student"} goesOn={goesOn} go={go} />;
    case "sites":
    case "apps":
      return <Tops rows={of.rows} name={of.view} all={all} go={go} />;
    case "blocked_all":
      return <Tops rows={of.rows} name="blocked" all={all} go={go} />;
    case "lessons":
      return <Lessons rows={of.rows} go={go} />;
    case "log":
      return <Log rows={of.rows} go={go} />;
  }
}
