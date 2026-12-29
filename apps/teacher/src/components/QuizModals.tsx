import { Button, Icon, IconButton, SelectField, t, TextField } from "@linor/ui-kit";
import { useEffect, useState } from "react";
import * as api from "../api";
import { useNow } from "../now";
import { useStore } from "../store";
import { dateTime, letter, mark } from "../text";
import { ConfirmModal, UnsavedModal } from "./ConfirmModal";
import { PageHead } from "./PageHead";
import { TD, TH } from "./table";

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
        <legend className="mb-1.5 text-[0.9375rem] font-semibold">{t("quiz.options")}</legend>
        {options.map((option, i) => (
          <div key={i} className="flex items-center gap-2">
            <span
              aria-hidden
              className={`flex size-11 shrink-0 items-center justify-center rounded-md font-tall text-2xl font-extrabold ${correct === i ? "bg-green text-white" : "bg-sunk"}`}
            >
              {letter(i)}
            </span>
            <input
              aria-label={t("quiz.option", { option: letter(i) })}
              maxLength={100}
              value={option}
              onChange={(e) => set({ options: options.map((o, k) => (k === i ? e.target.value : o)) })}
              className="h-11 min-w-0 flex-1 rounded-md border-[1.5px] border-field bg-white px-3"
            />
            <label className="flex items-center gap-2 text-sm">
              <input
                type="checkbox"
                aria-label={t("quiz.is_correct", { option: letter(i) })}
                checked={correct === i}
                onChange={(e) => set({ correct: e.target.checked ? i : null })}
              />
              <span aria-hidden className="max-lg:hidden">{t("quiz.right")}</span>
            </label>
            <IconButton
              icon="x"
              label={t("quiz.remove_option", { option: letter(i) })}
              disabled={options.length <= 2}
              onClick={() => remove(i)}
            />
          </div>
        ))}
        <p className="text-xs text-muted">{t("quiz.correct_hint")}</p>
        {options.length < MAX_OPTIONS && (
          <Button kind="secondary" small icon="plus" className="self-start" onClick={() => set({ options: [...options, ""] })}>
            {t("quiz.add_option")}
          </Button>
        )}
      </fieldset>
      <TextField
        className="w-52"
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
  return (
    <>
      <PageHead title={t("quiz.title")} help={t("quiz.help")}>
        <SelectField
          className="w-52"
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
            className="w-52"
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
      </PageHead>
      <div className="grid items-start gap-x-8 gap-y-6 lg:grid-cols-[13rem_minmax(0,1fr)] xl:grid-cols-[14rem_minmax(0,1fr)_16.5rem]">
        <div>
          <TextField label={t("quiz.name")} hint={t("quiz.name_hint")} maxLength={100} value={title} onChange={setTitle} />
          <ol aria-label={t("quiz.questions")} className="mt-5">
            {questions.map((q, i) => (
              <li key={i} className="border-b border-line">
                <button
                  type="button"
                  aria-pressed={i === at}
                  onClick={() => setAt(i)}
                  className="flex min-h-12 w-full items-start gap-3 px-3 py-2.5 text-left leading-snug font-semibold hover:bg-ground aria-pressed:bg-pink aria-pressed:text-white"
                >
                  <span className="font-tall text-2xl leading-none font-extrabold">{i + 1}</span>
                  <span className="line-clamp-2 min-w-0 break-words">
                    {q.text}
                    {!complete(q) && <span className="block font-normal opacity-80">{t("quiz.incomplete")}</span>}
                  </span>
                </button>
              </li>
            ))}
          </ol>
          <Button kind="secondary" small icon="plus" className="mt-3" disabled={questions.length >= MAX_QUESTIONS} onClick={add}>
            {t("quiz.add_question")}
          </Button>
        </div>
        {question && (
          <section aria-label={t("quiz.at", { at: at + 1, count: questions.length })} className="flex min-w-0 flex-col gap-5">
            <QuestionFields
              question={question}
              onChange={(next) => setQuestions(questions.map((q, i) => (i === at ? next : q)))}
            />
            <Button kind="bare" small icon="trash" className="self-start" disabled={questions.length === 1} onClick={remove}>
              {t("quiz.remove_question")}
            </Button>
          </section>
        )}
        <div className="flex flex-col gap-2 max-xl:lg:col-start-2">
          {question && <Preview question={question} />}
          <Button icon="run" className="min-h-13" disabled={!ready} onClick={() => onStart({ title, questions })}>
            {t("quiz.start")}
          </Button>
          <Button kind="secondary" disabled={!ready || title.trim() === ""} onClick={() => void save()}>
            {t("quiz.save")}
          </Button>
          <Button kind="bare" onClick={() => guarded(onClose)}>
            {t("common.cancel")}
          </Button>
        </div>
      </div>
      {leave && <UnsavedModal onLeave={leave.go} onClose={() => setLeave(undefined)} />}
    </>
  );
}

/** What the student will see. */
function Preview({ question }: { question: api.Question }) {
  return (
    <div aria-hidden className="mb-2 rounded-lg bg-sunk p-4 max-xl:hidden">
      <p className="mb-2.5 text-sm font-semibold">{t("quiz.preview")}</p>
      <div className="bg-white shadow-pop">
        <p className="min-h-14 bg-pink px-4 py-3 leading-snug font-extrabold break-words text-white">{question.text}</p>
        <div className="flex flex-col gap-1.5 p-3">
          {question.options.map((option, i) => (
            <span key={i} className="flex min-h-9 items-center gap-2.5 rounded-md border-[1.5px] border-field px-2.5 text-sm">
              <strong>{letter(i)}</strong>
              <span className="min-w-0 truncate">{option}</span>
            </span>
          ))}
        </div>
      </div>
    </div>
  );
}

/** How many chose what. A row grows with its answers; the right one is green when it is known. */
function Bars({ question, answers, big = false }: {
  question: api.Question;
  answers: (number | null | undefined)[];
  big?: boolean;
}) {
  const given = answers.filter((a) => a !== null && a !== undefined).length;
  return (
    <ul className={`flex flex-col ${big ? "gap-3" : "gap-1.5"}`}>
      {question.options.map((text, i) => {
        const count = answers.filter((a) => a === i).length;
        const right = question.correct === i;
        const color = question.correct === null ? "bg-link/25" : right ? "bg-green/30" : "bg-pink/25";
        return (
          <li key={i} className="flex items-center gap-3">
            <span className={`shrink-0 text-center font-tall leading-none font-extrabold ${big ? "w-9 text-4xl" : "w-5 text-xl"}`}>
              {letter(i)}
            </span>
            <span className={`relative flex min-w-0 flex-1 items-center overflow-hidden rounded-sm bg-ground px-3 ${big ? "min-h-14" : "min-h-8 text-sm"}`}>
              <span
                aria-hidden
                className={`absolute inset-y-0 left-0 w-full origin-left transition-transform duration-500 ${color}`}
                style={{ transform: `scaleX(${given === 0 ? 0 : count / given})` }}
              />
              <span className="relative min-w-0 font-semibold break-words">
                {text}
                {right && <span className="ml-2 font-bold text-ok">{`✓ ${t("quiz.right")}`}</span>}
              </span>
            </span>
            <strong className={`shrink-0 text-right font-tall leading-none tabular-nums ${big ? "w-10 text-4xl" : "w-6 text-xl"}`}>
              {count}
            </strong>
          </li>
        );
      })}
    </ul>
  );
}

const TICKS = 30;

function TimeLeft({ until, total }: { until: number; total: number }) {
  const left = Math.max(0, Math.ceil((until - useNow()) / 1000));
  return (
    <div role="timer" aria-label={t("poll.left", { seconds: left })}>
      <p aria-hidden className="flex items-baseline gap-2.5">
        <span className="font-tall text-8xl leading-none font-extrabold tabular-nums">{left}</span>
        {t("quiz.seconds_left")}
      </p>
      <span aria-hidden className="mt-3 flex h-7 gap-0.75">
        {Array.from({ length: TICKS }, (_, i) => (
          <span key={i} className={`flex-1 ${i < (left / total) * TICKS ? "bg-pink" : "bg-line"}`} />
        ))}
      </span>
    </div>
  );
}

/** Answers to the present question while they come. */
export function QuizProgress({ quiz, onClose }: { quiz: api.QuizInfo; onClose: () => void }) {
  const { run, snapshot } = useStore();
  const answers = Object.values(quiz.answers);
  const silent = (snapshot?.pcs ?? []).filter((pc) => pc.connected && pc.in_lesson && quiz.answers[pc.agent_pk] === undefined);
  const last = quiz.at + 1 >= quiz.count;
  /** The question that was passed over: a second click must not touch the next one. */
  const [passed, setPassed] = useState<number>();
  const [stopping, setStopping] = useState(false);
  const next = () => {
    setPassed(quiz.at);
    void run(() => api.quizNext(quiz.at)).then((done) => {
      if (!done) setPassed(undefined);
    });
  };
  return (
    <div className="flex min-h-full items-stretch gap-8 max-lg:flex-col">
      <section className="flex min-w-0 flex-1 flex-col">
        <p className="mb-2 font-semibold text-pink">{t("quiz.at", { at: quiz.at + 1, count: quiz.count })}</p>
        <h1 className="mb-7 text-4xl leading-tight font-extrabold tracking-tight break-words">{quiz.question.text}</h1>
        <Bars question={quiz.question} answers={answers} big />
        <div className="mt-auto flex flex-wrap gap-2 pt-10">
          {!last && (
            <Button disabled={passed === quiz.at} onClick={next}>
              {t("quiz.next")}
              <Icon name="right" />
            </Button>
          )}
          <Button kind={last ? "primary" : "secondary"} onClick={() => setStopping(true)}>
            {t("quiz.stop")}
          </Button>
          <Button kind="bare" onClick={onClose}>
            {t("common.close")}
          </Button>
        </div>
      </section>
      <aside aria-label={t("quiz.answers")} className="flex w-64 shrink-0 flex-col gap-6 rounded-lg bg-ground p-5 max-lg:w-auto">
        <TimeLeft until={quiz.ends_ms} total={quiz.question.duration_s} />
        <div>
          <h2 role="status" className="text-lg font-extrabold">
            {t("quiz.answered", { count: answers.length, total: quiz.sent })}
          </h2>
          {/* With fewer computers in the test it is not known who is meant. */}
          {silent.length > 0 && silent.length + answers.length === quiz.sent && (
            <>
              <p className="mt-1 mb-2 text-sm text-muted">{t("quiz.silent")}</p>
              <ul className="space-y-1.5 text-[0.9375rem] leading-tight font-semibold">
                {silent.map((pc) => (
                  <li key={pc.agent_pk}>{pc.student?.name ?? pc.pc_name}</li>
                ))}
              </ul>
            </>
          )}
        </div>
      </aside>
      {stopping && (
        <ConfirmModal
          title={t("quiz.stop")}
          action={t("quiz.stop")}
          danger
          onConfirm={() => void run(api.quizStop)}
          onClose={() => setStopping(false)}
        >
          <p>{t("quiz.stop_confirm")}</p>
        </ConfirmModal>
      )}
    </div>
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
  return (
    <>
      <PageHead title={results?.title || t("quiz.results")} help={results?.title ? t("quiz.results") : undefined}>
        <Button icon="collect" disabled={!results} onClick={() => void save()}>
          {t("quiz.export")}
        </Button>
      </PageHead>
      <div className="mb-9 grid gap-x-10 gap-y-7 lg:grid-cols-2 2xl:grid-cols-3">
        {results?.questions.map((q, n) => (
          <section key={n} aria-label={`${n + 1}. ${q.text}`} className="min-w-0">
            <h2 className="mb-2.5 leading-snug font-extrabold break-words">{`${n + 1}. ${q.text}`}</h2>
            <Bars question={q} answers={results.rows.map((r) => r.answers[n])} />
          </section>
        ))}
      </div>
      {results && (
        <div className="overflow-x-auto">
          <table className="w-full">
            <thead>
              <tr>
                <th scope="col" className={TH}>{t("quiz.student")}</th>
                <th scope="col" className={TH}>{t("quiz.class")}</th>
                {results.questions.map((_, n) => (
                  <th key={n} scope="col" className={`${TH} text-center`}>{n + 1}</th>
                ))}
                {scored && <th scope="col" className={`${TH} text-right`}>{t("quiz.score")}</th>}
              </tr>
            </thead>
            <tbody>
              {results.rows.map((row, r) => (
                <tr key={r}>
                  <th scope="row" className={`${TD} text-left font-bold`}>{row.name}</th>
                  <td className={TD}>{row.class}</td>
                  {row.answers.map((a, n) => (
                    <td key={n} className={`${TD} text-center ${answerColor(results.questions[n]?.correct ?? null, a)}`}>
                      {a === null ? "–" : letter(a) + mark(results.questions[n]?.correct ?? null, a)}
                    </td>
                  ))}
                  {scored && <td className={`${TD} text-right font-bold`}>{row.score}</td>}
                </tr>
              ))}
            </tbody>
          </table>
        </div>
      )}
      <div className="mt-6 flex flex-wrap gap-2">
        {runId === null && (
          <Button kind="secondary" icon="plus" onClick={() => void run(api.quizClose)}>
            {t("quiz.another")}
          </Button>
        )}
        <Button kind={runId === null ? "bare" : "secondary"} onClick={onClose}>
          {t("common.close")}
        </Button>
        {runId !== null && (
          <Button kind="bare" icon="trash" className="text-danger" onClick={() => setDeleting(true)}>
            {t("quiz.forget")}
          </Button>
        )}
      </div>
      {deleting && runId !== null && (
        <ConfirmModal
          title={t("quiz.forget")}
          action={t("quiz.forget")}
          danger
          onConfirm={() => close(() => api.quizDelete(runId))}
          onClose={() => setDeleting(false)}
        >
          <p>{t("quiz.forget_confirm")}</p>
        </ConfirmModal>
      )}
    </>
  );
}

function answerColor(correct: number | null, answer: number | null): string {
  if (correct === null || answer === null) return "";
  return answer === correct ? "font-bold text-ok" : "text-danger";
}
