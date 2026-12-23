import { t, type TextKey } from "@linor/ui-kit";

/** Text for the rule that refused a host (F.4), such as `base` or `hard_cat:games`. */
export function reasonText(rule: string): string {
  const [code = "", ...rest] = rule.split(":");
  const key = `reason.${code}` as TextKey;
  const text = t(key, { name: rest.join(":") });
  return text === key ? rule : text;
}

const two = (n: number) => String(n).padStart(2, "0");

export function clock(ms: number): string {
  const d = new Date(ms);
  return [d.getHours(), d.getMinutes(), d.getSeconds()].map(two).join(":");
}

export function dateTime(ms: number): string {
  const d = new Date(ms);
  return `${two(d.getDate())}.${two(d.getMonth() + 1)}.${d.getFullYear()} ${clock(ms)}`;
}
