import { t, type TextKey } from "@linor/ui-kit";
import type { PcInfo } from "./api";

/** Lists have short Latin names; the known ones are told in words. */
export function categoryText(name: string): string {
  const key = `category.${name}` as TextKey;
  const text = t(key);
  return text === key ? name : text;
}

/** Text for the rule that refused a host (F.4), such as `base` or `hard_cat:games`. */
export function reasonText(rule: string): string {
  const [code = "", ...rest] = rule.split(":");
  const key = `reason.${code}` as TextKey;
  const name = rest.join(":");
  const text = t(key, { name: code.endsWith("_cat") ? categoryText(name) : name });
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

/** Local midnight of a `YYYY-MM-DD` date, `plus` days later. */
export function dayStart(date: string, plus = 0): number | null {
  const [y, m, d] = date.split("-").map(Number);
  if (!y || !m || !d) return null;
  return new Date(y, m - 1, d + plus).getTime();
}

/** `08:05` */
export const hourText = (ms: number): string => clock(ms).slice(0, 5);

const noYear = (day: number | string, d: Date) => t("date.day", { day, month: t(`date.month_${d.getMonth() + 1}` as TextKey) });
const dayOf = (day: number | string, d: Date) =>
  noYear(day, d) +
  (d.getFullYear() === new Date().getFullYear() ? "" : `, ${d.getFullYear()}`);

/** `29-dekabr`; another year is told too. */
export const dayText = (ms: number): string => dayOf(new Date(ms).getDate(), new Date(ms));

const weekdayOf = (ms: number) => new Date(ms).getDay() || 7;
/** `seshanba` */
export const weekday = (ms: number): string => t(`policy.day_${weekdayOf(ms)}` as TextKey).toLowerCase();
/** `Se` */
export const weekdayShort = (ms: number): string => t(`date.week_${weekdayOf(ms)}` as TextKey);

/** `12-yanvar`, for a day that is near. */
export const nearDay = (ms: number): string => noYear(new Date(ms).getDate(), new Date(ms));

/** `23–29-dekabr`, both days included. */
export function daysText(from: number, to: number): string {
  const [a, b] = [new Date(from), new Date(to)];
  if (dayText(from) === dayText(to)) return dayText(to);
  if (a.getMonth() === b.getMonth() && a.getFullYear() === b.getFullYear())
    return dayOf(`${a.getDate()}–${b.getDate()}`, b);
  return `${dayText(from)} – ${dayText(to)}`;
}

/** `bugun, 09:15`, `29.12, 09:31`; another year is told too. */
export function whenText(ms: number): string {
  const today = dateText(Date.now());
  const day = dateText(ms);
  if (day === today) return t("date.today_at", { time: hourText(ms) });
  return `${day.slice(6) === today.slice(6) ? day.slice(0, 5) : day}, ${hourText(ms)}`;
}

/** `2026-12-29`, as a date field has it. */
export const dateInput = (ms: number): string => dateText(ms).split(".").reverse().join("-");

/** Local midnight `days` - 1 days ago: the period of `days` days ends today. */
export function daysBack(days: number): number {
  const now = new Date();
  return new Date(now.getFullYear(), now.getMonth(), now.getDate() - days + 1).getTime();
}

/** `1 soat 20 daqiqa`; what is shorter than a minute is one. */
export function durationText(ms: number): string {
  const all = Math.max(1, Math.round(ms / 60_000));
  const [h, m] = [Math.floor(all / 60), all % 60];
  return [h > 0 && t("date.hours", { count: h }), m > 0 && t("date.minutes", { count: m })].filter(Boolean).join(" ");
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
