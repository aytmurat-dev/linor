import { Button, errorText, Icon, IconButton, Modal, Note, Segments, t, type IconName, type TextKey } from "@linor/ui-kit";
import { useCallback, useEffect, useState, type ReactNode, type SyntheticEvent } from "react";
import * as api from "../api";
import { useNow } from "../now";
import { inUse, programFile, programName } from "../programs";
import { useStore } from "../store";
import { clock, hourText } from "../text";
import { Check } from "./Check";
import { ConfirmModal, UnsavedModal } from "./ConfirmModal";
import { overInternet, type Act } from "./LessonParts";
import { NameModal } from "./NameModal";
import { Split } from "./PageHead";
import { SiteSets } from "./SiteSets";

const MAX_MINUTES = 480;
const DEFAULT_MINUTES = 45;
/** One click on minus or plus. */
const STEP = 5;
/** One click while the exam runs. */
const EXTRA_MINUTES = 10;
const MAX_NAME = 40;
/** Offered without typing: most exams need the first and forbid the others. */
const BROWSERS = ["chrome.exe"];
const MESSENGERS = ["telegram.exe", "discord.exe"];

const lines = (text: string) => text.split(/[\s,;]+/).filter((line) => line !== "");
/** As the exam calls them. */
const who = (pc: api.PcInfo) => pc.student?.name ?? pc.pc_name;
const unique = (list: string[]) => [...new Set(list)];

/** The exam and the poll are two halves of one section. */
export function ExamChoice({ value }: { value: "exam" | "quiz" }) {
  const openPage = useStore((s) => s.openPage);
  return (
    <Segments
      label={t("exam.kind")}
      value={value}
      options={[
        { value: "exam", text: t("nav.exam"), icon: "exam" },
        { value: "quiz", text: t("quiz.title"), icon: "poll" },
      ]}
      onChange={openPage}
    />
  );
}

/** One thing to decide: its name at the left. */
function Row({ title, help, children }: { title: string; help?: string; children: ReactNode }) {
  return (
    <section
      aria-label={title}
      className="grid gap-x-7 gap-y-2.5 border-b border-line py-5 lg:grid-cols-[13rem_minmax(0,1fr)]"
    >
      <div>
        <h2 className="text-lg leading-tight font-extrabold">{title}</h2>
        {help !== undefined && <p className="mt-1 text-[0.90625rem] text-muted">{help}</p>}
      </div>
      <div className="min-w-0 self-center">{children}</div>
    </section>
  );
}

/** A field with its button; what is typed goes to the list with Enter too. */
function AddField({ label, placeholder, value, onChange, onAdd }: {
  label: string;
  placeholder: string;
  value: string;
  onChange: (text: string) => void;
  onAdd: () => void;
}) {
  const submit = (e: SyntheticEvent) => {
    e.preventDefault();
    if (value.trim() !== "") onAdd();
  };
  return (
    <form onSubmit={submit} className="flex gap-2">
      <input
        aria-label={label}
        placeholder={placeholder}
        value={value}
        onChange={(e) => onChange(e.target.value)}
        className="h-11 min-w-0 flex-1 rounded-md border-[1.5px] border-field bg-white px-3"
      />
      <Button type="submit" kind="secondary" disabled={value.trim() === ""}>
        {t("apps.add")}
      </Button>
    </form>
  );
}

/** Programs to tick. One that is not among them is written. */
function Programs({ label, placeholder = t("exam.app_hint"), offered, value, launchers, onChange }: {
  label: string;
  placeholder?: string;
  offered: string[];
  value: string[];
  launchers: api.LauncherInfo[];
  onChange: (list: string[]) => void;
}) {
  /** Stay in sight without their tick. */
  const [added, setAdded] = useState<string[]>([]);
  const [text, setText] = useState("");
  const add = () => {
    const exe = programFile(text, launchers);
    setAdded([...added, exe]);
    onChange(unique([...value, exe]));
    setText("");
  };
  return (
    <>
      <div className="mb-3 flex flex-wrap gap-x-6.5 gap-y-3 empty:hidden">
        {unique([...offered, ...added, ...value]).map((exe) => (
          <Check
            key={exe}
            label={programName(exe, launchers)}
            title={exe}
            on={value.includes(exe)}
            onChange={(on) => {
              setAdded([...added, exe]);
              onChange(on ? [...value, exe] : value.filter((x) => x !== exe));
            }}
          />
        ))}
      </div>
      <AddField label={label} placeholder={placeholder} value={text} onChange={setText} onAdd={add} />
    </>
  );
}

/** The form of an exam (7.9.1). */
export function ExamModal({ snapshot, launchers, onStart }: {
  snapshot: api.RoomSnapshot;
  launchers: api.LauncherInfo[];
  onStart: (exam: api.Exam) => void;
}) {
  const { run, notify } = useStore();
  const [saved, setSaved] = useState<api.ExamTemplate[]>([]);
  const [template, setTemplate] = useState("");
  const [allow, setAllow] = useState<string[]>([]);
  /** A site that is typed and not added yet; it counts too. */
  const [site, setSite] = useState("");
  const [apps, setApps] = useState<string[]>([]);
  const [block, setBlock] = useState<string[]>([]);
  const [minutes, setMinutes] = useState(String(DEFAULT_MINUTES));
  const [mute, setMute] = useState(false);
  /** The form gets a name; `start`: the exam begins right after it. */
  const [naming, setNaming] = useState<"save" | "start">();
  const [starting, setStarting] = useState(false);
  const exam: api.Exam = {
    allow: unique([...allow, ...lines(site)]),
    apps,
    block_exe: block,
    minutes: Number(minutes),
    mute,
  };
  const noMessengers = MESSENGERS.every((exe) => block.includes(exe));
  /** One messenger alone, from an old template, is a program like the others. */
  const others = noMessengers ? block.filter((exe) => !MESSENGERS.includes(exe)) : block;
  const form = JSON.stringify(exam);
  /** The form as it was opened or saved. */
  const [kept, setKept] = useState(form);
  /** Waits for the answer whether the changes may be lost. */
  const [leave, setLeave] = useState<string>();
  const now = useNow();

  const load = useCallback(() => run(async () => setSaved(await api.examSaved())), [run]);
  useEffect(() => void load(), [load]);

  const open = (id: string) => {
    setLeave(undefined);
    setTemplate(id);
    const x = saved.find((e) => e.template_id === id);
    const next: api.Exam = {
      allow: x?.allow ?? [],
      apps: x?.apps ?? [],
      block_exe: x?.block_exe ?? [],
      minutes: x?.minutes ?? DEFAULT_MINUTES,
      mute: x?.mute ?? false,
    };
    setAllow(next.allow);
    setSite("");
    setApps(next.apps);
    setBlock(next.block_exe);
    setMinutes(String(next.minutes));
    setMute(next.mute);
    setKept(JSON.stringify(next));
  };
  const save = async (name: string) => {
    setNaming(undefined);
    if (!(await run(async () => setTemplate(await api.examSave(name, exam))))) return;
    setKept(form);
    notify(t("template.saved"));
    // The changes were saved on the way to another template.
    if (leave !== undefined) open(leave);
    if (naming === "start") onStart(exam);
    await load();
  };
  const openName = saved.find((x) => x.template_id === template)?.name ?? "";
  const step = (by: number) => {
    // 47 goes to 45 or 50, not to 42 or 52.
    const next = by < 0 ? Math.ceil(exam.minutes / STEP) - 1 : Math.floor(exam.minutes / STEP) + 1;
    setMinutes(String(Math.min(MAX_MINUTES, Math.max(STEP, (next || 1) * STEP))));
  };
  const refused = snapshot.rights?.may_allowlist === false;
  // A computer on the internet takes only the rules of a saved template.
  const byName = overInternet(snapshot) && (template === "" || form !== kept);
  const ready = Number.isInteger(exam.minutes) && exam.minutes >= 1 && exam.minutes <= MAX_MINUTES;
  const time = clock(now + exam.minutes * 60_000).slice(0, 5);

  const count = snapshot.pcs.filter((pc) => pc.connected && pc.in_lesson).length;
  const facts: [IconName, string][] = [
    ["clock", ready ? t("exam.sum_time", { minutes: exam.minutes, time }) : t("exam.minutes")],
    ["web", exam.allow.length === 0 ? t("exam.sum_no_sites") : t("exam.sum_sites", { count: exam.allow.length })],
    ["apps", t("exam.sum_apps", { count: exam.apps.length })],
    ["room", t("exam.sum_pcs", { count })],
  ];
  const summary = (
    <ul className="space-y-3.5">
      {facts.map(([icon, text]) => (
        <li key={icon} className="flex gap-3">
          <Icon name={icon} />
          <span className="min-w-0">{text}</span>
        </li>
      ))}
    </ul>
  );
  const offered = [...BROWSERS, ...launchers.map((l) => l.exe).filter((exe) => exe !== "")];
  return (
    <Split
      title={t("nav.exam")}
      choice={<ExamChoice value="exam" />}
      dark
      sideLabel={t("exam.start")}
      side={
        <>
          <div>
            <h2 className="mb-4 text-xl leading-tight font-extrabold">{t("exam.sum_title")}</h2>
            {summary}
          </div>
          <div className="flex flex-col gap-3">
            <Button kind="secondary" icon="run" className="min-h-13 text-lg" disabled={!ready || refused} onClick={() => (byName ? setNaming("start") : setStarting(true))}>
              {t("exam.start")}
            </Button>
            <Button kind="on" className="border-white/45" disabled={!ready} onClick={() => setNaming("save")}>
              {t("template.save")}
            </Button>
          </div>
          <p className="mt-auto text-[0.90625rem] text-white/75">{t("exam.try_first")}</p>
        </>
      }
    >
      {refused && (
        <Note tone="red" role="alert" className="mt-5">
          {errorText("exam_not_allowed")}
        </Note>
      )}
      {overInternet(snapshot) && (
        <Note role="note" className="mt-5">
          {t("exam.need_template")}
        </Note>
      )}
      <div role="group" aria-label={t("template.title")} className="mt-5 flex flex-wrap items-center gap-2 border-b-[1.5px] border-ink pb-5.5">
        {saved.length > 0 && <span className="mr-1.5 font-bold">{t("exam.templates")}</span>}
        {[{ template_id: "", name: t("exam.new") }, ...saved].map((x) => (
          <button
            key={x.template_id}
            type="button"
            aria-pressed={template === x.template_id}
            onClick={() => (form === kept ? open(x.template_id) : setLeave(x.template_id))}
            className="min-h-10 rounded-md border-[1.5px] border-ink bg-white px-3.5 text-[0.9375rem] font-bold hover:bg-sunk aria-pressed:bg-ink aria-pressed:text-white"
          >
            {x.name}
          </button>
        ))}
      </div>
      <Row title={t("exam.time")} help={t("exam.time_help")}>
        <div className="flex flex-wrap items-center gap-3.5">
          <IconButton icon="minus" label={t("exam.less", { minutes: STEP })} className="size-11! border-[1.5px] border-field" onClick={() => step(-1)} />
          <input
            aria-label={t("exam.minutes")}
            inputMode="numeric"
            maxLength={3}
            value={minutes}
            aria-invalid={!ready}
            onChange={(e) => setMinutes(e.target.value.replace(/\D/g, ""))}
            className="w-26 rounded-md bg-transparent text-center font-tall text-[4.75rem] leading-none font-black tabular-nums hover:bg-ground aria-invalid:text-danger"
          />
          <IconButton icon="plus" label={t("exam.more", { minutes: STEP })} className="size-11! border-[1.5px] border-field" onClick={() => step(1)} />
          <span className="text-lg font-semibold">{ready ? t("exam.ends_at", { time }) : t("exam.minutes")}</span>
        </div>
      </Row>
      <Row title={t("exam.sites")} help={t("exam.sites_help")}>
        {allow.length > 0 && (
          <ul className="mb-2.5 flex flex-wrap gap-2">
            {allow.map((x) => (
              <li key={x} className="flex min-h-10 animate-in items-center gap-1 rounded-md bg-sunk pl-3.5 font-bold break-all">
                {x}
                <IconButton icon="x" label={`${t("apps.remove")}: ${x}`} className="[&_svg]:size-4" onClick={() => setAllow(allow.filter((y) => y !== x))} />
              </li>
            ))}
          </ul>
        )}
        <AddField
          label={t("rules.add_site")}
          placeholder="example.com"
          value={site}
          onChange={setSite}
          onAdd={() => {
            setAllow(exam.allow);
            setSite("");
          }}
        />
        <SiteSets onAdd={(domains) => setAllow(unique([...allow, ...domains]))} />
      </Row>
      <Row title={t("exam.apps")} help={t("exam.apps_help")}>
        <Programs label={t("exam.apps")} offered={offered} value={apps} launchers={launchers} onChange={setApps} />
      </Row>
      <Row title={t("exam.more_rules")}>
        <div className="mb-3 flex flex-col gap-3">
          <Check
            label={t("exam.no_messengers")}
            on={noMessengers}
            onChange={(on) => setBlock(on ? unique([...block, ...MESSENGERS]) : others)}
          />
          <Check label={t("exam.mute")} on={mute} onChange={setMute} />
        </div>
        <Programs
          label={t("exam.block")}
          placeholder={t("exam.block")}
          offered={[]}
          value={others}
          launchers={launchers}
          onChange={(list) => setBlock(noMessengers ? unique([...MESSENGERS, ...list]) : list)}
        />
      </Row>
      {starting && (
        <ConfirmModal
          title={t("exam.start")}
          action={t("exam.start")}
          disabled={!ready || refused}
          onConfirm={() => {
            setStarting(false);
            onStart(exam);
          }}
          onClose={() => setStarting(false)}
        >
          {summary}
        </ConfirmModal>
      )}
      {leave !== undefined && naming === undefined && (
        <UnsavedModal
          text={openName === "" ? t("exam.unsaved_new") : t("exam.unsaved", { name: openName })}
          onSave={ready ? () => (openName === "" ? setNaming("save") : void save(openName)) : undefined}
          onLeave={() => open(leave)}
          onClose={() => setLeave(undefined)}
        />
      )}
      {naming && (
        <NameModal
          title={t(naming === "start" ? "exam.save_first" : "template.save")}
          label={t("template.name")}
          max={MAX_NAME}
          initial={openName}
          again
          taken={saved.map((x) => x.name)}
          action={naming === "start" ? t("exam.save_start") : undefined}
          onSave={(name) => void save(name)}
          onClose={() => {
            setNaming(undefined);
            setLeave(undefined);
          }}
        >
          {naming === "start" && (
            <p className="mb-4">{t("exam.save_first_text", { count: snapshot.pcs.filter((pc) => pc.path === "net").length })}</p>
          )}
        </NameModal>
      )}
    </Split>
  );
}

/** The lesson ends during an exam (H02-02). */
export function EndExamModal({ title, exam, stay = t("common.cancel"), onEnd, onClose }: {
  title: string;
  exam: api.ExamInfo;
  /** The button that changes nothing. */
  stay?: string;
  /** `both`: the rules on the computers end too. */
  onEnd: (both: boolean) => void;
  onClose: () => void;
}) {
  const time = clock(exam.ends_ms).slice(0, 5);
  return (
    <Modal
      title={title}
      onClose={onClose}
      footer={
        <>
          <Button onClick={() => onEnd(true)}>{t("exam.end_both")}</Button>
          <Button kind="secondary" onClick={() => onEnd(false)}>{t("exam.keep_rules", { time })}</Button>
          <Button kind="secondary" onClick={onClose}>{stay}</Button>
        </>
      }
    >
      <p>{t("exam.end_question", { time })}</p>
    </Modal>
  );
}

/** The exam while it runs, and its result (7.9.5, 7.9.6). */
export function ExamResults({ exam, pcs, launchers, act }: {
  exam: api.ExamInfo;
  pcs: api.PcInfo[];
  launchers: api.LauncherInfo[];
  act: Act;
}) {
  const { run, notify } = useStore();
  /** A question before something that cannot be taken back. */
  const [asks, setAsks] = useState<"end" | "forget">();
  const [extending, setExtending] = useState(false);
  const over = exam.ended_ms !== null;
  const save = () =>
    run(async () => {
      const path = await api.chooseReportTarget(t("exam.file_name"));
      if (path === null) return;
      await api.examExport(path);
      notify(t("exam.exported"));
    });
  const extend = async () => {
    setExtending(true);
    await act(() => api.examExtend(EXTRA_MINUTES));
    setExtending(false);
  };
  const named = (exe: string) => programName(exe, launchers);
  const exporting = (
    <Button kind={over ? "primary" : "secondary"} icon="collect" disabled={exam.count + exam.gaps.length === 0} onClick={() => void save()}>
      {t("exam.export")}
    </Button>
  );
  return (
    <Split
      {...(over && { title: t("exam.finished"), choice: <ExamChoice value="exam" /> })}
      sideLabel={t("exam.violations")}
      side={
        <>
          <section>
            <h2 className="mb-3 text-xl leading-tight font-extrabold">{t("exam.violations_count", { count: exam.count })}</h2>
            {exam.count === 0 && <p className="text-muted">{t("layer.no_attempts")}</p>}
            {exam.count > exam.violations.length && (
              <p className="mb-2 text-[0.90625rem] text-muted">{t("exam.newest", { count: exam.violations.length })}</p>
            )}
            <ul aria-label={t("exam.violations")} className="max-h-96 overflow-y-auto">
              {exam.violations.map((v, i) => (
                <li key={exam.count - i} className="flex animate-in gap-3 border-t border-field/45 py-3">
                  <span className="shrink-0 text-muted tabular-nums">{hourText(v.ts_ms)}</span>
                  <span className="min-w-0 flex-1 leading-snug break-words">
                    <strong className="block">{v.name}</strong>
                    <span title={v.exe} className="font-semibold text-danger">{named(v.exe)}</span>{" "}
                    <span className="text-muted">{v.title}</span>
                  </span>
                </li>
              ))}
            </ul>
          </section>
          {exam.gaps.length > 0 && (
            <section>
              <h2 className="mb-1 text-lg font-extrabold">{t("exam.gaps")}</h2>
              <ul aria-label={t("exam.gaps")} className="max-h-48 overflow-y-auto">
                {exam.gaps.map((gap) => (
                  <li key={`${gap.agent_pk} ${gap.from_ms}`} className="flex justify-between gap-2 border-b border-line py-2 last:border-0">
                    <span className="truncate font-bold">{gap.name}</span>
                    <span className="shrink-0 text-muted tabular-nums">
                      {hourText(gap.from_ms)} – {gap.to_ms === null ? t("exam.gap_now") : hourText(gap.to_ms)}
                    </span>
                  </li>
                ))}
              </ul>
              <p className="mt-2 text-[0.90625rem] text-muted">{t("exam.gaps_note")}</p>
            </section>
          )}
          {!over && <div className="*:w-full">{exporting}</div>}
          {over && <p className="mt-auto text-[0.90625rem] text-muted">{t("exam.forget_help")}</p>}
        </>
      }
    >
      <div className="mt-1.5 mb-7 flex flex-wrap items-end gap-x-6 gap-y-4">
        {exam.ended_ms === null ? (
          <>
            <TimeLeft exam={exam} />
            <div className="ml-auto flex flex-wrap gap-2">
              <Button kind="secondary" icon="plus" disabled={extending} onClick={() => void extend()}>
                {t("exam.extend", { minutes: EXTRA_MINUTES })}
              </Button>
              <Button kind="secondary" onClick={() => setAsks("end")}>{t("exam.end")}</Button>
            </div>
          </>
        ) : (
          <>
            <p className="text-muted">
              {t("exam.lasted", { minutes: Math.round((exam.ended_ms - exam.started_ms) / 60_000) })}
            </p>
            <div className="ml-auto flex flex-wrap gap-2">
              {exporting}
              <Button kind="bare" icon="trash" className="text-danger" onClick={() => setAsks("forget")}>
                {t("exam.forget")}
              </Button>
            </div>
          </>
        )}
      </div>
      {over && exam.kept && <Note className="mb-6">{t("exam.kept", { time: clock(exam.ends_ms) })}</Note>}
      <Tracks exam={exam} pcs={pcs} named={named} />
      {asks !== undefined && (
        <ConfirmModal
          title={t(asks === "end" ? "exam.end_ask" : "exam.forget_ask")}
          action={t(asks === "end" ? "exam.end_do" : "template.delete")}
          icon={asks === "end" ? undefined : "trash"}
          stay={asks === "end" ? t("exam.go_on") : undefined}
          danger
          onConfirm={() => {
            setAsks(undefined);
            if (asks === "end") void act(api.examEnd);
            else void run(api.examClose);
          }}
          onClose={() => setAsks(undefined)}
        >
          <p>{t(`exam.${asks}_confirm`)}</p>
        </ConfirmModal>
      )}
    </Split>
  );
}

const two = (n: number) => String(n).padStart(2, "0");
const TICKS = 45;

/** The time of the exam in tall numbers, and how much of it is over. */
function TimeLeft({ exam }: { exam: api.ExamInfo }) {
  const now = useNow();
  const left = Math.max(0, Math.ceil((exam.ends_ms - now) / 1000));
  const all = Math.max(1, exam.ends_ms - exam.started_ms);
  const over = Math.min(1, Math.max(0, (now - exam.started_ms) / all));
  const minutes = (part: number) => Math.round((all * part) / 60_000);
  return (
    <>
      <div>
        <div className="flex flex-wrap items-baseline gap-x-3">
          <h1 className="text-lg font-bold">{t("exam.left")}</h1>
          <p className="text-muted">{t("exam.until", { time: hourText(exam.ends_ms) })}</p>
        </div>
        <span role="timer" className="mt-2.5 block font-tall text-9xl leading-[0.8] font-black tabular-nums">
          {`${two(Math.floor(left / 60))}:${two(left % 60)}`}
        </span>
      </div>
      <span
        role="img"
        aria-label={t("exam.passed", { all: minutes(1), count: minutes(over) })}
        className="flex h-17 min-w-0 flex-1 basis-60 items-end gap-0.75"
      >
        {Array.from({ length: TICKS }, (_, i) => (
          <span key={i} className={`max-w-1.75 flex-1 ${i < Math.floor(over * TICKS) ? "h-2.5 bg-field" : "h-full bg-ink"}`} />
        ))}
      </span>
    </>
  );
}

/** Columns of the time over the tracks. */
const HOURS = 4;

/** Everybody in the exam: when a forbidden program was opened, and when nobody was watched. */
function Tracks({ exam, pcs, named }: { exam: api.ExamInfo; pcs: api.PcInfo[]; named: (exe: string) => string }) {
  const now = useNow();
  const over = exam.ended_ms !== null;
  const here = pcs.filter((pc) => pc.in_lesson).sort((a, b) => who(a).localeCompare(who(b), undefined, { numeric: true }));
  const names = [...new Set([...here.map(who), ...[...exam.violations, ...exam.gaps].map((x) => x.name)])];
  if (names.length === 0) return null;
  const long = Math.max(1, exam.ends_ms - exam.started_ms);
  const at = (ms: number) => Math.min(100, Math.max(0, ((ms - exam.started_ms) / long) * 100));
  const end = at(exam.ended_ms ?? now);
  const key = (mark: string, text: TextKey) => (
    <span className="flex items-center gap-2">
      <span className={mark} />
      {t(text)}
    </span>
  );
  return (
    <div className="overflow-x-auto">
      <div className="min-w-150">
        <p aria-hidden className="flex gap-4 border-b-2 border-ink pb-2 text-sm font-semibold text-muted tabular-nums">
          <span className="w-48">{t("exam.student")}</span>
          <span className="flex flex-1 justify-between">
            {Array.from({ length: HOURS }, (_, i) => (
              <span key={i}>{hourText(exam.started_ms + (long * i) / (HOURS - 1))}</span>
            ))}
          </span>
          <span className="w-22 text-right">{t("exam.faults")}</span>
        </p>
        <ul aria-label={t("nav.exam")}>
          {names.map((name) => {
            const faults = exam.violations.filter((v) => v.name === name);
            const gaps = exam.gaps.filter((gap) => gap.name === name);
            const pc = here.find((x) => who(x) === name);
            // It stands in front now; the list may have only the newest ones.
            const shownNow = !over && pc !== undefined && exam.wrong.includes(pc.agent_pk) ? inUse(pc)?.exe : undefined;
            const count = Math.max(faults.length, shownNow === undefined ? 0 : 1);
            const away = !over && (gaps.some((gap) => gap.to_ms === null) || pc?.connected === false);
            return (
              <li key={name} className="flex min-h-11 items-center gap-4 border-b border-line">
                <span className="w-48 shrink-0 py-1 leading-snug">
                  <strong className="block truncate" title={name}>{name}</strong>
                  {shownNow !== undefined && (
                    <span className="block truncate text-sm font-semibold text-danger">{t("exam.opened", { name: named(shownNow) })}</span>
                  )}
                </span>
                <span
                  role="img"
                  aria-label={faults.length === 0 ? t("exam.no_faults") : faults.map((v) => named(v.exe)).join(", ")}
                  className="relative h-5.5 flex-1"
                >
                  <span className="absolute inset-x-0 top-2.5 h-0.5 bg-line" />
                  <span className="absolute top-2.25 left-0 h-1 bg-green" style={{ width: `${end}%` }} />
                  {gaps.map((gap) => (
                    <span
                      key={gap.from_ms}
                      className="absolute top-1 h-3.5 border-[1.5px] border-dashed border-field bg-white"
                      style={{ left: `${at(gap.from_ms)}%`, width: `${Math.max(1, (gap.to_ms === null ? end : at(gap.to_ms)) - at(gap.from_ms))}%` }}
                    />
                  ))}
                  {faults.map((v, i) => (
                    <span key={i} title={named(v.exe)} className="absolute inset-y-0 w-1.75 bg-danger" style={{ left: `${at(v.ts_ms)}%` }} />
                  ))}
                </span>
                <span className={`w-22 text-right ${count > 0 ? "font-extrabold text-danger" : "text-muted"}`}>
                  {count > 0 ? count : t(away ? "exam.away" : "exam.none")}
                </span>
              </li>
            );
          })}
        </ul>
        <p aria-hidden className="mt-4 flex flex-wrap gap-x-7 gap-y-2 text-sm text-muted">
          {key("h-1 w-5.5 bg-green", "exam.key_good")}
          {key("h-4 w-1.75 bg-danger", "exam.key_bad")}
          {key("h-3 w-5.5 border-[1.5px] border-dashed border-field", "exam.key_away")}
        </p>
      </div>
    </div>
  );
}
