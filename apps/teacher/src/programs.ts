import type { ActiveApp } from "@linor/proto";
import type { LauncherInfo, PcInfo } from "./api";

/** Programs that a school computer often has, by the names that people know. */
const KNOWN: Record<string, string> = {
  "chrome.exe": "Google Chrome",
  "msedge.exe": "Microsoft Edge",
  "firefox.exe": "Firefox",
  "winword.exe": "Microsoft Word",
  "excel.exe": "Microsoft Excel",
  "powerpnt.exe": "PowerPoint",
  "notepad.exe": "Notepad",
  "mspaint.exe": "Paint",
  "calculatorapp.exe": "Kalkulyator",
  "code.exe": "VS Code",
  "idle.exe": "Python IDLE",
  "pythonw.exe": "Python",
  "telegram.exe": "Telegram",
  "discord.exe": "Discord",
};
const BROWSERS = ["chrome.exe", "msedge.exe", "firefox.exe", "opera.exe", "brave.exe", "browser.exe", "vivaldi.exe"];

export const isBrowser = (exe: string): boolean => BROWSERS.includes(exe.toLowerCase());

/** The name in the policy comes first; an unknown program keeps the name of its file. */
export function programName(exe: string, launchers: LauncherInfo[]): string {
  const file = exe.toLowerCase();
  return launchers.find((l) => l.exe === file)?.name ?? KNOWN[file] ?? exe.replace(/\.exe$/i, "");
}

/** The file of a program that is written by its name or by the name of its file. */
export function programFile(text: string, launchers: LauncherInfo[]): string {
  const name = text.trim().toLowerCase();
  const known = Object.keys(KNOWN).find((exe) => KNOWN[exe]?.toLowerCase() === name);
  const exe = launchers.find((l) => l.name.toLowerCase() === name)?.exe ?? known ?? name;
  return exe.endsWith(".exe") ? exe : `${exe}.exe`;
}

/** The program that the student uses; the desktop itself is none. */
export function inUse(pc: PcInfo): ActiveApp | null {
  const exe = pc.active?.exe.toLowerCase() ?? "";
  return exe === "" || exe === "explorer.exe" || exe.startsWith("linor-") ? null : pc.active;
}
