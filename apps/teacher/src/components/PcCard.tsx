import { errorText, t } from "@linor/ui-kit";
import type { MouseEvent } from "react";
import type { PcInfo } from "../api";
import { busyText } from "../text";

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

export function PcCard({ pc, selected, onClick, onMenu }: {
  pc: PcInfo;
  selected: boolean;
  onClick: (e: MouseEvent) => void;
  onMenu: (e: MouseEvent) => void;
}) {
  const state = cardState(pc);
  return (
    <button
      type="button"
      aria-pressed={selected}
      data-state={state}
      onClick={onClick}
      onContextMenu={onMenu}
      className={`flex min-h-28 flex-col rounded-lg border border-line p-3 text-left hover:border-accent aria-pressed:border-accent aria-pressed:ring-2 aria-pressed:ring-accent ${LOOK[state].card}`}
    >
      <span className="w-full truncate text-base font-semibold" title={pc.pc_name}>
        {pc.pc_name}
      </span>
      <span className="mt-1 flex items-start gap-2">
        <span aria-hidden className={`mt-1.5 size-2 shrink-0 rounded-full ${LOOK[state].dot}`} />
        <span className="line-clamp-2">{stateText(pc, state)}</span>
      </span>
      {pc.clock_bad && <span className="mt-1 text-xs text-danger">{t("pc.clock_bad")}</span>}
      {(pc.frozen || pc.disk_low || pc.overlay !== "normal") && (
        <span className="mt-1 flex flex-wrap gap-1 text-xs">
          {pc.frozen && <span className={`${BADGE} bg-accent/10 text-accent`}>{t("pc.frozen")}</span>}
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
      <span className="mt-auto w-full truncate pt-2 text-xs text-muted">
        {pc.connected && (pc.user ?? t("pc.no_user"))}
      </span>
    </button>
  );
}
