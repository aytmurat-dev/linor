import { Desks, Icon, IconButton, t, type IconName, type TextKey } from "@linor/ui-kit";
import { useState, type ReactNode } from "react";
import * as api from "../api";
import { micStop, useLevel } from "../mic";
import { useNow } from "../now";
import { examRuns, lockScreens, reportResults, useStore, type Page } from "../store";
import { mbps, minutesLeft } from "../text";
import { NameModal } from "./NameModal";

type State = "free" | "lock" | "show" | "quiz" | "exam";

/** Ground of the band, its text, and the section that is open. */
const LOOK: Record<State, { ground: string; text: string; on: string }> = {
  free: { ground: "bg-sunk", text: "text-ink", on: "bg-ink text-white" },
  lock: { ground: "bg-sun", text: "text-ink", on: "bg-ink text-sun" },
  show: { ground: "bg-link", text: "dark text-white", on: "bg-white text-link" },
  quiz: { ground: "bg-pink", text: "dark text-white", on: "bg-white text-pink" },
  exam: { ground: "bg-ink", text: "dark text-white", on: "bg-white text-ink" },
};
const COLUMNS = 24;
const MAX_LOCK_TEXT = 200;
const BUTTON =
  "inline-flex min-h-9 items-center gap-2 rounded-md border-[1.5px] border-current px-3 text-[0.9375rem] font-bold whitespace-nowrap hover:bg-current/10";

/** The new colour comes down column by column, the old one stays under it. Give it a `key`. */
export const Ground = ({ colour }: { colour: string }) => (
  <div aria-hidden className="absolute inset-0 flex overflow-hidden bg-sunk">
    {Array.from({ length: COLUMNS }, (_, i) => (
      <span
        key={i}
        className={`-mr-px flex-1 origin-top ${colour}`}
        style={{ animation: `drop .42s cubic-bezier(.16,1,.3,1) ${i * 11}ms backwards` }}
      />
    ))}
  </div>
);

/** What holds for the whole room now; it comes from the computers, not from the buttons. */
export function bandState(snapshot: api.RoomSnapshot): State {
  const pcs = snapshot.pcs.filter((pc) => pc.in_lesson && pc.connected);
  if (snapshot.demo) return "show";
  if (pcs.length > 0 && pcs.every((pc) => pc.locked)) return "lock";
  if (examRuns(snapshot)) return "exam";
  return snapshot.quiz?.running ? "quiz" : "free";
}

export function MicLevel() {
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

const NAV: [Page, IconName, TextKey][] = [
  ["seats", "seat", "seats.title"],
  ["room", "room", "nav.screens"],
  ["web", "web", "nav.sites"],
  ["apps", "apps", "apps.title"],
  ["files", "folder", "nav.files"],
  ["exam", "exam", "nav.exam"],
];

/** The time that is left of the exam. */
function ExamLeft({ until }: { until: number }) {
  return minutesLeft(until - useNow());
}

/** The sections of the room, and what holds for the whole class now with the way to end it. It is on every page. */
export function Band() {
  const { snapshot, lockText, run, openPage, page } = useStore();
  const [writing, setWriting] = useState(false);
  if (!snapshot || snapshot.lesson?.mine === false) return null;
  const { demo, quiz, exam, pcs, audio, requests } = snapshot;
  const state = bandState(snapshot);
  const look = LOOK[state];
  const locked = pcs.filter((pc) => pc.locked).length;
  const online = pcs.filter((pc) => pc.online).length;
  const hands = pcs.filter((pc) => pc.hand_ms !== null).length;
  // The exam and the poll are two halves of one section.
  const current = page === "quiz" ? "exam" : page;
  const open = (name: Page) => openPage(name === "exam" && snapshot.quiz && !examRuns(snapshot) ? "quiz" : name);
  const act = (action: () => Promise<api.ActionResult[]>) =>
    void run(async () => reportResults(await action(), (pk) => pcs.find((pc) => pc.agent_pk === pk)?.pc_name ?? pk));

  const says = (text: ReactNode, action: string, onClick: () => void) => (
    <span className="inline-flex items-center gap-2.5 leading-tight sm:whitespace-nowrap">
      <span role="status">{text}</span>
      <button type="button" onClick={onClick} className={BUTTON}>
        {action}
      </button>
    </span>
  );
  return (
    <section aria-label={t("band.label")} className={`relative z-10 shrink-0 ${look.text}`}>
      <Ground key={state} colour={look.ground} />
      <div className="relative flex min-h-16.5 flex-wrap items-center gap-x-4 gap-y-2 px-6 py-2 max-lg:px-4">
        <nav
          aria-label={t("nav.label")}
          className={`flex flex-wrap gap-0.5 rounded-md p-0.75 ${look.text.startsWith("dark") ? "bg-white/18" : "bg-ink/10"}`}
        >
          {NAV.map(([name, icon, text]) => {
            const count = name === "web" ? requests.length : name === "room" && page !== "room" ? hands : 0;
            const why = t(name === "web" ? "nav.asks" : "nav.hands", { count });
            return (
              <button
                key={name}
                type="button"
                aria-current={current === name ? "page" : undefined}
                onClick={() => open(name)}
                className={`flex min-h-11 items-center gap-2.25 rounded-lg px-3.75 text-[1.0625rem] font-extrabold whitespace-nowrap transition-colors max-xl:px-2.5 max-lg:text-base ${current === name ? look.on : "hover:bg-current/10"}`}
              >
                <Icon name={icon} />
                {t(text)}
                {count > 0 && (
                  <span title={why} className="min-w-5.25 animate-pop rounded-lg bg-sun px-1.5 text-center text-sm leading-5.25 text-ink tabular-nums ring-[1.5px] ring-ink">
                    <span aria-hidden>{count}</span>
                    <span className="sr-only">{why}</span>
                  </span>
                )}
              </button>
            );
          })}
        </nav>
        <div className="flex grow flex-wrap items-center justify-end gap-x-3.5 gap-y-1.5 font-bold">
          {!demo && locked > 0 &&
            says(t("band.locks", { count: locked }), t("band.unlock_all"), () =>
              act(() => api.lockSet("all", { on: false, text: "" })),
            )}
          {!demo && locked > 0 && <IconButton icon="edit" label={t("lock.text_title")} onClick={() => setWriting(true)} />}
          {writing && (
            <NameModal
              title={t("lock.text_title")}
              label={t("msg.text")}
              initial={lockText ?? t("lock.default_text")}
              max={MAX_LOCK_TEXT}
              onSave={(text) => {
                setWriting(false);
                useStore.setState({ lockText: text });
                const all = pcs.filter((pc) => pc.in_lesson).every((pc) => pc.locked);
                act(() => lockScreens(all ? "all" : pcs.filter((pc) => pc.locked).map((pc) => pc.agent_pk)));
              }}
              onClose={() => setWriting(false)}
            />
          )}
          {demo &&
            says(
              <span title={t("demo.speed", { level: demo.level, speed: mbps(demo.kbps) })}>
                {t("band.shows", { shown: demo.shown, total: demo.targets })}
              </span>,
              t("demo.stop"),
              () => void run(api.demoStop),
            )}
          {exam?.ended_ms === null && page !== "exam" &&
            says(<>{t("nav.exam")}: <ExamLeft until={exam.ends_ms} /></>, t("exam.show"), () => openPage("exam"))}
          {quiz?.running === true && page !== "quiz" &&
            says(
              t("band.quiz", { count: Object.keys(quiz.answers).length, total: quiz.sent }),
              t("exam.show"),
              () => openPage("quiz"),
            )}
          {audio && (
            <button type="button" title={t("audio.stop")} onClick={() => void run(micStop)} className={BUTTON}>
              <Icon name="mic" className="size-4.5" />
              <MicLevel />
              <span className="max-2xl:sr-only">{t("band.mic_off")}</span>
            </button>
          )}
        </div>
        {pcs.length > 0 && (
          <span title={t("room.on")} className="flex items-center gap-3 font-bold tabular-nums">
            <span className={`max-xl:hidden ${state === "free" ? "text-green" : ""}`}>
              <Desks on={pcs.map((pc) => pc.online)} columns={Math.max(6, Math.ceil(pcs.length / 3))} label={t("room.count", { online, total: pcs.length })} />
            </span>
            <span aria-hidden className="flex items-center gap-2 text-lg">
              <Icon name="power" className="size-4.5" />
              {online} / {pcs.length}
            </span>
          </span>
        )}
      </div>
    </section>
  );
}
