import { Button, errorText, Icon, Pop, t, type IconName } from "@linor/ui-kit";
import type { KeyboardEvent, ReactNode } from "react";
import type { ExamInfo, LauncherInfo, PcInfo, QuizInfo } from "../api";
import { usePictures } from "../pictures";
import { inUse, programName } from "../programs";
import { busyText, letter, mark } from "../text";
import { CutName } from "./ClassGrid";

export type CardState = "offline" | "error" | "busy" | "locked" | "online";

export function cardState(pc: PcInfo): CardState {
  if (!pc.online) return "offline";
  if (pc.error !== null) return "error";
  if (pc.busy_owner !== null) return "busy";
  return pc.locked ? "locked" : "online";
}

/** What the teacher can do about it at once. */
export type Help = "relock" | "restart" | "history" | "assign";
export interface PcNote {
  /** Its words: `problem.<code>`, `_help` what to do, and `_short` for the card. */
  code: PcInfo["problems"][number] | "exam" | "memory" | "memory_full" | "clock" | "disk";
  tone: "bad" | "care";
  help?: Help;
}

const HELP: Partial<Record<PcInfo["problems"][number], Help>> = {
  lock: "relock",
  helper: "restart",
  ui: "restart",
  dns_closed: "restart",
  dns_adapter: "restart",
  window: "history",
  desktop: "history",
  no_student: "assign",
};

/** The lesson goes on without a loss; the administrator has something to do. */
const MILD: PcInfo["problems"] = ["student_admin", "group_policy"];

/** Everything that is wrong with this computer, the worst first. */
export function pcNotes(pc: PcInfo, exam: ExamInfo | null = null): PcNote[] {
  if (!pc.online) return [];
  const all: (PcNote | false)[] = [
    // Its rules are not in force there (7.9.3).
    exam?.ended_ms === null &&
      pc.connected &&
      (pc.layer_error !== null || pc.partial.includes("mode")) && { tone: "bad", code: "exam" },
    ...pc.problems
      .filter((code) => !MILD.includes(code))
      .map((code): PcNote => {
        const help = HELP[code];
        return { tone: "bad", code, ...(help && { help }) };
      }),
    pc.overlay === "critical" && { tone: "bad", code: "memory_full" },
    pc.clock_bad && { tone: "care", code: "clock" },
    pc.overlay === "warning" && { tone: "care", code: "memory", help: "restart" },
    pc.disk_low && { tone: "care", code: "disk" },
    ...MILD.filter((code) => pc.problems.includes(code)).map((code): PcNote => ({ tone: "care", code })),
  ];
  return all.filter((note) => note !== false);
}

/** The violations of an exam that runs. */
const faultsOf = (exam: ExamInfo | null, pc: PcInfo) =>
  exam?.ended_ms === null ? exam.violations.filter((v) => v.agent_pk === pc.agent_pk) : [];

/** The computer or what stands in its way, instead of the picture. */
function dark(pc: PcInfo, state: CardState): IconName | undefined {
  if (state === "offline") return "room";
  if (state === "error") return "warn";
  if (state === "busy") return pc.busy_owner === "maintenance" ? "refresh" : "person";
  return pc.connected && pc.user === null ? "person" : undefined;
}

/** What the student does now, or why nothing is seen. */
export function doing(pc: PcInfo, exam: ExamInfo | null, launchers: LauncherInfo[], programs = true): string {
  const state = cardState(pc);
  if (state === "offline") return t("tile.off");
  if (state === "error") return errorText(pc.error ?? "");
  if (state === "busy") return busyText(pc.busy_owner ?? "", "pc");
  if (state === "locked") return t("tile.locked");
  if (pc.watches) return t("tile.watches");
  const wrong = exam?.ended_ms === null && exam.wrong.includes(pc.agent_pk);
  const active = inUse(pc);
  const name = active && programName(active.exe, launchers);
  if (wrong && name !== null) return t("exam.opened", { name });
  const worst = pcNotes(pc, exam)[0];
  // Many computers may have no extension: what the student does is of more use there.
  if (worst && worst.code !== "extension") return t(`problem.${worst.code}_short`);
  if (pc.user === null) return pc.connected ? t("tile.no_user") : "";
  if (!pc.in_lesson) return t("tile.outside");
  return programs ? (name ?? t("tile.desktop")) : "";
}

/** Comes down over the screen and goes up again. */
function Cover({ on, color, icon, delay }: { on: boolean; color: string; icon: IconName; delay: number }) {
  return (
    <span
      aria-hidden
      className={`absolute -inset-px flex items-center justify-center transition-[clip-path] duration-300 ease-[cubic-bezier(.16,1,.3,1)] ${color}`}
      style={{ clipPath: on ? "inset(0 0 0 0)" : "inset(0 0 100% 0)", transitionDelay: `${delay}ms` }}
    >
      <Icon name={icon} className="size-8.5" />
    </span>
  );
}

/** The last small picture of the screen (4.2.7, 4.2.8). */
function Picture({ pc }: { pc: PcInfo }) {
  const url = usePictures((pictures) => pictures[pc.agent_pk]);
  if (url === undefined) return null;
  return (
    <img
      src={url}
      alt=""
      draggable={false}
      className={`h-full w-full object-contain ${pc.picture_old || !pc.connected ? "opacity-35" : ""}`}
    />
  );
}

/** The answer of the student to the question on the screens. */
function Answer({ quiz, pk }: { quiz: QuizInfo; pk: string }) {
  const answer = quiz.answers[pk];
  if (answer === undefined)
    return <span className="animate-pop bg-white px-2.5 py-1.5 text-sm leading-none font-extrabold">{t("quiz.thinking")}</span>;
  const { correct } = quiz.question;
  const color = correct === null ? "bg-link" : answer === correct ? "bg-green" : "bg-pink";
  return (
    <span className={`min-w-10 animate-pop px-2.5 pt-1.5 pb-1.25 text-center text-3xl leading-none font-extrabold text-white ${color}`}>
      <span aria-hidden>{letter(answer)}</span>
      <span className="sr-only">{t("quiz.card", { option: letter(answer) }) + mark(correct, answer)}</span>
    </span>
  );
}

/** What the tile shows besides the screen, and how it behaves. */
export interface TileLook {
  app: boolean;
  site: boolean;
  /** The screen under the mouse becomes larger. */
  lens: boolean;
}

const BADGE = "flex h-7 min-w-7 items-center justify-center rounded-lg";
/** The lower edge of the picture: the tile is a container, and the picture is 16:9. */
const UNDER = "top-[calc(56.25cqw+6px)]";
const OVER = "bottom-[calc(100%-56.25cqw+34px)]";

/** The screen of one computer and who works there. */
export function PcCard({ pc, quiz = null, exam = null, launchers = [], look, selected, aimed = false, at = 0, rows = 1, seen = false, open, drag, onPick, onView, onKeyDown, onOpen, onHelp, onSites }: {
  pc: PcInfo;
  quiz?: QuizInfo | null;
  exam?: ExamInfo | null;
  launchers?: LauncherInfo[];
  look: TileLook;
  selected: boolean;
  /** Another tile is held over this one. */
  aimed?: boolean;
  /** Its number in the grid of six, and the rows of the grid. */
  at?: number;
  rows?: number;
  /** The teacher has looked at the raised hand. */
  seen?: boolean;
  /** The sheet that is open on this tile. */
  open?: "sites" | "notes" | undefined;
  /** What makes the tile movable. */
  drag?: object | undefined;
  onPick: () => void;
  onView?: (() => void) | undefined;
  onKeyDown?: (e: KeyboardEvent) => void;
  onOpen: (sheet: "sites" | "notes" | undefined) => void;
  onHelp: (help: Help) => void;
  onSites: () => void;
}) {
  const state = cardState(pc);
  const [column, row] = [at % 6, Math.floor(at / 6)];
  const instead = dark(pc, state);
  const asked = quiz?.running === true && state !== "offline";
  const notes = pcNotes(pc, exam);
  const faults = faultsOf(exam, pc);
  const wrong = exam?.ended_ms === null && exam.wrong.includes(pc.agent_pk);
  const text = doing(pc, exam, launchers, look.app);
  const plain = state === "online" && !pc.watches && instead === undefined;
  const front = look.site && plain && !asked ? pc.site : null;
  const hosts = front === null ? [] : [front, ...pc.sites.filter((host) => host !== front)];
  const name = pc.student?.name ?? "";
  const cut = name.indexOf(" ");
  const origin = `${column === 0 ? "left" : column === 5 ? "right" : "center"} ${row === 0 ? "top" : "center"}`;
  const delay = Math.round(Math.hypot(row * 1.6 + 1, column) * 34);
  const place = `absolute z-8 text-[0.9375rem] ${column < 3 ? "left-0" : "right-0"} ${rows < 2 || row < rows - 1 ? UNDER : OVER}`;
  // The colour is of the words that are shown.
  const note = notes[0] && t(`problem.${notes[0].code}_short`) === text ? notes[0] : undefined;
  const worst = notes[0] && t(`problem.${notes[0].code}`);
  const bad = (wrong && state === "online") || note?.tone === "bad" || state === "error";
  const tone = bad ? "font-bold text-danger" : note ? "font-bold text-warn" : "text-muted";
  const hint = [name, pc.pc_name, note ? worst : text, pc.active?.title, hosts.join(", "), pc.frozen && t("pc.frozen"), drag && t("tile.move_hint")];
  const badge = (color: string, icon: IconName, title: string): ReactNode => (
    <span title={title} className={`${BADGE} ${color}`}>
      <Icon name={icon} className="size-4.5" />
      <span className="sr-only">{title}</span>
    </span>
  );
  return (
    <div
      data-state={state}
      {...(open ? {} : drag)}
      className={`group/tile @container relative min-w-0 ${open ? "z-6" : look.lens ? "hover:z-4" : ""}`}
    >
      <button
        type="button"
        data-pk={pc.agent_pk}
        aria-pressed={selected}
        aria-label={[pc.pc_name, name, text].filter((x) => x !== "").join(", ")}
        title={hint.filter(Boolean).join("\n")}
        onClick={onPick}
        onDoubleClick={onView}
        onKeyDown={onKeyDown}
        className="peer absolute inset-0 rounded-sm"
      />
      <div
        className={`pointer-events-none relative aspect-video rounded-sm bg-[#2a2b35] outline-3 outline-offset-3 transition-[transform,outline-color] duration-200 ease-[cubic-bezier(.16,1,.3,1)] ${
          aimed ? "outline-4 outline-sun" : selected ? "outline-ink" : "outline-transparent group-hover/tile:outline-line"
        } ${look.lens && !open ? "group-hover/tile:scale-210 group-hover/tile:shadow-pop" : ""}`}
        style={{ transformOrigin: origin }}
      >
        <span className={`absolute inset-0 overflow-hidden rounded-sm ${instead ? "bg-[#0b0b0e]" : ""}`}>
          {instead === undefined ? (
            <Picture pc={pc} />
          ) : (
            <span className="flex h-full items-center justify-center text-[#a9aab3]">
              <Icon name={instead} className="w-[30%] max-w-18 stroke-[1.6]" />
            </span>
          )}
          <Cover on={state === "online" && pc.watches} color="bg-link text-white" icon="show" delay={delay} />
          <Cover on={state === "locked"} color="bg-sun text-ink" icon="lock" delay={delay} />
        </span>
        {hosts.length > 0 && (
          <span className="absolute inset-x-0 bottom-0 flex items-end gap-px text-sm font-bold @max-[9.4rem]:text-[0.78rem]">
            <span className="flex h-6.5 min-w-0 items-center gap-1.5 bg-ink pr-2.25 pl-1.75 text-white @max-[9.4rem]:h-5.5">
              <Icon name="web" className="size-3.75 @max-[9.4rem]:hidden" />
              <span className="truncate">{front}</span>
            </span>
            {hosts.length > 1 && (
              <button
                type="button"
                aria-expanded={open === "sites"}
                aria-label={t("tile.more_sites", { count: hosts.length - 1 })}
                title={t("tile.more_sites", { count: hosts.length - 1 })}
                onClick={() => onOpen(open === "sites" ? undefined : "sites")}
                className="pointer-events-auto h-6.5 min-w-7.5 bg-sun px-1.75 font-extrabold text-ink @max-[9.4rem]:h-5.5"
              >
                +{hosts.length - 1}
              </button>
            )}
          </span>
        )}
        {asked && (
          <span className="absolute bottom-0 left-0 flex">
            <Answer quiz={quiz} pk={pc.agent_pk} />
          </span>
        )}
      </div>
      <div className="pointer-events-none relative mt-2">
        <span className="block leading-tight font-bold @max-[9.4rem]:text-[0.9rem]">
          {name === "" ? (
            <CutName text={pc.pc_name} />
          ) : cut < 0 ? (
            <span className="block truncate">{name}</span>
          ) : (
            <span className="flex whitespace-pre">
              <span className="truncate">{name.slice(0, cut)}</span>
              {/* The first name becomes a letter where the place is small. */}
              <span className={`max-w-[65%] truncate whitespace-pre! ${name.length > 21 ? "@max-[15rem]:hidden" : "@max-[10.6rem]:hidden"}`}>{name.slice(cut)}</span>
              <span aria-hidden className={`hidden ${name.length > 21 ? "@max-[15rem]:inline" : "@max-[10.6rem]:inline"}`}>{` ${name[cut + 1] ?? ""}.`}</span>
            </span>
          )}
        </span>
        <span className="block min-h-5 text-sm leading-snug text-muted @max-[9.4rem]:text-[0.8rem]">
          {name !== "" && <CutName text={pc.pc_name} />}
          <span className={`flex items-center gap-1.5 ${tone}`}>
            <span className="truncate">{text}</span>
            {pc.muted && state !== "offline" && (
              <span title={t("pc.muted")} className="text-ink">
                <Icon name="mute" className="size-3.75" />
              </span>
            )}
          </span>
        </span>
      </div>
      <span className="pointer-events-none absolute -top-2.25 -right-2 z-2 flex gap-1 *:pointer-events-auto">
        {pc.path === "net" && state !== "offline" && badge("bg-link-soft text-link", "wifi", t("net.path_net"))}
        {faults.length > 0 && (
          <span title={t("exam.violations_count", { count: faults.length })} className={`${BADGE} bg-danger px-1.5 font-extrabold text-white`}>
            {faults.length}
          </span>
        )}
        {notes.length > 0 && (
          <button
            type="button"
            aria-expanded={open === "notes"}
            aria-label={`${pc.pc_name}: ${worst ?? ""}`}
            title={worst}
            onClick={() => onOpen(open === "notes" ? undefined : "notes")}
            className={`${BADGE} ${notes[0]?.tone === "bad" ? "bg-danger text-white" : "bg-sun text-ink"}`}
          >
            <Icon name="warn" className="size-4.5" />
          </button>
        )}
        {selected && (
          <span className={`${BADGE} pointer-events-none! animate-pop bg-ink text-white`}>
            <Icon name="check" className="size-4.25 stroke-3" />
          </span>
        )}
      </span>
      {pc.hand_ms !== null && (
        <>
          {!seen && <span aria-hidden className="hand-call pointer-events-none absolute -inset-x-1.25 -top-1.25 aspect-video rounded-md border-3 border-sun" />}
          <button
            type="button"
            title={t("hand.notice", { name: name || pc.pc_name })}
            aria-label={t("hand.notice", { name: name || pc.pc_name })}
            onClick={onPick}
            className={`absolute -top-3.5 -left-2.5 z-3 flex size-11.5 items-center justify-center rounded-md border-2 border-ink bg-sun @max-[9.4rem]:size-9 ${seen ? "" : "hand-up"}`}
          >
            <Icon name="hand" className="size-6.75 @max-[9.4rem]:size-5" />
          </button>
        </>
      )}
      {open === "sites" && hosts.length > 1 && (
        <Pop title={t("tile.sites", { count: hosts.length })} onClose={() => onOpen(undefined)} className={`w-66 ${place}`}>
          <ul className="mb-3">
            {hosts.map((host, i) => (
              <li key={host} className="flex items-baseline gap-2.5 border-t border-line py-1.75">
                <span className={`min-w-0 flex-1 break-words select-text ${i === 0 ? "font-bold" : ""}`}>{host}</span>
                {i === 0 && <span className="text-sm text-muted">{t("tile.on_screen")}</span>}
              </li>
            ))}
          </ul>
          <Button kind="secondary" small onClick={onSites}>
            {t("tile.to_sites")}
          </Button>
        </Pop>
      )}
      {open === "notes" && worst !== undefined && (
        <Pop title={worst} onClose={() => onOpen(undefined)} className={`w-71.5 ${place}`}>
          <ul>
            {notes.map(({ code, help }, i) => (
              <li key={code} className={i === 0 ? "" : "mt-3 border-t border-line pt-3"}>
                {i > 0 && <strong>{t(`problem.${code}`)}</strong>}
                <p>{t(`problem.${code}_help`)}</p>
                {help && (
                  <Button kind="secondary" small className="mt-2" onClick={() => onHelp(help)}>
                    {t(`tile.do_${help}`)}
                  </Button>
                )}
              </li>
            ))}
          </ul>
        </Pop>
      )}
    </div>
  );
}
