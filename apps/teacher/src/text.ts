import { t, type TextKey } from "@linor/ui-kit";
import type { PcInfo } from "./api";

/** Text for the rule that refused a host (F.4), such as `base` or `hard_cat:games`. */
export function reasonText(rule: string): string {
  const [code = "", ...rest] = rule.split(":");
  const key = `reason.${code}` as TextKey;
  const text = t(key, { name: rest.join(":") });
  return text === key ? rule : text;
}

/**
 * Who keeps the computer or the room busy. A computer that installs the updates of Windows
 * answers with the owner `maintenance` (3.8.5).
 */
export function busyText(owner: string, place: "pc" | "room"): string {
  return owner === "maintenance" ? t(`${place}.maintenance`) : t(`${place}.busy`, { owner });
}

/** Whom the teacher knows at this computer. */
export const personText = (pc: PcInfo): string => (pc.student ? `${pc.student.name} (${pc.pc_name})` : pc.pc_name);

/** Mbit/s with one digit after the point. */
export const mbps = (kbps: number): string => (kbps / 1000).toFixed(1);

const two = (n: number) => String(n).padStart(2, "0");

export function clock(ms: number): string {
  const d = new Date(ms);
  return [d.getHours(), d.getMinutes(), d.getSeconds()].map(two).join(":");
}

export function dateText(ms: number): string {
  const d = new Date(ms);
  return `${two(d.getDate())}.${two(d.getMonth() + 1)}.${d.getFullYear()}`;
}

export const dateTime = (ms: number): string => `${dateText(ms)} ${clock(ms)}`;

/** `45:00`, also for more than an hour. */
export function minutesLeft(ms: number): string {
  const left = Math.max(0, Math.ceil(ms / 1000));
  return `${two(Math.floor(left / 60))}:${two(left % 60)}`;
}

/** `A`, `B` and so on. */
export const letter = (option: number): string => String.fromCharCode(65 + option);

/** For those who do not see the color. */
export const mark = (correct: number | null, answer: number): string =>
  correct === null ? "" : answer === correct ? " ✓" : " ✗";
