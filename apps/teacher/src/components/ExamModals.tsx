import { Button, errorText, Modal, SelectField, t, TextField } from "@linor/ui-kit";
import { useCallback, useEffect, useId, useState } from "react";
import * as api from "../api";
import { useStore } from "../store";
import { clock } from "../text";
import { ConfirmModal } from "./ConfirmModal";
import { overInternet } from "./LessonParts";
import { NameModal } from "./NameModal";
import { SiteSets } from "./SiteSets";

const MAX_MINUTES = 480;
const DEFAULT_MINUTES = 45;
const MAX_NAME = 40;

const lines = (text: string) => text.split(/[\s,;]+/).filter((line) => line !== "");

function ListField({ label, hint, value, onChange }: {
  label: string;
  hint: string;
  value: string;
  onChange: (text: string) => void;
}) {
  const id = useId();
  return (
    <div>
      <label htmlFor={id} className="mb-1 block font-medium">{label}</label>
      <textarea
        id={id}
        rows={3}
        aria-describedby={`${id}-hint`}
        value={value}
        onChange={(e) => onChange(e.target.value)}
        className="w-full rounded-md border border-field bg-white px-2.5 py-1.5"
      />
      <p id={`${id}-hint`} className="text-xs text-muted">{hint}</p>
    </div>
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

  if (naming) {
    return (
      <NameModal
        title={t("template.save")}
        label={t("template.name")}
        max={MAX_NAME}
        onSave={(name) => void save(name)}
        onClose={() => setNaming(false)}
      />
    );
  }
  return (
    <Modal
      title={t("exam.title")}
      onClose={onClose}
      footer={
        <>
          <Button kind="secondary" onClick={onClose}>{t("common.cancel")}</Button>
          <Button kind="secondary" disabled={!ready} onClick={() => setNaming(true)}>{t("template.save")}</Button>
          <Button disabled={!ready || refused} onClick={() => onStart(exam)}>{t("exam.start")}</Button>
        </>
      }
    >
      <div className="flex flex-col gap-3">
        {refused && (
          <p role="alert" className="rounded-md bg-danger/10 p-3 text-danger">{errorText("exam_not_allowed")}</p>
        )}
        {overInternet(snapshot) && (
          <p role="note" className="rounded-md bg-warn/10 p-3 text-warn">{t("exam.need_template")}</p>
        )}
        {saved.length > 0 && (
          <SelectField
            label={t("template.title")}
            value={template}
            onChange={open}
            options={[
              { value: "", text: t("exam.new") },
              ...saved.map((x) => ({ value: x.template_id, text: x.name })),
            ]}
          />
        )}
        <div>
          <ListField label={t("exam.sites")} hint={t("exam.sites_hint")} value={allow} onChange={setAllow} />
          <SiteSets
            onAdd={(domains) => setAllow([...new Set([...lines(allow), ...domains])].join("\n"))}
          />
        </div>
        <ListField label={t("exam.apps")} hint={t("exam.apps_hint")} value={apps} onChange={setApps} />
        <ListField label={t("exam.block")} hint={t("exam.block_hint")} value={block} onChange={setBlock} />
        <TextField label={t("exam.minutes")} type="number" min={1} max={MAX_MINUTES} value={minutes} onChange={setMinutes} />
        <label className="flex items-center gap-2">
          <input type="checkbox" checked={mute} onChange={(e) => setMute(e.target.checked)} />
          {t("exam.mute")}
        </label>
      </div>
    </Modal>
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
          <Button kind="secondary" onClick={onClose}>{t("common.cancel")}</Button>
          <Button kind="secondary" onClick={() => onEnd(false)}>{t("exam.keep_rules", { time })}</Button>
          <Button kind="danger" onClick={() => onEnd(true)}>{t("exam.end_both")}</Button>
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
  if (asks !== undefined) {
    const action = asks === "end" ? "exam.end" : "exam.forget";
    return (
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
    );
  }
  return (
    <Modal
      title={over ? t("exam.finished") : t("exam.title")}
      onClose={onClose}
      footer={
        <>
          <Button kind="secondary" onClick={onClose}>{t("common.close")}</Button>
          {over ? (
            <Button kind="secondary" onClick={() => setAsks("forget")}>{t("exam.forget")}</Button>
          ) : (
            <Button kind="danger" onClick={() => setAsks("end")}>{t("exam.end")}</Button>
          )}
          <Button disabled={exam.count + exam.gaps.length === 0} onClick={() => void save()}>{t("exam.export")}</Button>
        </>
      }
    >
      <p className="mb-3">
        {exam.ended_ms === null
          ? t("exam.until", { time: clock(exam.ends_ms) })
          : t("exam.lasted", { minutes: Math.round((exam.ended_ms - exam.started_ms) / 60_000) })}
      </p>
      {exam.kept && (
        <p className="mb-3 rounded-md bg-warn/10 p-3 text-warn">{t("exam.kept", { time: clock(exam.ends_ms) })}</p>
      )}
      <h3 className="font-semibold">{t("exam.violations_count", { count: exam.count })}</h3>
      {exam.count > exam.violations.length && (
        <p className="text-xs text-muted">{t("exam.newest", { count: exam.violations.length })}</p>
      )}
      <ul aria-label={t("exam.violations")} className="mt-2 max-h-80 overflow-y-auto">
        {exam.violations.map((v, i) => (
          <li key={exam.count - i} className="border-b border-line py-1.5 last:border-0">
            <span className="flex justify-between gap-2">
              <span className="truncate font-medium">{v.name}</span>
              <span className="text-xs text-muted tabular-nums">{clock(v.ts_ms)}</span>
            </span>
            <span className="block break-words">
              {v.exe} <span className="text-muted">{v.title}</span>
            </span>
          </li>
        ))}
      </ul>
      {exam.gaps.length > 0 && (
        <>
          <h3 className="mt-4 font-semibold">{t("exam.gaps")}</h3>
          <p className="text-xs text-muted">{t("exam.gaps_note")}</p>
          <ul aria-label={t("exam.gaps")} className="mt-2 max-h-48 overflow-y-auto">
            {exam.gaps.map((gap) => (
              <li
                key={`${gap.agent_pk} ${gap.from_ms}`}
                className="flex justify-between gap-2 border-b border-line py-1.5 last:border-0"
              >
                <span className="truncate font-medium">{gap.name}</span>
                <span className="shrink-0 text-muted tabular-nums">
                  {clock(gap.from_ms)} – {gap.to_ms === null ? t("exam.gap_now") : clock(gap.to_ms)}
                </span>
              </li>
            ))}
          </ul>
        </>
      )}
    </Modal>
  );
}
