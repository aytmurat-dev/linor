import { errorText, t } from "@linor/ui-kit";
import type { MouseEvent } from "react";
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

const LOOK: Record<CardState, { dot: string; card: string }> = {
  offline: { dot: "border border-muted", card: "bg-ground text-muted" },
  error: { dot: "bg-danger", card: "bg-white" },
  busy: { dot: "bg-warn", card: "bg-white" },
  locked: { dot: "bg-accent", card: "bg-accent/10" },
  online: { dot: "bg-ok", card: "bg-white" },
};

const BADGE = "rounded px-1.5 py-0.5 font-medium";
const WARNING = { warning: "bg-warn/10 text-warn", critical: "bg-danger/10 text-danger" };

function stateText(pc: PcInfo, state: CardState): string {
  if (state === "busy") return busyText(pc.busy_owner ?? "", "pc");
  if (state === "error") return `${t("pc.error")}: ${errorText(pc.error ?? "")}`;
  return t(`pc.${state}`);
}

/** The last small picture of the screen (4.2.7, 4.2.8). */
function Picture({ pc }: { pc: PcInfo }) {
  const url = usePictures((pictures) => pictures[pc.agent_pk]);
  return (
    <span className="relative mb-2 flex aspect-video w-full items-center justify-center overflow-hidden rounded bg-ground">
      {url !== undefined && (
        <img
          src={url}
          alt=""
          draggable={false}
          className={`h-full w-full object-contain ${pc.picture_old || !pc.connected ? "opacity-35" : ""}`}
        />
      )}
      {pc.locked && (
        <span className="absolute inset-0 flex items-center justify-center bg-ink/55 text-white">
          <svg aria-hidden viewBox="0 0 24 24" className="size-8" fill="none" stroke="currentColor" strokeWidth="2">
            <rect x="5" y="11" width="14" height="9" rx="1.5" fill="currentColor" />
            <path d="M8 11V8a4 4 0 0 1 8 0v3" />
          </svg>
        </span>
      )}
    </span>
  );
}

/** The answer to the present question (7.6.3). */
function Answer({ quiz, pk }: { quiz: QuizInfo; pk: string }) {
  const answer = quiz.answers[pk];
  if (answer === undefined) return null;
  const { correct } = quiz.question;
  const color = correct === null ? "bg-accent/10 text-accent" : answer === correct ? "bg-ok/10 text-ok" : "bg-danger/10 text-danger";
  return (
    <span className={`mt-1 self-start text-xs ${BADGE} ${color}`}>
      {t("quiz.card", { option: letter(answer) }) + mark(correct, answer)}
    </span>
  );
}

/** What is wrong with this computer during an exam (7.9.3, 7.9.5). */
function examProblem(exam: ExamInfo | null, pc: PcInfo) {
  if (!exam || exam.ended_ms !== null) return undefined;
  if (pc.connected && (pc.layer_error !== null || pc.partial.includes("mode"))) return "exam.not_enforced";
  return exam.wrong.includes(pc.agent_pk) ? "exam.wrong" : undefined;
}

export function PcCard({ pc, quiz = null, exam = null, selected, picture = false, onClick, onOpen, onMenu }: {
  pc: PcInfo;
  quiz?: QuizInfo | null;
  exam?: ExamInfo | null;
  selected: boolean;
  /** Shows the screen. */
  picture?: boolean;
  onClick: (e: MouseEvent) => void;
  onOpen?: () => void;
  onMenu: (e: MouseEvent) => void;
}) {
  const state = cardState(pc);
  const problem = examProblem(exam, pc);
  return (
    <button
      type="button"
      aria-pressed={selected}
      data-state={state}
      data-pk={pc.agent_pk}
      onClick={onClick}
      onDoubleClick={onOpen}
      onContextMenu={onMenu}
      className={`flex min-h-28 flex-col rounded-lg border p-3 text-left hover:border-accent aria-pressed:border-accent aria-pressed:ring-2 aria-pressed:ring-accent ${problem ? "border-danger bg-danger/10" : `border-line ${LOOK[state].card}`}`}
    >
      {picture && <Picture pc={pc} />}
      <span className="w-full truncate text-base font-semibold" title={pc.pc_name}>
        {pc.pc_name}
      </span>
      {pc.student && (
        <span className="w-full truncate font-medium text-accent" title={pc.student.name}>
          {pc.student.name}
        </span>
      )}
      {problem && <span className={`mt-1 self-start text-xs ${BADGE} bg-danger text-white`}>{t(problem)}</span>}
      {pc.hand_ms !== null && (
        <span className={`mt-1 self-start text-xs ${BADGE} bg-warn/10 text-warn`}>✋ {t("hand.up")}</span>
      )}
      {quiz && <Answer quiz={quiz} pk={pc.agent_pk} />}
      <span className="mt-1 flex items-start gap-2">
        <span aria-hidden className={`mt-1.5 size-2 shrink-0 rounded-full ${LOOK[state].dot}`} />
        <span className="line-clamp-2">{stateText(pc, state)}</span>
      </span>
      {pc.problems.map((code) => (
        <span key={code} className="mt-1 text-xs font-medium text-danger">
          {t(`problem.${code}`)}
        </span>
      ))}
      {pc.clock_bad && <span className="mt-1 text-xs text-danger">{t("pc.clock_bad")}</span>}
      {(pc.frozen || pc.muted || pc.disk_low || pc.overlay !== "normal") && (
        <span className="mt-1 flex flex-wrap gap-1 text-xs">
          {pc.frozen && <span className={`${BADGE} bg-accent/10 text-accent`}>{t("pc.frozen")}</span>}
          {pc.muted && <span className={`${BADGE} bg-accent/10 text-accent`}>{t("pc.muted")}</span>}
          {pc.overlay !== "normal" && (
            <span className={`${BADGE} ${WARNING[pc.overlay]}`}>{t(`pc.overlay_${pc.overlay}`)}</span>
          )}
          {pc.disk_low && <span className={`${BADGE} ${WARNING.warning}`}>{t("pc.disk_low")}</span>}
        </span>
      )}
      {pc.active && (
        <span
          className="mt-1 w-full truncate text-xs"
          title={`${pc.active.exe} ${pc.active.title}`.trim()}
        >
          <span className="font-medium">{pc.active.exe}</span> {pc.active.title}
        </span>
      )}
      <span className="mt-auto flex w-full items-baseline justify-between gap-2 pt-2 text-xs text-muted">
        <span className="truncate">{pc.connected && (pc.user ?? t("pc.no_user"))}</span>
        {pc.path && (
          <span className={pc.path === "net" ? "font-medium text-warn" : ""}>{t(`net.path_${pc.path}`)}</span>
        )}
      </span>
    </button>
  );
}
