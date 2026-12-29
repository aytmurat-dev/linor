import { Button, Desks, Icon, ModalPlace, t, type IconName, type TextKey } from "@linor/ui-kit";
import { useState } from "react";
import * as api from "../api";
import { micStart, micStop, useLevel } from "../mic";
import { examRuns, lockScreens, reportResults, useStore } from "../store";
import { clock, mbps } from "../text";
import { DemoModal, LockModal } from "./ActionModals";

type State = "free" | "lock" | "show" | "quiz" | "exam";

/** Ground of the band, its text, and the chosen one of the three buttons. */
const LOOK: Record<State, { ground: string; text: string; on: string }> = {
  free: { ground: "bg-sunk", text: "text-ink", on: "bg-ink text-white" },
  lock: { ground: "bg-sun", text: "text-ink", on: "bg-ink text-sun" },
  show: { ground: "bg-link", text: "dark text-white", on: "bg-white text-link" },
  quiz: { ground: "bg-pink", text: "dark text-white", on: "bg-white text-pink" },
  exam: { ground: "bg-ink", text: "dark text-white", on: "bg-white text-ink" },
};
const COLUMNS = 24;

/** What holds for the whole room now; it comes from the computers, not from the buttons. */
export function bandState(snapshot: api.RoomSnapshot): State {
  const pcs = snapshot.pcs.filter((pc) => pc.in_lesson && pc.connected);
  if (snapshot.demo) return "show";
  if (pcs.length > 0 && pcs.every((pc) => pc.locked)) return "lock";
  if (examRuns(snapshot)) return "exam";
  return snapshot.quiz?.running ? "quiz" : "free";
}

function MicLevel() {
  const level = useLevel((s) => s.level);
  return (
    <span aria-hidden className="flex h-4.5 items-end gap-0.5">
      {[0.6, 1, 0.75, 0.45].map((part) => (
        <span
          key={part}
          className="w-0.75 bg-current transition-[height] duration-100"
          style={{ height: `${20 + 80 * part * Math.min(1, level * 2)}%` }}
        />
      ))}
    </span>
  );
}

function Link({ text, onClick }: { text: string; onClick: () => void }) {
  return (
    <button type="button" onClick={onClick} className="ml-1 rounded-sm px-1 font-bold underline underline-offset-3">
      {text}
    </button>
  );
}

/** The state of the room and how to change it. It is on every page: the pages do not stop it (V10S-06). */
export function Band() {
  const { snapshot, selection, lockText, run, notify, openPage, page } = useStore();
  const [asks, setAsks] = useState<"show" | "text">();
  if (!snapshot || snapshot.lesson?.mine !== true) return null;
  const { demo, quiz, exam, pcs, audio } = snapshot;
  // Those who set the program up need it only while the class sees or hears something.
  if ((page === "admin" || page === "settings") && !demo && !audio) return null;

  const state = bandState(snapshot);
  const look = LOOK[state];
  const rest = state !== "lock" && state !== "show";
  const locked = pcs.filter((pc) => pc.locked).length;
  const online = pcs.filter((pc) => pc.online).length;
  const close = () => setAsks(undefined);
  const act = async (action: () => Promise<api.ActionResult[]>) => {
    if (await run(async () => reportResults(await action(), (pk) => pcs.find((pc) => pc.agent_pk === pk)?.pc_name ?? pk)))
      close();
  };
  const free = () =>
    act(async () => {
      if (demo) await api.demoStop();
      return locked > 0 ? api.lockSet("all", { on: false, text: "" }) : [];
    });
  const lock = () =>
    act(async () => {
      if (demo) await api.demoStop();
      return lockScreens("all");
    });

  const button = (on: boolean, icon: IconName, text: TextKey, onClick: () => void, more = {}) => (
    <button
      type="button"
      aria-pressed={on}
      onClick={onClick}
      className={`flex min-h-11.5 items-center gap-2.5 rounded-lg px-4 text-[1.0625rem] font-extrabold transition-colors max-xl:px-3 max-lg:min-h-10 max-lg:text-base ${on ? look.on : "hover:bg-current/10"}`}
      {...more}
    >
      <Icon name={icon} />
      {t(text)}
    </button>
  );
  return (
    <section aria-label={t("band.label")} className={`relative z-10 shrink-0 ${look.text}`}>
      {/* The new colour comes down column by column, the old one stays under it. */}
      <div aria-hidden key={state} className="absolute inset-0 flex overflow-hidden bg-sunk">
        {Array.from({ length: COLUMNS }, (_, i) => (
          <span
            key={i}
            className={`-mr-px flex-1 origin-top ${look.ground}`}
            style={{ animation: `drop .42s cubic-bezier(.16,1,.3,1) ${i * 11}ms backwards` }}
          />
        ))}
      </div>
      <div className="relative flex min-h-19 flex-wrap items-center gap-x-5 gap-y-2 px-6 py-2.5 max-lg:px-4">
        <div
          role="group"
          aria-label={t("band.label")}
          className={`relative flex flex-wrap gap-0.5 rounded-md p-0.75 ${look.text.startsWith("dark") ? "bg-white/18" : "bg-ink/10"}`}
        >
          {button(rest, "cursor", "band.free", () => void free())}
          {button(state === "lock", "lock", "band.lock", () => state !== "lock" && void lock())}
          {button(state === "show", "show", "band.show", () => !demo && setAsks(asks === "show" ? undefined : "show"), {
            "aria-expanded": asks === "show",
          })}
          {asks && (
            <div className="absolute top-full left-0 z-30 mt-3">
              <ModalPlace value="beside">
                {asks === "show" ? (
                  <DemoModal
                    selected={selection.length}
                    onStart={(all, mode) => void act(() => api.demoStart(all ? "all" : selection, mode))}
                    onClose={close}
                  />
                ) : (
                  <LockModal
                    text={lockText}
                    onSend={(text) => {
                      useStore.setState({ lockText: text });
                      void act(() => lockScreens("all"));
                    }}
                    onClose={close}
                  />
                )}
              </ModalPlace>
            </div>
          )}
        </div>
        <p role="status" className="min-w-0 flex-1 basis-60 text-[1.0625rem] max-lg:basis-44 max-lg:text-base leading-tight font-semibold">
          {state === "free" && (locked > 0 ? t("temp.locked", { count: locked }) : t("band.free_text"))}
          {state === "lock" && (
            <>
              {lockText === null ? t("band.locked") : t("band.lock_text", { text: lockText })}
              <Link text={t("band.change")} onClick={() => setAsks(asks === "text" ? undefined : "text")} />
            </>
          )}
          {demo && (
            <>
              {t("demo.running", { shown: demo.shown, total: demo.targets })}
              <span className="block text-sm font-normal tabular-nums">
                {t("demo.speed", { level: demo.level, speed: mbps(demo.kbps) })}
              </span>
            </>
          )}
          {state === "quiz" && quiz && (
            <>
              {t("quiz.at", { at: quiz.at + 1, count: quiz.count })}.{" "}
              {quiz.waiting
                ? t("quiz.waiting")
                : t("quiz.answered", { count: Object.keys(quiz.answers).length, total: quiz.sent })}
              {page !== "quiz" && <Link text={t("quiz.show")} onClick={() => openPage("quiz")} />}
            </>
          )}
          {state === "exam" && exam && (
            <>
              {t("exam.until", { time: clock(exam.ends_ms) })} {t("exam.violations_count", { count: exam.count })}
              {page !== "exam" && <Link text={t("exam.show")} onClick={() => openPage("exam")} />}
            </>
          )}
        </p>
        <Button
          kind="on"
          icon="mic"
          aria-pressed={audio}
          title={t(audio ? "audio.stop" : "audio.button")}
          className={audio ? look.on : ""}
          onClick={() => void run(audio ? micStop : () => micStart(() => notify(t("audio.lost"), "error")))}
        >
          {t(audio ? "audio.on" : "audio.button")}
          {audio && <MicLevel />}
        </Button>
        <span className="flex items-center gap-2.5 font-bold tabular-nums max-lg:hidden">
          <Desks on={pcs.map((pc) => pc.online)} columns={Math.max(6, Math.ceil(pcs.length / 3))} label={t("room.count", { online, total: pcs.length })} />
          <span aria-hidden>
            {online} / {pcs.length}
          </span>
        </span>
      </div>
    </section>
  );
}
