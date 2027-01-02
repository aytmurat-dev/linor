// From the log of one sitting to the blocks of the time line: what was in front, what was
// open at the same time and which attempts were refused.
import { t, type IconName, type TextKey } from "@linor/ui-kit";
import type { Act, LauncherInfo, Sitting } from "./api";
import { isBrowser, programName } from "./programs";
import { reasonText } from "./text";

export type Sign =
  | "web" | "search" | "video" | "audio" | "doc" | "table" | "slide" | "image" | "code" | "chat" | "game" | "folder" | "app";

export const SIGNS: Record<Sign, [IconName, TextKey]> = {
  web: ["web", "history.sign_web"],
  search: ["search", "history.sign_search"],
  video: ["video", "history.sign_video"],
  audio: ["audio", "history.sign_audio"],
  doc: ["doc", "history.sign_doc"],
  table: ["table", "history.sign_table"],
  slide: ["slide", "history.sign_slide"],
  image: ["picture", "history.sign_image"],
  code: ["code", "history.sign_code"],
  chat: ["chat", "history.sign_chat"],
  game: ["game", "history.sign_game"],
  folder: ["folder", "history.sign_folder"],
  app: ["window", "history.sign_app"],
};

/** Words separated by spaces, by the sign that they get. */
const table = (lists: Partial<Record<Sign, string>>) =>
  new Map(Object.entries(lists).flatMap(([sign, words]) => words.split(" ").map((word) => [word, sign as Sign] as const)));

const FILES = table({
  video: "mp4 avi mkv mov webm",
  audio: "mp3 wav ogg m4a flac aup3",
  doc: "txt doc docx rtf odt pdf epub djvu",
  table: "xls xlsx csv ods",
  slide: "ppt pptx odp",
  image: "png jpg jpeg gif bmp webp svg psd",
  code: "py js ts html htm css php java cpp cs pas sql json ipynb sb3",
});
const PROGRAMS = table({
  video: "vlc wmplayer mpc-hc64 potplayermini64 kmplayer64 video.ui microsoft.media.player capcut obs64",
  audio: "audacity spotify fl64",
  doc: "winword notepad wordpad acrobat acrord32 foxitpdfreader soffice.bin",
  table: "excel",
  slide: "powerpnt",
  image: "mspaint photoshop photos gimp-2.10 inkscape krita",
  code: "code devenv idle python pythonw pycharm64 webstorm64 sublime_text notepad++ devcpp codeblocks scratch thonny",
  chat: "telegram discord whatsapp skype zoom teams ms-teams",
  game: "robloxplayerbeta robloxstudiobeta minecraft steam steamwebhelper cs2 hl hl2 dota2 gta_sa",
  folder: "explorer",
});
const PLACES = table({
  search: "google.ru google.co.uz bing.com yandex.ru yandex.uz yandex.com ya.ru duckduckgo.com",
  audio: "music.youtube.com spotify.com soundcloud.com",
  video: "youtube.com youtu.be tiktok.com vimeo.com twitch.tv rutube.ru netflix.com mover.uz kinopoisk.ru",
  image: "figma.com pinterest.com canva.com photopea.com",
  code: "github.com gitlab.com codepen.io jsfiddle.net codesandbox.io replit.com scratch.mit.edu code.org",
  doc: "docs.google.com",
  folder: "drive.google.com",
  chat: "mail.google.com mail.ru telegram.org instagram.com facebook.com messenger.com vk.com ok.ru discord.com whatsapp.com x.com twitter.com",
  game: "roblox.com poki.com crazygames.com friv.com y8.com minecraft.net steampowered.com krunker.io chess.com lichess.org",
});

/** The file in the title of the window says more than the program. */
function appSign(exe: string, title: string): Sign {
  const file = title.toLowerCase().match(/\.([a-z0-9]{2,5})\b/g)?.map((end) => FILES.get(end.slice(1))).find(Boolean);
  return file ?? PROGRAMS.get(exe.toLowerCase().replace(/\.exe$/, "")) ?? "app";
}

function siteSign(host: string): Sign {
  const site = siteName(host);
  // Other services of Google are no search.
  if (site === "google.com") return "search";
  const parts = site.split(".");
  const names = parts.map((_, i) => parts.slice(i).join("."));
  return names.map((name) => PLACES.get(name)).find(Boolean) ?? "web";
}

const siteName = (host: string) => host.replace(/^www\./, "");

/** Something that has a name and a time. */
export interface Thing {
  key: string;
  name: string;
  sign: Sign;
  from: number;
  to: number;
}

/** What was in front, or an attempt that was refused. */
export interface Run extends Thing {
  kind: "app" | "site" | "bad";
  /** The name with the path of the page. */
  full: string;
  /** The title of the window, the browser of the site or why the attempt was refused. */
  note: string;
  count: number;
}

/** A part of the line; an attempt takes its own short place on it. */
export interface Piece {
  run: Run;
  from: number;
  to: number;
  /** More attempts in the same place. */
  more: number;
  /** Everything that was open then, the block itself first. */
  together: Thing[];
  /** Attempts that were refused while the block was open. */
  tries: Run[];
}

export interface Line {
  sitting: Sitting;
  from: number;
  to: number;
  /** They are there now. */
  live: boolean;
  /** Oldest first, with the attempts. */
  runs: Run[];
  pieces: Piece[];
}

const MINUTE = 60_000;
/** Without a new row for so long nobody knows what was in front (`APP_MAX_MS`). */
const SILENT_MS = 5 * MINUTE;
/** A window that was only passed by; it stays among the open ones. */
const SHORT_MS = MINUTE / 2;
const ATTEMPT_MS = 4 * MINUTE;
/** The same attempt again so soon is the same one (`ATTEMPT_MS` of the program). */
const AGAIN_MS = 3 * MINUTE;

/** The desktop and the windows of Linor itself: nothing is open in front. */
function nothing(act: Act): boolean {
  const exe = act.name.toLowerCase();
  return exe === "" || exe.startsWith("linor-") || (exe === "explorer.exe" && (act.note === "" || act.note === "Program Manager"));
}

/** Pages ask for their advertising by themselves. */
const attempted = (act: Act) => act.kind.endsWith("_block") && !act.note.endsWith("_cat:ads");

const newRun = (kind: Run["kind"], name: string, sign: Sign, from: number, full = name, note = ""): Run => ({
  key: `${kind} ${name.toLowerCase()}`,
  kind, name, sign, from, full, note,
  to: from,
  count: 1,
});

const overlaps = (a: { from: number; to: number }, b: { from: number; to: number }) => a.from < b.to && a.to > b.from;

/** `now`: they still sit there. */
export function lineOf(sitting: Sitting, now: number | null, launchers: LauncherInfo[] = []): Line {
  const end = Math.max(now ?? sitting.end_ms, sitting.start_ms);
  const named = (exe: string) => (exe.toLowerCase() === "explorer.exe" ? t("nav.files") : programName(exe, launchers));
  const front: Run[] = [];
  const bad: Run[] = [];
  let open = false;
  let alive = sitting.start_ms;
  // shortcut: a page does not say in which browser it is; with two of them open the last page is
  // shown for both, until the extension tells its name with the page.
  let page: Act | undefined;
  // The program in front; a page that loads behind another one is not seen.
  let browser: string | undefined = "";
  const close = (at: number) => {
    const last = front.at(-1);
    if (last && open) last.to = Math.max(last.from, Math.min(at, alive + SILENT_MS));
    open = false;
  };
  const begin = (run: Run) => {
    const last = front.at(-1);
    if (open && last?.key === run.key && run.from - alive <= SILENT_MS) {
      last.note ||= run.note;
      return;
    }
    close(run.from);
    front.push(run);
    open = true;
  };
  const site = (act: Act, at: number) =>
    newRun("site", siteName(act.name), siteSign(act.name), at, siteName(act.name) + act.note, browser ? named(browser) : "");
  for (const act of sitting.acts) {
    if (attempted(act)) {
      const app = act.kind === "app_block";
      const again = bad.findLast((run) => run.full === act.name);
      if (again && act.ts_ms - again.to < AGAIN_MS) {
        again.count += act.count;
        again.to = act.last_ms;
        continue;
      }
      const why = app ? [t("history.forbidden_app"), act.note].filter(Boolean).join(", ") : reasonText(act.note);
      const sign = app ? appSign(act.name, "") : siteSign(act.name);
      bad.push({ ...newRun("bad", siteName(act.name), sign, act.ts_ms, act.name, why), to: act.last_ms, count: act.count });
    } else if (act.kind === "app_end") {
      close(act.ts_ms);
    } else if (act.kind === "page") {
      page = act;
      if (browser === undefined) continue;
      begin(site(act, act.ts_ms));
      alive = act.last_ms;
    } else if (act.kind === "app") {
      browser = isBrowser(act.name) ? act.name : undefined;
      if (nothing(act)) {
        close(act.ts_ms);
        continue;
      }
      if (browser !== undefined && page) begin(site(page, act.ts_ms));
      else {
        const run = newRun("app", named(act.name), appSign(act.name, act.note), act.ts_ms, undefined, act.note);
        begin({ ...run, key: `app ${act.name.toLowerCase()}` });
      }
      alive = act.last_ms;
    }
  }
  close(end);
  const opened = together(sitting, front, end, named);
  const seen = withoutShort(front, now !== null);
  const pieces = cut(seen, bad, end);
  for (const piece of pieces) {
    if (piece.run.kind === "bad") continue;
    const own = (thing: Thing) => Number(thing.key === piece.run.key);
    piece.together = opened.filter((thing) => overlaps(thing, piece)).sort((a, b) => own(b) - own(a) || a.from - b.from);
  }
  const blocks = pieces.filter((piece) => piece.run.kind !== "bad");
  for (const run of bad) {
    const at = blocks.find((p) => run.from >= p.from && run.from <= p.to) ?? blocks.find((p) => p.from > run.from) ?? blocks.at(-1);
    at?.tries.push(run);
  }
  return {
    sitting,
    from: sitting.start_ms,
    to: end,
    live: now !== null,
    runs: [...seen, ...bad].sort((a, b) => a.from - b.from),
    pieces,
  };
}

/** Somebody who goes through the windows leaves no dust on the line. */
function withoutShort(front: Run[], live: boolean): Run[] {
  const seen: Run[] = [];
  for (const [i, run] of front.entries()) {
    const last = seen.at(-1);
    const next = front[i + 1];
    const short = run.to - run.from < SHORT_MS && !(live && next === undefined);
    if (last?.to === run.from && (short || last.key === run.key)) last.to = run.to;
    else if (short && next?.from === run.to) next.from = run.from;
    else if (run.to > run.from || !next) seen.push({ ...run });
  }
  return seen;
}

/** Everything that was open and for how long; what was in front was open as well. */
function together(sitting: Sitting, front: Run[], end: number, named: (exe: string) => string): Thing[] {
  // A browser is in front for a moment before it tells its page.
  const told = front.filter((run) => !isBrowser(run.key.slice("app ".length)) || run.to - run.from >= SHORT_MS);
  const all: Thing[] = told.map(({ key, name, sign, from, to }) => ({ key, name, sign, from, to }));
  for (const [i, list] of sitting.opened.entries()) {
    const time = { from: list.ts_ms, to: sitting.opened[i + 1]?.ts_ms ?? end };
    for (const host of list.sites) all.push({ key: `site ${siteName(host)}`, name: siteName(host), sign: siteSign(host), ...time });
    for (const exe of list.apps) {
      // The sites of a browser say more than its name.
      if (isBrowser(exe) && list.sites.length > 0) continue;
      all.push({ key: `app ${exe.toLowerCase()}`, name: named(exe), sign: appSign(exe, ""), ...time });
    }
  }
  const found: Thing[] = [];
  const last = new Map<string, Thing>();
  for (const thing of all.sort((a, b) => a.from - b.from)) {
    const before = last.get(thing.key);
    // The list comes a little later than the window.
    if (before && thing.from - before.to < SHORT_MS) {
      before.to = Math.max(before.to, thing.to);
      continue;
    }
    last.set(thing.key, thing);
    found.push(thing);
  }
  return found;
}

/** The blocks of the line: the attempts first, the rest around them. */
function cut(seen: Run[], bad: Run[], end: number): Piece[] {
  const piece = (run: Run, from: number, to: number): Piece => ({ run, from, to, more: 0, together: [], tries: [] });
  const red: Piece[] = [];
  for (const run of bad) {
    const last = red.at(-1);
    if (last && run.from < last.to) last.more += 1;
    else red.push(piece(run, run.from, Math.max(run.from + MINUTE, Math.min(end, run.from + ATTEMPT_MS))));
  }
  const line = [...red];
  for (const run of seen) {
    let from = run.from;
    for (const block of red) {
      if (!overlaps(block, { from, to: run.to })) continue;
      if (block.from > from) line.push(piece(run, from, block.from));
      from = block.to;
    }
    if (run.to > from) line.push(piece(run, from, run.to));
  }
  return line.sort((a, b) => a.from - b.from);
}
