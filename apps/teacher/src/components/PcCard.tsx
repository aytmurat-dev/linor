import { errorText, Icon, t, type IconName } from "@linor/ui-kit";
import type { MouseEvent, ReactNode } from "react";
import type { ExamInfo, PcInfo, QuizInfo } from "../api";
import { usePictures } from "../pictures";
import { busyText, letter, mark } from "../text";

export type CardState = "offline" | "error" | "busy" | "locked" | "online";

export function cardState(pc: PcInfo): CardState {
  if (!pc.online) return "offline";
  if (pc.error !== null) return "error";
  if (pc.busy_owner !== null) return "busy";
  return pc.locked ? "locked" : "online";
}

export interface PcNote {
  text: string;
  tone: "bad" | "care" | "info";
}

/** Everything that the teacher has to know about this computer, the worst first. */
export function pcNotes(pc: PcInfo): PcNote[] {
  const all: [boolean, PcNote["tone"], string][] = [
    ...pc.problems.map((code): [boolean, PcNote["tone"], string] => [true, "bad", t(`problem.${code}`)]),
    [pc.overlay === "critical", "bad", t("pc.overlay_critical")],
    [pc.clock_bad, "care", t("pc.clock_bad")],
    [pc.overlay === "warning", "care", t("pc.overlay_warning")],
    [pc.disk_low, "care", t("pc.disk_low")],
    [pc.muted, "info", t("pc.muted")],
    [pc.frozen, "info", t("pc.frozen")],
  ];
  return all.filter(([on]) => on).map(([, tone, text]) => ({ tone, text }));
}
export const TONES = { bad: "text-danger", care: "text-warn", info: "text-muted" };

const COVER = "absolute inset-0 flex items-center justify-center p-2 text-center text-sm leading-tight font-bold";

/** The last small picture of the screen (4.2.7, 4.2.8), or the program that is in use. */
export function Picture({ pc, on = true }: { pc: PcInfo; on?: boolean }) {
  const url = usePictures((pictures) => (on ? pictures[pc.agent_pk] : undefined));
  if (url !== undefined) {
    return (
      <img
        src={url}
        alt=""
        draggable={false}
        className={`h-full w-full object-contain ${pc.picture_old || !pc.connected ? "opacity-35" : ""}`}
      />
    );
  }
  return (
    <span className={`${COVER} bg-[#2a2b35] text-white`}>
      <span className="line-clamp-2 break-all">{pc.active ? pc.active.exe : pc.connected && !pc.user && t("pc.no_user")}</span>
    </span>
  );
}

/** What covers the picture of the screen, when something does. */
function Face({ pc, state, quiz, shown }: { pc: PcInfo; state: CardState; quiz: QuizInfo | null; shown: boolean }) {
  if (state === "offline")
    return <span className={`${COVER} rounded-sm border-[1.5px] border-dashed border-field text-muted`}>{t("pc.offline")}</span>;
  if (state === "error")
    return <span className={`${COVER} bg-danger-soft text-danger-strong`}>{`${t("pc.error")}: ${errorText(pc.error ?? "")}`}</span>;
  if (state === "busy")
    return (
      <span className={`${COVER} ${pc.busy_owner === "maintenance" ? "bg-link-soft text-[#1c2c9c]" : "bg-sunk text-ink"}`}>
        {busyText(pc.busy_owner ?? "", "pc")}
      </span>
    );
  if (quiz?.running) {
    const answer = quiz.answers[pc.agent_pk];
    if (answer === undefined) return <span className={`${COVER} bg-white text-muted`}>{t("quiz.thinking")}</span>;
    const { correct } = quiz.question;
    const color = correct === null ? "bg-link" : answer === correct ? "bg-green" : "bg-pink";
    return (
      <span className={`${COVER} animate-pop text-white ${color}`}>
        <span aria-hidden className="font-tall text-6xl font-extrabold">{letter(answer)}</span>
        <span className="sr-only">{t("quiz.card", { option: letter(answer) }) + mark(correct, answer)}</span>
      </span>
    );
  }
  return (
    <>
      <Cover on={shown && !pc.locked} color="bg-link text-white" icon="show" />
      <Cover on={pc.locked} color="bg-sun text-ink" icon="lock" />
    </>
  );
}

/** Comes down over the screen and goes up again. */
function Cover({ on, color, icon }: { on: boolean; color: string; icon: IconName }) {
  return (
    <span
      aria-hidden
      className={`${COVER} ${color} transition-[clip-path] duration-300 ease-[cubic-bezier(.16,1,.3,1)]`}
      style={{ clipPath: on ? "inset(0 0 0 0)" : "inset(0 0 100% 0)" }}
    >
      {on && <Icon name={icon} className="size-7.5" />}
    </span>
  );
}

/** What is wrong with this computer during an exam (7.9.3, 7.9.5). */
function examProblem(exam: ExamInfo | null, pc: PcInfo) {
  if (!exam || exam.ended_ms !== null) return undefined;
  if (pc.connected && (pc.layer_error !== null || pc.partial.includes("mode"))) return "exam.not_enforced";
  return exam.wrong.includes(pc.agent_pk) ? "exam.wrong" : undefined;
}

/** The line under the name. */
function detail(pc: PcInfo, state: CardState, shown: boolean): string {
  if (state === "offline") return t("pc.no_network");
  if (state === "locked") return t("pc.locked");
  if (state !== "online") return "";
  if (shown) return t("pc.watches");
  return pc.active ? pc.active.title || pc.active.exe : pc.connected && !pc.user ? t("pc.no_user") : "";
}

export function PcCard({ pc, quiz = null, exam = null, selected, picture = false, shown = false, onClick, onOpen }: {
  pc: PcInfo;
  quiz?: QuizInfo | null;
  exam?: ExamInfo | null;
  selected: boolean;
  /** Shows the screen. */
  picture?: boolean;
  /** The screen of the teacher is on it. */
  shown?: boolean;
  onClick: (e: MouseEvent) => void;
  onOpen?: () => void;
}) {
  const state = cardState(pc);
  const wrong = examProblem(exam, pc);
  const notes = state === "offline" ? [] : pcNotes(pc);
  const worst = wrong ? { text: t(wrong), tone: "bad" as const } : notes.find((n) => n.tone !== "info");
  const name = pc.student?.name ?? pc.pc_name;
  const line = [pc.student ? pc.pc_name : "", worst?.text ?? detail(pc, state, shown)].filter((x) => x !== "").join(" · ");
  const corner = (color: string, icon: IconName, text: string): ReactNode => (
    <span title={text} className={`flex size-7 items-center justify-center rounded-lg ${color}`}>
      <Icon name={icon} className="size-4.5" />
      <span className="sr-only">{text}</span>
    </span>
  );
  return (
    <button
      type="button"
      aria-pressed={selected}
      data-state={state}
      data-pk={pc.agent_pk}
      onClick={onClick}
      onDoubleClick={onOpen}
      className="group block w-full min-w-0 text-left"
    >
      <span className="relative block aspect-video rounded-sm outline-3 outline-offset-3 outline-transparent group-hover:outline-line group-aria-pressed:outline-ink">
        <span className="absolute inset-0 overflow-hidden rounded-sm">
          {(state === "online" || state === "locked") && <Picture pc={pc} on={picture} />}
          <Face pc={pc} state={state} quiz={quiz} shown={shown} />
        </span>
        <span className="absolute -top-2.5 -right-2 flex gap-1">
          {pc.muted && state !== "offline" && corner("bg-sunk text-ink", "mute", t("pc.muted"))}
          {pc.path === "net" && corner("bg-link-soft text-link", "wifi", t("net.path_net"))}
          {worst && corner(worst.tone === "bad" ? "bg-danger text-white" : "bg-sun text-ink", "warn", "")}
          {pc.hand_ms !== null && corner("bg-ink text-sun", "hand", t("hand.up"))}
          {selected && corner("bg-ink text-white", "check", "")}
        </span>
      </span>
      <span className="mt-2 block truncate leading-tight font-bold" title={name}>
        {name}
      </span>
      <span
        className={`text-sm leading-snug ${worst ? `line-clamp-2 font-semibold ${TONES[worst.tone]}` : "block truncate text-muted"}`}
        title={pc.active ? `${pc.active.exe} ${pc.active.title}`.trim() : line}
      >
        {line || " "}
      </span>
    </button>
  );
}
