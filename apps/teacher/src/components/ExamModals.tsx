import { Button, errorText, Icon, Modal, Note, SelectField, t, TextField, type IconName } from "@linor/ui-kit";
import { useCallback, useEffect, useId, useState, type ReactNode } from "react";
import * as api from "../api";
import { useNow } from "../now";
import { useStore } from "../store";
import { clock } from "../text";
import { Check } from "./Check";
import { ConfirmModal } from "./ConfirmModal";
import { overInternet } from "./LessonParts";
import { NameModal } from "./NameModal";
import { PageHead } from "./PageHead";
import { SiteSets } from "./SiteSets";

const MAX_MINUTES = 480;
const DEFAULT_MINUTES = 45;
/** One lesson, an hour and two lessons. */
const LENGTHS = [45, 60, 80];
const MAX_NAME = 40;

const lines = (text: string) => text.split(/[\s,;]+/).filter((line) => line !== "");

/** One thing to decide: its name at the left. */
function Row({ title, help, children }: { title: ReactNode; help?: ReactNode; children: ReactNode }) {
  return (
    <div className="grid gap-x-8 gap-y-3 border-t border-line py-5 lg:grid-cols-[11rem_minmax(0,1fr)]">
      <div>
        <div className="text-lg leading-tight font-extrabold">{title}</div>
        {help !== undefined && <p className="mt-1 text-xs text-muted">{help}</p>}
      </div>
      <div className="min-w-0">{children}</div>
    </div>
  );
}

function ListField({ label, hint, value, onChange, children }: {
  label: string;
  hint: string;
  value: string;
  onChange: (text: string) => void;
  children?: ReactNode;
}) {
  const id = useId();
  return (
    <Row title={<label htmlFor={id}>{label}</label>} help={<span id={`${id}-hint`}>{hint}</span>}>
      <textarea
        id={id}
        rows={3}
        aria-describedby={`${id}-hint`}
        value={value}
        onChange={(e) => onChange(e.target.value)}
        className="w-full rounded-md border-[1.5px] border-field bg-white px-3 py-2"
      />
      {children}
    </Row>
  );
}

/** The form of an exam (7.9.1). */
export function ExamModal({ snapshot, onStart, onClose }: {
  snapshot: api.RoomSnapshot;
  onStart: (exam: api.Exam) => void;
  onClose: () => void;
}) {
  const { run, notify } = useStore();
  const [saved, setSaved] = useState<api.ExamTemplate[]>([]);
  const [template, setTemplate] = useState("");
  const [allow, setAllow] = useState("");
  const [apps, setApps] = useState("");
  const [block, setBlock] = useState("");
  const [minutes, setMinutes] = useState(String(DEFAULT_MINUTES));
  const [mute, setMute] = useState(false);
  const [naming, setNaming] = useState(false);
  const now = useNow();

  const load = useCallback(() => run(async () => setSaved(await api.examSaved())), [run]);
  useEffect(() => void load(), [load]);

  const open = (id: string) => {
    setTemplate(id);
    const exam = saved.find((x) => x.template_id === id);
    setAllow(exam?.allow.join("\n") ?? "");
    setApps(exam?.apps.join("\n") ?? "");
    setBlock(exam?.block_exe.join("\n") ?? "");
    setMinutes(String(exam?.minutes ?? DEFAULT_MINUTES));
    setMute(exam?.mute ?? false);
  };
  const exam: api.Exam = {
    allow: lines(allow),
    apps: lines(apps),
    block_exe: lines(block),
    minutes: Number(minutes),
    mute,
  };
  const save = async (name: string) => {
    setNaming(false);
    if (await run(async () => setTemplate(await api.examSave(name, exam)))) {
      notify(t("template.saved"));
      await load();
    }
  };
  const refused = snapshot.rights?.may_allowlist === false;
  const ready = Number.isInteger(exam.minutes) && exam.minutes >= 1 && exam.minutes <= MAX_MINUTES;

  const count = snapshot.pcs.filter((pc) => pc.connected && pc.in_lesson).length;
  const facts: [IconName, string][] = [
    ["clock", ready ? t("exam.sum_time", { minutes: exam.minutes, time: clock(now + exam.minutes * 60_000).slice(0, 5) }) : t("exam.minutes")],
    ["web", exam.allow.length === 0 ? t("exam.sum_no_sites") : t("exam.sum_sites", { count: exam.allow.length })],
    ["apps", t("exam.sum_apps", { count: exam.apps.length, blocked: exam.block_exe.length })],
    ["room", t("exam.sum_pcs", { count })],
  ];
  return (
    <>
      <PageHead title={t("nav.exam")} help={t("exam.help")}>
        {saved.length > 0 && (
          <SelectField
            className="w-56"
            label={t("template.title")}
            value={template}
            onChange={open}
            options={[
              { value: "", text: t("exam.new") },
              ...saved.map((x) => ({ value: x.template_id, text: x.name })),
            ]}
          />
        )}
        <Button kind="secondary" disabled={!ready} onClick={() => setNaming(true)}>
          {t("template.save")}
        </Button>
      </PageHead>
      {refused && (
        <Note tone="red" role="alert" className="mb-6">
          {errorText("exam_not_allowed")}
        </Note>
      )}
      {overInternet(snapshot) && (
        <Note role="note" className="mb-6">
          {t("exam.need_template")}
        </Note>
      )}
      <div className="grid items-start gap-x-10 gap-y-8 xl:grid-cols-[minmax(0,1fr)_19rem]">
        <div className="min-w-0 border-b border-line">
          <Row title={t("exam.time")} help={t("exam.time_help")}>
            <div className="flex flex-wrap items-end gap-2">
              <TextField
                className="w-60"
                label={t("exam.minutes")}
                type="number"
                min={1}
                max={MAX_MINUTES}
                value={minutes}
                onChange={setMinutes}
              />
              {LENGTHS.map((n) => (
                <Button key={n} kind="secondary" aria-pressed={minutes === String(n)} className="aria-pressed:bg-sunk" onClick={() => setMinutes(String(n))}>
                  {n}
                </Button>
              ))}
            </div>
          </Row>
          <ListField label={t("exam.sites")} hint={t("exam.sites_hint")} value={allow} onChange={setAllow}>
            <SiteSets onAdd={(domains) => setAllow([...new Set([...lines(allow), ...domains])].join("\n"))} />
          </ListField>
          <ListField label={t("exam.apps")} hint={t("exam.apps_hint")} value={apps} onChange={setApps} />
          <ListField label={t("exam.block")} hint={t("exam.block_hint")} value={block} onChange={setBlock} />
          <Row title={t("exam.sound")}>
            <Check label={t("exam.mute")} on={mute} onChange={setMute} />
          </Row>
        </div>
        <section aria-label={t("exam.start")} className="dark rounded-lg bg-ink p-6 text-white">
          <h2 className="mb-4 text-xl leading-tight font-extrabold">{t("exam.sum_title")}</h2>
          <ul className="mb-5 space-y-3">
            {facts.map(([icon, text]) => (
              <li key={icon} className="flex gap-3">
                <Icon name={icon} />
                <span className="min-w-0">{text}</span>
              </li>
            ))}
          </ul>
          <Button kind="secondary" icon="run" className="w-full" disabled={!ready || refused} onClick={() => onStart(exam)}>
            {t("exam.start")}
          </Button>
          <Button kind="on" className="mt-2 w-full border-transparent" onClick={onClose}>
            {t("common.cancel")}
          </Button>
        </section>
      </div>
      {naming && (
        <NameModal
          title={t("template.save")}
          label={t("template.name")}
          max={MAX_NAME}
          onSave={(name) => void save(name)}
          onClose={() => setNaming(false)}
        />
      )}
    </>
  );
}

/** The lesson ends during an exam (H02-02). */
export function EndExamModal({ title, exam, onEnd, onClose }: {
  title: string;
  exam: api.ExamInfo;
  /** `both`: the rules on the computers end too. */
  onEnd: (both: boolean) => void;
  onClose: () => void;
}) {
  const time = clock(exam.ends_ms);
  return (
    <Modal
      title={title}
      onClose={onClose}
      footer={
        <>
          <Button kind="danger" onClick={() => onEnd(true)}>{t("exam.end_both")}</Button>
          <Button kind="secondary" onClick={() => onEnd(false)}>{t("exam.keep_rules", { time })}</Button>
          <Button kind="bare" onClick={onClose}>{t("common.cancel")}</Button>
        </>
      }
    >
      <p>{t("exam.end_question", { time })}</p>
    </Modal>
  );
}

/** The violations, also when the exam is over (7.9.5, 7.9.6). */
export function ExamResults({ exam, onEnd, onClose }: {
  exam: api.ExamInfo;
  onEnd: () => void;
  onClose: () => void;
}) {
  const { run, notify } = useStore();
  /** A question before something that cannot be taken back. */
  const [asks, setAsks] = useState<"end" | "forget">();
  const over = exam.ended_ms !== null;
  const save = () =>
    run(async () => {
      const path = await api.chooseReportTarget(t("exam.file_name"));
      if (path === null) return;
      await api.examExport(path);
      notify(t("exam.exported"));
    });
  const forget = () =>
    run(async () => {
      await api.examClose();
      onClose();
    });
  const action = asks === "end" ? "exam.end" : "exam.forget";
  return (
    <div className="flex min-h-full items-stretch gap-10 max-lg:flex-col">
      <section className="flex min-w-0 flex-1 flex-col">
        <h1 className="text-[2rem] leading-tight font-extrabold tracking-tight">
          {over ? t("exam.finished") : t("exam.title")}
        </h1>
        <p className="mt-1.5 text-muted">
          {exam.ended_ms === null
            ? t("exam.until", { time: clock(exam.ends_ms) })
            : t("exam.lasted", { minutes: Math.round((exam.ended_ms - exam.started_ms) / 60_000) })}
        </p>
        {!over && <TimeLeft exam={exam} />}
        {exam.kept && <Note className="mt-5">{t("exam.kept", { time: clock(exam.ends_ms) })}</Note>}
        <Tracks exam={exam} />
        <div className="mt-8 flex flex-wrap gap-2">
          <Button icon="collect" disabled={exam.count + exam.gaps.length === 0} onClick={() => void save()}>
            {t("exam.export")}
          </Button>
          {over ? (
            <Button kind="bare" icon="trash" className="text-danger" onClick={() => setAsks("forget")}>
              {t("exam.forget")}
            </Button>
          ) : (
            <Button kind="dangerLine" onClick={() => setAsks("end")}>{t("exam.end")}</Button>
          )}
          <Button kind="bare" onClick={onClose}>{t("common.close")}</Button>
        </div>
      </section>
      <aside aria-label={t("exam.violations")} className="w-80 shrink-0 rounded-lg bg-ground p-5 max-lg:w-auto">
        <h2 className="text-lg font-extrabold">{t("exam.violations_count", { count: exam.count })}</h2>
        {exam.count > exam.violations.length && (
          <p className="text-xs text-muted">{t("exam.newest", { count: exam.violations.length })}</p>
        )}
        <ul aria-label={t("exam.violations")} className="mt-2 max-h-96 overflow-y-auto">
          {exam.violations.map((v, i) => (
            <li key={exam.count - i} className="animate-in border-b border-line py-2.5 last:border-0">
              <span className="flex justify-between gap-2">
                <span className="truncate font-bold">{v.name}</span>
                <span className="text-sm text-muted tabular-nums">{clock(v.ts_ms)}</span>
              </span>
              <span className="block break-words">
                <span className="font-semibold text-danger">{v.exe}</span> <span className="text-muted">{v.title}</span>
              </span>
            </li>
          ))}
        </ul>
        {exam.gaps.length > 0 && (
          <>
            <h2 className="mt-6 text-lg font-extrabold">{t("exam.gaps")}</h2>
            <ul aria-label={t("exam.gaps")} className="mt-1 max-h-48 overflow-y-auto">
              {exam.gaps.map((gap) => (
                <li key={`${gap.agent_pk} ${gap.from_ms}`} className="flex justify-between gap-2 border-b border-line py-2 last:border-0">
                  <span className="truncate font-bold">{gap.name}</span>
                  <span className="shrink-0 text-sm text-muted tabular-nums">
                    {clock(gap.from_ms)} – {gap.to_ms === null ? t("exam.gap_now") : clock(gap.to_ms)}
                  </span>
                </li>
              ))}
            </ul>
            <p className="mt-2 text-xs text-muted">{t("exam.gaps_note")}</p>
          </>
        )}
      </aside>
      {asks !== undefined && (
        <ConfirmModal
          title={t(action)}
          action={t(action)}
          danger
          onConfirm={() => {
            setAsks(undefined);
            if (asks === "end") onEnd();
            else void forget();
          }}
          onClose={() => setAsks(undefined)}
        >
          <p>{t(`${action}_confirm`)}</p>
        </ConfirmModal>
      )}
    </div>
  );
}

const two = (n: number) => String(n).padStart(2, "0");
const TICKS = 48;

/** The time of the exam in tall numbers, and how much of it has gone. */
function TimeLeft({ exam }: { exam: api.ExamInfo }) {
  const left = Math.max(0, Math.ceil((exam.ends_ms - useNow()) / 1000));
  const part = (left * 1000) / Math.max(1, exam.ends_ms - exam.started_ms);
  return (
    <div role="timer" className="mt-6 flex flex-wrap items-end gap-x-6 gap-y-3">
      <span className="font-tall text-8xl leading-none font-extrabold tabular-nums">
        {`${two(Math.floor(left / 60))}:${two(left % 60)}`}
      </span>
      <span aria-hidden className="flex h-14 min-w-60 flex-1 items-end gap-0.75">
        {Array.from({ length: TICKS }, (_, i) => (
          <span key={i} className={`flex-1 ${i < TICKS * (1 - part) ? "h-2 bg-line" : "h-full bg-ink"}`} />
        ))}
      </span>
    </div>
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
