import { expect, test } from "vitest";
import type { Act, Sitting } from "./api";
import { lineOf, type Piece } from "./timeline";

const MINUTE = 60_000;
const START = new Date(2026, 11, 29, 9).getTime();
const at = (minute: number) => START + minute * MINUTE;
const minute = (ms: number) => (ms - START) / MINUTE;

const act = (from: number, kind: string, name = "", note = "", last = from, count = 1): Act => ({
  ts_ms: at(from), last_ms: at(last), kind, name, note, count,
});
/** A program that the log tells about again and again. */
const app = (from: number, last: number, exe: string, title = "") => act(from, "app", exe, title, last, 2);
const sitting = (acts: Act[], end: number, opened: [number, string[], string[]][] = []): Sitting => ({
  agent_pk: "a1", pc_name: "PC-01", student_id: "s1", name: "Aliyev Vali", class: "7-B",
  start_ms: START, end_ms: at(end), open: false, sites: 0, apps: 0, blocked: 0, acts, more: false,
  opened: opened.map(([from, apps, sites]) => ({ ts_ms: at(from), apps, sites })),
});
const told = (pieces: Piece[]) => pieces.map((p) => [p.run.name, minute(p.from), minute(p.to)]);

test("programs, pages and pauses become blocks", () => {
  const { pieces, runs } = lineOf(
    sitting(
      [
        app(0, 4, "winword.exe", "matn.docx - Word"),
        // The page loads before the log says that the browser is in front.
        act(5, "page", "www.youtube.com", "/watch"),
        app(5.1, 9, "chrome.exe", "YouTube"),
        // A look at the desktop, and a window that was only passed by.
        act(10, "app", "notepad.exe"),
        act(10.2, "app", "chrome.exe", "YouTube"),
        app(11, 14, "code.exe", "index.html"),
        act(15, "app_end"),
        app(20, 22, "explorer.exe", "Program Manager"),
        // Nothing more was heard: nobody knows what was in front after five minutes.
        app(23, 24, "explorer.exe", "Rasmlar"),
      ],
      40,
    ),
    null,
  );
  expect(told(pieces)).toEqual([
    ["Microsoft Word", 0, 5.1],
    ["youtube.com", 5.1, 11],
    ["VS Code", 11, 15],
    ["Fayllar", 23, 29],
  ]);
  expect(runs.map((r) => r.sign)).toEqual(["doc", "video", "code", "folder"]);
  expect(runs[1]).toMatchObject({ full: "youtube.com/watch", note: "Google Chrome" });
});

test("what goes on ends now", () => {
  const acts = [app(0, 10, "code.exe")];
  expect(told(lineOf(sitting(acts, 10), at(12)).pieces)).toEqual([["VS Code", 0, 12]]);
  expect(told(lineOf(sitting(acts, 10), at(30)).pieces)).toEqual([["VS Code", 0, 15]]);
});

test("everything that was open at the same time", () => {
  const { pieces } = lineOf(
    sitting(
      [app(0, 9, "chrome.exe"), act(0.1, "page", "a.uz"), app(10, 19, "notepad.exe")],
      20,
      [
        [0.1, ["chrome.exe", "telegram.exe"], ["a.uz", "google.com"]],
        [5, ["chrome.exe"], ["a.uz"]],
        [10.1, ["chrome.exe", "notepad.exe"], ["a.uz"]],
      ],
    ),
    null,
  );
  // The block itself comes first; a browser is told by its sites.
  const open = pieces.slice(-2).map((p) => p.together.map((x) => [x.name, x.sign, minute(x.from), minute(x.to)]));
  expect(open).toEqual([
    [["a.uz", "web", 0.1, 20], ["google.com", "search", 0.1, 5], ["Telegram", "chat", 0.1, 5]],
    [["Notepad", "doc", 10, 20], ["a.uz", "web", 0.1, 20]],
  ]);
});

test("an attempt takes its place on the line and belongs to one block", () => {
  const { pieces, runs } = lineOf(
    sitting(
      [
        app(0, 9, "notepad.exe"),
        act(3, "dns_block", "ads.uz", "hard_cat:ads"),
        act(4, "app_block", "game.exe", "D:\\O", 5, 2),
        act(6, "dns_block", "tiktok.com", "base"),
        act(6.5, "app_block", "game.exe", "D:\\O"),
        app(10, 19, "code.exe"),
      ],
      20,
    ),
    null,
  );
  expect(told(pieces)).toEqual([["Notepad", 0, 4], ["game.exe", 4, 8], ["Notepad", 8, 10], ["VS Code", 10, 20]]);
  expect(pieces[1]).toMatchObject({ more: 1, tries: [] });
  expect(pieces.map((p) => p.tries.map((r) => `${r.name} ${r.count}`))).toEqual([["game.exe 3"], [], ["tiktok.com 1"], []]);
  const bad = runs.filter((r) => r.kind === "bad");
  expect(bad.map((r) => [r.sign, r.note])).toEqual([
    ["app", "Ruxsatsiz dastur, D:\\O"],
    ["video", "Xona qoidalarida yopiq"],
  ]);
});
