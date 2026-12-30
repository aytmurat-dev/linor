import { Button, errorText, Icon, IconButton, Modal, Note, Segments, t, type IconName } from "@linor/ui-kit";
import { useCallback, useEffect, useState, type ReactNode, type SyntheticEvent } from "react";
import * as api from "../api";
import { useNow } from "../now";
import { inUse, programFile, programName } from "../programs";
import { useStore } from "../store";
import { clock } from "../text";
import { Check } from "./Check";
import { ClassGrid, seatOrder, SeatTile } from "./ClassGrid";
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
function Programs({ label, offered, value, launchers, onChange }: {
  label: string;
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
      <div className="mb-3 flex flex-wrap gap-x-6.5 gap-y-3">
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
      <AddField label={label} placeholder={t("exam.app_hint")} value={text} onChange={setText} onAdd={add} />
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
  const [naming, setNaming] = useState(false);
  const [starting, setStarting] = useState(false);
  const exam: api.Exam = {
    allow: unique([...allow, ...lines(site)]),
    apps,
    block_exe: block,
    minutes: Number(minutes),
    mute,
  };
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
    setNaming(false);
    if (await run(async () => setTemplate(await api.examSave(name, exam)))) {
      setKept(form);
      notify(t("template.saved"));
      await load();
    }
  };
  const step = (by: number) => {
    // 47 goes to 45 or 50, not to 42 or 52.
    const next = by < 0 ? Math.ceil(exam.minutes / STEP) - 1 : Math.floor(exam.minutes / STEP) + 1;
    setMinutes(String(Math.min(MAX_MINUTES, Math.max(STEP, (next || 1) * STEP))));
  };
  const refused = snapshot.rights?.may_allowlist === false;
  const ready = Number.isInteger(exam.minutes) && exam.minutes >= 1 && exam.minutes <= MAX_MINUTES;
  const time = clock(now + exam.minutes * 60_000).slice(0, 5);

  const count = snapshot.pcs.filter((pc) => pc.connected && pc.in_lesson).length;
  const facts: [IconName, string][] = [
    ["clock", ready ? t("exam.sum_time", { minutes: exam.minutes, time }) : t("exam.minutes")],
    ["web", exam.allow.length === 0 ? t("exam.sum_no_sites") : t("exam.sum_sites", { count: exam.allow.length })],
    ["apps", t("exam.sum_apps", { count: exam.apps.length, blocked: exam.block_exe.length })],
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
            <Button kind="secondary" icon="run" className="min-h-13 text-lg" disabled={!ready || refused} onClick={() => setStarting(true)}>
              {t("exam.start")}
            </Button>
            <Button kind="on" className="border-white/45" disabled={!ready} onClick={() => setNaming(true)}>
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
      <Row title={t("exam.block")} help={t("exam.block_help")}>
        <Programs label={t("exam.block")} offered={MESSENGERS} value={block} launchers={launchers} onChange={setBlock} />
      </Row>
      <Row title={t("exam.sound")}>
        <Check label={t("exam.mute")} on={mute} onChange={setMute} />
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
      {leave !== undefined && <UnsavedModal onLeave={() => open(leave)} onClose={() => setLeave(undefined)} />}
      {naming && (
        <NameModal
          title={t("template.save")}
          label={t("template.name")}
          max={MAX_NAME}
          onSave={(name) => void save(name)}
          onClose={() => setNaming(false)}
        />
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
  /** The newest forbidden program of a computer. */
  const fault = (pc: api.PcInfo) =>
    exam.violations.find((v) => v.agent_pk === pc.agent_pk)?.exe ??
    (exam.wrong.includes(pc.agent_pk) ? inUse(pc)?.exe : undefined);
  const opened = (exe: string) => t("exam.opened", { name: programName(exe, launchers) });
  const works = pcs.filter((pc) => pc.in_lesson && pc.connected && fault(pc) === undefined).length;
  const action = asks === "end" ? "exam.end" : "exam.forget";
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
                  <span className="shrink-0 text-muted tabular-nums">{clock(v.ts_ms).slice(0, 5)}</span>
                  <span className="min-w-0 flex-1 leading-snug break-words">
                    <strong className="block">{v.name}</strong>
                    <span title={v.exe}>{opened(v.exe)}</span>
                    {v.title !== "" && <span className="block truncate text-[0.90625rem] text-muted" title={v.title}>{v.title}</span>}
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
                      {clock(gap.from_ms)} – {gap.to_ms === null ? t("exam.gap_now") : clock(gap.to_ms)}
                    </span>
                  </li>
                ))}
              </ul>
              <p className="mt-2 text-[0.90625rem] text-muted">{t("exam.gaps_note")}</p>
            </section>
          )}
          <div className="flex flex-col gap-2.5">
            {!over && (
              <Button kind="secondary" icon="plus" disabled={extending} onClick={() => void extend()}>
                {t("exam.extend", { minutes: EXTRA_MINUTES })}
              </Button>
            )}
            <Button
              kind={over ? "primary" : "secondary"}
              icon="collect"
              disabled={exam.count + exam.gaps.length === 0}
              onClick={() => void save()}
            >
              {t("exam.export")}
            </Button>
            {over ? (
              <Button kind="bare" icon="trash" className="text-danger" onClick={() => setAsks("forget")}>
                {t("exam.forget")}
              </Button>
            ) : (
              <Button kind="dangerLine" onClick={() => setAsks("end")}>{t("exam.end")}</Button>
            )}
          </div>
          {over && <p className="mt-auto text-[0.90625rem] text-muted">{t("exam.forget_help")}</p>}
        </>
      }
    >
      {exam.ended_ms === null ? (
        <>
          <h1 className="sr-only">{t("exam.title")}</h1>
          <div className="mt-1.5 mb-7 flex flex-wrap items-end gap-x-7 gap-y-3">
            <TimeLeft exam={exam} />
            <p className="text-lg leading-snug">
              <strong className="block">{t("exam.until", { time: clock(exam.ends_ms).slice(0, 5) })}</strong>
              <span className="text-muted">{t("exam.fair", { count: works })}</span>
            </p>
          </div>
          <ClassGrid label={t("nav.exam")}>
            {seatOrder(pcs).map((pc, i) => {
              const bad = fault(pc);
              const [tone, text] = bad !== undefined
                ? (["bad", opened(bad)] as const)
                : !pc.online
                  ? (["off", t("pc.offline")] as const)
                  : !pc.in_lesson
                    ? (["off", t("tile.outside")] as const)
                    : (["plain", t("exam.works")] as const);
              return <SeatTile key={pc.agent_pk} i={i} pc={pc} tone={tone} text={text} />;
            })}
          </ClassGrid>
        </>
      ) : (
        <>
          <p className="mt-1.5 text-muted">
            {t("exam.lasted", { minutes: Math.round((exam.ended_ms - exam.started_ms) / 60_000) })}
          </p>
          {exam.kept && <Note className="mt-5">{t("exam.kept", { time: clock(exam.ends_ms) })}</Note>}
          <Tracks exam={exam} />
        </>
      )}
      {asks !== undefined && (
        <ConfirmModal
          title={t(action)}
          action={t(action)}
          danger
          onConfirm={() => {
            setAsks(undefined);
            if (asks === "end") void act(api.examEnd);
            else void run(api.examClose);
          }}
          onClose={() => setAsks(undefined)}
        >
          <p>{t(`${action}_confirm`)}</p>
        </ConfirmModal>
      )}
    </Split>
  );
}

const two = (n: number) => String(n).padStart(2, "0");

/** The time of the exam in tall numbers. */
function TimeLeft({ exam }: { exam: api.ExamInfo }) {
  const left = Math.max(0, Math.ceil((exam.ends_ms - useNow()) / 1000));
  return (
    <span role="timer" className="font-tall text-9xl leading-[0.8] font-black tabular-nums">
      {`${two(Math.floor(left / 60))}:${two(left % 60)}`}
    </span>
  );
}

/** When each of those with a violation or a gap had it. The lists beside say the same in words. */
function Tracks({ exam }: { exam: api.ExamInfo }) {
  const names = [...new Set([...exam.violations, ...exam.gaps].map((x) => x.name))];
  if (names.length === 0) return null;
  const long = Math.max(1, exam.ends_ms - exam.started_ms);
  const at = (ms: number) => Math.min(100, Math.max(0, ((ms - exam.started_ms) / long) * 100));
  const end = at(exam.ended_ms ?? Date.now());
  return (
    <div aria-hidden className="mt-9">
      <p className="flex justify-between border-b-2 border-ink pb-1.5 pl-48 text-sm text-muted tabular-nums max-lg:pl-36">
        <span>{clock(exam.started_ms).slice(0, 5)}</span>
        <span>{clock(exam.ends_ms).slice(0, 5)}</span>
      </p>
      {names.map((name) => (
        <div key={name} className="flex min-h-10 items-center border-b border-line">
          <span className="w-48 shrink-0 truncate pr-4 font-bold max-lg:w-36">{name}</span>
          <span className="relative h-1 flex-1 bg-line">
            <span className="absolute inset-y-0 left-0 bg-green" style={{ width: `${end}%` }} />
            {exam.gaps
              .filter((gap) => gap.name === name)
              .map((gap) => (
                <span
                  key={gap.from_ms}
                  className="absolute -inset-y-1.5 border-[1.5px] border-dashed border-field bg-white"
                  style={{ left: `${at(gap.from_ms)}%`, width: `${Math.max(1, (gap.to_ms === null ? end : at(gap.to_ms)) - at(gap.from_ms))}%` }}
                />
              ))}
            {exam.violations
              .filter((v) => v.name === name)
              .map((v, i) => (
                <span key={i} className="absolute -inset-y-2 w-1.5 bg-danger" style={{ left: `${at(v.ts_ms)}%` }} />
              ))}
          </span>
        </div>
      ))}
    </div>
  );
}
