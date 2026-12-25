import { Button, Modal, SelectField, t, TextField } from "@linor/ui-kit";
import { useEffect, useState } from "react";
import * as api from "../api";
import { useStore } from "../store";
import { dateTime, letter, mark } from "../text";
import { BarList } from "./BarList";
import { ConfirmModal, UnsavedModal } from "./ConfirmModal";

const MAX_OPTIONS = 6;
const MAX_QUESTIONS = 100;

const blank = (): api.Question => ({ text: "", options: ["", ""], correct: null, duration_s: 60 });

function complete(q: api.Question): boolean {
  return (
    q.text.trim() !== "" &&
    q.options.every((o) => o.trim() !== "") &&
    Number.isInteger(q.duration_s) && q.duration_s >= 10 && q.duration_s <= 600
  );
}

function QuestionFields({ question, onChange }: {
  question: api.Question;
  onChange: (next: api.Question) => void;
}) {
  const { text, options, correct, duration_s } = question;
  const set = (over: Partial<api.Question>) => onChange({ ...question, ...over });
  const remove = (i: number) =>
    set({
      options: options.filter((_, k) => k !== i),
      correct: correct === null || correct === i ? null : correct > i ? correct - 1 : correct,
    });
  return (
    <>
      <TextField label={t("quiz.question")} maxLength={300} value={text} onChange={(v) => set({ text: v })} />
      <fieldset className="flex flex-col gap-2">
        <legend className="mb-1 font-medium">{t("quiz.options")}</legend>
        {options.map((option, i) => (
          <div key={i} className="flex items-center gap-2">
            <input
              type="checkbox"
              aria-label={t("quiz.is_correct", { option: letter(i) })}
              title={t("quiz.is_correct", { option: letter(i) })}
              checked={correct === i}
              onChange={(e) => set({ correct: e.target.checked ? i : null })}
            />
            <span aria-hidden className="w-4 font-medium">{letter(i)}</span>
            <input
              aria-label={t("quiz.option", { option: letter(i) })}
              maxLength={100}
              value={option}
              onChange={(e) => set({ options: options.map((o, k) => (k === i ? e.target.value : o)) })}
              className="min-w-0 flex-1 rounded-md border border-field bg-white px-2.5 py-1.5"
            />
            <Button
              kind="secondary"
              disabled={options.length <= 2}
              aria-label={t("quiz.remove_option", { option: letter(i) })}
              onClick={() => remove(i)}
            >
              ×
            </Button>
          </div>
        ))}
        <p className="text-xs text-muted">{t("quiz.correct_hint")}</p>
        {options.length < MAX_OPTIONS && (
          <Button kind="secondary" className="self-start" onClick={() => set({ options: [...options, ""] })}>
            {t("quiz.add_option")}
          </Button>
        )}
      </fieldset>
      <TextField
        label={t("quiz.duration")}
        type="number"
        min={10}
        max={600}
        value={Number.isNaN(duration_s) ? "" : String(duration_s)}
        onChange={(v) => set({ duration_s: v === "" ? Number.NaN : Number(v) })}
      />
    </>
  );
}

/** One question, or a prepared test with several of them (7.6.3, 7.6.4). */
export function QuizModal({ onStart, onClose }: { onStart: (quiz: api.Quiz) => void; onClose: () => void }) {
  const { run, notify } = useStore();
  const [files, setFiles] = useState<api.QuizFile[]>([]);
  /** The file that is open in the form. */
  const [name, setName] = useState("");
  const [title, setTitle] = useState("");
  const [questions, setQuestions] = useState([blank()]);
  const [at, setAt] = useState(0);
  const [past, setPast] = useState<api.PastQuiz[]>([]);
  /** The results of an earlier test are open. */
  const [shown, setShown] = useState<string>();
  /** The form as it was opened or saved. */
  const [kept, setKept] = useState(() => JSON.stringify({ title: "", questions: [blank()] }));
  /** Waits for the answer whether the changes may be lost. */
  const [leave, setLeave] = useState<{ go: () => void }>();

  useEffect(() => void run(async () => setFiles(await api.quizList())), [run]);
  useEffect(() => {
    if (shown === undefined) void run(async () => setPast(await api.quizPast()));
  }, [run, shown]);

  const open = (next: string) =>
    run(async () => {
      const quiz = next === "" ? { title: "", questions: [blank()] } : await api.quizLoad(next);
      setName(next);
      setTitle(quiz.title);
      setQuestions(quiz.questions);
      setKept(JSON.stringify({ title: quiz.title, questions: quiz.questions }));
      setAt(0);
    });
  const save = () =>
    run(async () => {
      setName(await api.quizSave(name === "" ? null : name, { title, questions }));
      setKept(JSON.stringify({ title, questions }));
      setFiles(await api.quizList());
      notify(t("quiz.saved"));
    });
  const add = () => {
    setQuestions([...questions, blank()]);
    setAt(questions.length);
  };
  const remove = () => {
    setQuestions(questions.filter((_, i) => i !== at));
    setAt(Math.max(0, at - 1));
  };
  const question = questions[at];
  const ready = questions.every(complete);
  const guarded = (go: () => void) => {
    if (JSON.stringify({ title, questions }) === kept) go();
    else setLeave({ go });
  };

  if (shown !== undefined) return <QuizResults runId={shown} onClose={() => setShown(undefined)} />;
  if (leave) return <UnsavedModal onLeave={leave.go} onClose={() => setLeave(undefined)} />;
  return (
    <Modal
      title={t("quiz.title")}
      onClose={() => guarded(onClose)}
      footer={
        <>
          <Button kind="secondary" onClick={() => guarded(onClose)}>
            {t("common.cancel")}
          </Button>
          <Button kind="secondary" disabled={!ready || title.trim() === ""} onClick={() => void save()}>
            {t("quiz.save")}
          </Button>
          <Button disabled={!ready} onClick={() => onStart({ title, questions })}>
            {t("quiz.start")}
          </Button>
        </>
      }
    >
      <div className="flex flex-col gap-3">
        <SelectField
          label={t("quiz.saved_tests")}
          value={name}
          onChange={(next) => guarded(() => {
            setLeave(undefined);
            void open(next);
          })}
          options={[
            { value: "", text: t("quiz.new") },
            ...files.map((f) => ({ value: f.name, text: `${f.title} (${f.count})` })),
          ]}
        />
        {past.length > 0 && (
          <SelectField
            label={t("quiz.past")}
            value=""
            onChange={setShown}
            options={[
              { value: "", text: t("quiz.past_choose") },
              ...past.map((p) => ({
                value: p.run_id,
                text: `${dateTime(p.started_ms).slice(0, 16)}, ${p.title === "" ? t("quiz.title") : p.title}`,
              })),
            ]}
          />
        )}
        <TextField label={t("quiz.name")} hint={t("quiz.name_hint")} maxLength={100} value={title} onChange={setTitle} />
        <div role="group" aria-label={t("quiz.questions")} className="flex flex-wrap items-center gap-1">
          {questions.map((q, i) => (
            <button
              key={i}
              type="button"
              aria-pressed={i === at}
              onClick={() => setAt(i)}
              className={`min-w-8 rounded border px-2 py-1 aria-pressed:border-accent aria-pressed:bg-accent/10 aria-pressed:font-medium ${complete(q) ? "border-line" : "border-warn"}`}
            >
              {i + 1}
            </button>
          ))}
          <Button kind="secondary" disabled={questions.length >= MAX_QUESTIONS} onClick={add}>
            {t("quiz.add_question")}
          </Button>
          <Button kind="secondary" disabled={questions.length === 1} onClick={remove}>
            {t("quiz.remove_question")}
          </Button>
        </div>
        {question && (
          <QuestionFields
            question={question}
            onChange={(next) => setQuestions(questions.map((q, i) => (i === at ? next : q)))}
          />
        )}
      </div>
    </Modal>
  );
}

function TimeLeft({ until }: { until: number }) {
  const [now, setNow] = useState(() => Date.now());
  useEffect(() => {
    const timer = setInterval(() => setNow(Date.now()), 500);
    return () => clearInterval(timer);
  }, []);
  return (
    <span role="timer" className="tabular-nums">
      {t("poll.left", { seconds: Math.max(0, Math.ceil((until - now) / 1000)) })}
    </span>
  );
}

/** Answers to the present question while they come. */
export function QuizProgress({ quiz, onClose }: { quiz: api.QuizInfo; onClose: () => void }) {
  const run = useStore((s) => s.run);
  const answers = Object.values(quiz.answers);
  const last = quiz.at + 1 >= quiz.count;
  /** The question that was passed over: a second click must not touch the next one. */
  const [passed, setPassed] = useState<number>();
  const [stopping, setStopping] = useState(false);
  if (stopping) {
    return (
      <ConfirmModal
        title={t("quiz.stop")}
        action={t("quiz.stop")}
        danger
        onConfirm={() => void run(api.quizStop)}
        onClose={() => setStopping(false)}
      >
        <p>{t("quiz.stop_confirm")}</p>
      </ConfirmModal>
    );
  }
  const next = () => {
    setPassed(quiz.at);
    void run(() => api.quizNext(quiz.at)).then((done) => {
      if (!done) setPassed(undefined);
    });
  };
  return (
    <Modal
      title={quiz.title === "" ? t("quiz.title") : quiz.title}
      onClose={onClose}
      footer={
        <>
          <Button kind="secondary" onClick={onClose}>
            {t("common.close")}
          </Button>
          <Button kind="danger" onClick={() => setStopping(true)}>
            {t("quiz.stop")}
          </Button>
          {!last && <Button disabled={passed === quiz.at} onClick={next}>{t("quiz.next")}</Button>}
        </>
      }
    >
      <p className="mb-2 flex justify-between text-muted">
        <span>{t("quiz.at", { at: quiz.at + 1, count: quiz.count })}</span>
        <TimeLeft until={quiz.ends_ms} />
      </p>
      <p className="mb-3 text-base font-medium break-words">{quiz.question.text}</p>
      <BarList
        title={t("quiz.answers")}
        unit={t("quiz.answered", { count: answers.length, total: quiz.sent })}
        rows={quiz.question.options.map((text, i) => ({
          name: `${letter(i)}) ${text}`,
          value: answers.filter((a) => a === i).length,
        }))}
      />
    </Modal>
  );
}

/** Students and questions at the end (7.6.4). `runId`: an earlier test; without it the present one. */
export function QuizResults({ runId = null, onClose }: { runId?: string | null; onClose: () => void }) {
  const { run, notify } = useStore();
  const [results, setResults] = useState<api.QuizResults>();
  const [deleting, setDeleting] = useState(false);
  useEffect(() => void run(async () => setResults(await api.quizResults(runId))), [run, runId]);
  const save = () =>
    run(async () => {
      const path = await api.chooseReportTarget(results?.title || t("quiz.file_name"));
      if (path === null) return;
      await api.quizExport(runId, path);
      notify(t("quiz.exported"));
    });
  const close = (action: () => Promise<void>) =>
    void run(async () => {
      await action();
      onClose();
    });
  // Without a right answer a score says nothing.
  const scored = results?.questions.some((q) => q.correct !== null) === true;
  if (deleting && runId !== null) {
    return (
      <ConfirmModal
        title={t("quiz.forget")}
        action={t("quiz.forget")}
        danger
        onConfirm={() => close(() => api.quizDelete(runId))}
        onClose={() => setDeleting(false)}
      >
        <p>{t("quiz.forget_confirm")}</p>
      </ConfirmModal>
    );
  }
  return (
    <Modal
      title={t("quiz.results")}
      onClose={onClose}
      footer={
        <>
          <Button kind="secondary" onClick={onClose}>
            {t("common.close")}
          </Button>
          {runId === null ? (
            <Button kind="secondary" onClick={() => close(api.quizClose)}>
              {t("quiz.another")}
            </Button>
          ) : (
            <Button kind="danger" onClick={() => setDeleting(true)}>
              {t("quiz.forget")}
            </Button>
          )}
          <Button disabled={!results} onClick={() => void save()}>
            {t("quiz.export")}
          </Button>
        </>
      }
    >
      {results?.questions.map((q, n) => (
        <BarList
          key={n}
          title={`${n + 1}. ${q.text}`}
          unit={`${n + 1}. ${q.text}`}
          rows={q.options.map((text, i) => ({
            name: `${letter(i)}) ${text}${q.correct === i ? " ✓" : ""}`,
            value: results.rows.filter((r) => r.answers[n] === i).length,
          }))}
        />
      ))}
      {results && (
        <div className="overflow-x-auto">
          <table className="w-full text-left">
            <thead>
              <tr>
                <th scope="col" className="py-1 pr-3">{t("quiz.student")}</th>
                <th scope="col" className="py-1 pr-3">{t("quiz.class")}</th>
                {results.questions.map((_, n) => (
                  <th key={n} scope="col" className="px-2 py-1 text-center">{n + 1}</th>
                ))}
                {scored && <th scope="col" className="py-1 pl-3 text-right">{t("quiz.score")}</th>}
              </tr>
            </thead>
            <tbody>
              {results.rows.map((row, r) => (
                <tr key={r} className="border-t border-line">
                  <th scope="row" className="py-1 pr-3 font-medium">{row.name}</th>
                  <td className="py-1 pr-3">{row.class}</td>
                  {row.answers.map((a, n) => (
                    <td key={n} className={`px-2 py-1 text-center ${answerColor(results.questions[n]?.correct ?? null, a)}`}>
                      {a === null ? "–" : letter(a) + mark(results.questions[n]?.correct ?? null, a)}
                    </td>
                  ))}
                  {scored && <td className="py-1 pl-3 text-right tabular-nums">{row.score}</td>}
                </tr>
              ))}
            </tbody>
          </table>
        </div>
      )}
    </Modal>
  );
}

function answerColor(correct: number | null, answer: number | null): string {
  if (correct === null || answer === null) return "";
  return answer === correct ? "font-medium text-ok" : "text-danger";
}
