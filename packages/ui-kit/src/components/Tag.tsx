import type { ReactNode } from "react";
import { Icon, type IconName } from "./Icon";

const TONES = {
  grey: "bg-sunk text-[#3e3f46]",
  green: "bg-ok-soft text-ok",
  yellow: "bg-sun-soft text-warn",
  blue: "bg-link-soft text-[#1c2c9c]",
  pink: "bg-pink-soft text-[#980c44]",
  red: "bg-danger-soft text-danger-strong",
  ink: "bg-ink text-white",
} as const;

export type Tone = keyof typeof TONES;

/** A state in one or two words. */
export function Tag({ tone = "grey", children }: { tone?: Tone; children: ReactNode }) {
  return (
    <span className={`inline-flex shrink-0 items-center rounded-sm px-2 py-1 text-sm leading-none font-bold ${TONES[tone]}`}>
      {children}
    </span>
  );
}

/** A message that stays on the page. */
export function Note({ tone = "yellow", icon = "warn", role = "status", action, className = "", children }: {
  tone?: Exclude<Tone, "ink">;
  icon?: IconName;
  role?: "status" | "alert" | "note";
  action?: ReactNode;
  className?: string;
  children: ReactNode;
}) {
  return (
    <div
      role={role}
      className={`flex flex-wrap items-center gap-x-3 gap-y-2 rounded-lg px-4 py-3 font-semibold ${TONES[tone]} ${className}`}
    >
      <Icon name={icon} />
      <div className="min-w-0 flex-1 basis-60 break-words">{children}</div>
      {action}
    </div>
  );
}
