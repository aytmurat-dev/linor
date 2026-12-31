import type { PowerAction } from "@linor/proto";
import { errorText, Icon, ModalPlace, t, type IconName, type TextKey } from "@linor/ui-kit";
import { useRef, useState, type ReactNode } from "react";
import * as api from "../api";
import { micStop } from "../mic";
import { programName } from "../programs";
import { lockScreens, talk, useStore } from "../store";
import { MessageModal, PowerModal, ShowModal } from "./ActionModals";
import type { Act } from "./LessonParts";
import { PowerMenu, ProgramsModal, SiteModal } from "./ToolModals";
import { WallpaperModal } from "./WallpaperModal";

/** Time for students to save their work after the notice on their screen. */
export const POWER_DELAY_S = 30;

type Sheet = "show" | "message" | "site" | "program" | "power" | "wallpaper";
interface Tool {
  icon: IconName;
  text: TextKey;
  /** It holds now for all the chosen computers. */
  on?: boolean;
  color?: string;
  go?: () => void;
  sheet?: Sheet;
  /** For one computer only. */
  single?: boolean;
  /** For the whole room, whatever is chosen. */
  room?: boolean;
  /** Begins a group. */
  first?: boolean;
}

/** All that is done with the chosen computers. Without them the tools rest. */
export function Rail({ snapshot, chosen, watched = false, launchers, onLaunchers, send }: {
  snapshot: api.RoomSnapshot;
  /** The chosen computers, also those that take no commands now. */
  chosen: api.PcInfo[];
  /** In the window that shows the screen of the chosen computer already. */
  watched?: boolean;
  launchers: api.LauncherInfo[] | undefined;
  /** The list of the programs is needed. */
  onLaunchers: () => void;
  send: Act;
}) {
  const run = useStore((s) => s.run);
  /** `at`: how far from the top its button is. */
  const [open, setOpen] = useState<{ sheet: Sheet; at: number }>();
  const [power, setPower] = useState<PowerAction>();
  const sending = useRef<typeof open>(undefined);
  const { demo, lesson } = snapshot;
  const mine = lesson?.mine === true;
  const pcs = mine ? chosen.filter((pc) => pc.in_lesson) : [];
  const count = pcs.length;
  const one = count === 1 ? pcs[0] : undefined;
  // "All" is also for the computers that come later; a single one is meant itself.
  const targets: api.Targets = count > 1 && count === snapshot.pcs.filter((pc) => pc.in_lesson).length ? "all" : pcs.map((pc) => pc.agent_pk);
  const all = (has: (pc: api.PcInfo) => boolean) => count > 0 && pcs.every(has);
  const whom = one ? (one.student?.name ?? one.pc_name) : t("rail.for", { count });

  const close = () => {
    setOpen(undefined);
    setPower(undefined);
  };
  const toggle = (sheet: Sheet, button: HTMLElement) => {
    close();
    if (open?.sheet === sheet) return;
    setOpen({ sheet, at: button.parentElement?.offsetTop ?? 0 });
    if (sheet === "program") onLaunchers();
  };
  /** The sheet stays until the command has worked, so a refusal does not lose what is typed. */
  const sheetSend = async (action: () => Promise<api.ActionResult[]>, tell: (count: number) => string) => {
    // A second click must not send it again.
    if (sending.current === open) return;
    sending.current = open;
    if (await send(action, tell)) setOpen((now) => (now === open ? undefined : now));
    sending.current = undefined;
  };
  const show = (mode: api.DemoMode) => {
    close();
    void run(async () => {
      if (demo) await api.demoStop();
      const refused = (await api.demoStart(targets, mode)).filter((r) => r.error !== null);
      if (refused.length > 0) await send(() => Promise.resolve(refused));
    });
  };
  const talks = snapshot.audio && all((pc) => pc.hears);
  const shows = demo !== null && all((pc) => pc.watches);
  const mute = !all((pc) => pc.muted);
  const view = (control: boolean) => one && void run(() => api.viewWindow(one.agent_pk, control));

  const tools: Tool[] = [
    { icon: "lock", text: "rail.lock", on: all((pc) => pc.locked), color: "bg-sun text-ink", go: () => void send(() => lockScreens(targets), (n) => t("rail.locked", { count: n })) },
    { icon: "unlock", text: "rail.unlock", go: () => void send(() => api.lockSet(targets, { on: false, text: "" }), (n) => t("rail.unlocked", { count: n })) },
    shows
      ? { icon: "show", text: "rail.show_stop", on: true, color: "bg-link text-white", go: () => void run(api.demoStop) }
      : { icon: "show", text: "band.show", sheet: "show" },
    {
      icon: "mic",
      text: talks ? "audio.stop" : "audio.button",
      on: talks,
      go: () => void run(() => (talks ? micStop() : talk(targets))),
    },
    { icon: "message", text: "msg.dialog_title", sheet: "message", first: true },
    { icon: "site", text: "tools.site", sheet: "site" },
    { icon: "run", text: "tools.run", sheet: "program" },
    {
      icon: mute ? "mute" : "sound",
      text: mute ? "tools.mute" : "tools.unmute",
      go: () => void send(() => api.soundMute(targets, mute), (n) => t(mute ? "tools.muted" : "tools.unmuted", { count: n })),
    },
    ...(watched
      ? []
      : ([
          { icon: "eye", text: "view.open", single: true, first: true, go: () => view(false) },
          { icon: "cursor", text: "rail.control", single: true, go: () => view(true) },
        ] satisfies Tool[])),
    { icon: "power", text: "power.menu", sheet: "power", first: true },
    ...(watched ? [] : ([{ icon: "picture", text: "wallpaper.title", sheet: "wallpaper", room: true, first: true }] satisfies Tool[])),
  ];
  const why = (tool: Tool): string => {
    if (!mine) return errorText("no_lesson");
    if (tool.room) return "";
    if (chosen.length === 0) return t("rail.pick");
    if (count === 0) return t(chosen.every((pc) => !pc.online) ? "rail.off" : "rail.outside");
    return tool.single && count !== 1 ? t("rail.pick_one") : "";
  };
  const sheets: Record<Sheet, ReactNode> = {
    wallpaper: <WallpaperModal onClose={close} />,
    show: (
      <ShowModal
        whom={whom}
        locked={pcs.filter((pc) => pc.locked).length}
        others={snapshot.pcs.some((pc) => pc.locked && !pcs.includes(pc))}
        onShow={show}
        onClose={close}
      />
    ),
    message: (
      <MessageModal
        whom={whom}
        onSend={(text, duration) => void sheetSend(() => api.msgSend(targets, text, duration), (n) => t("msg.sent", { count: n }))}
        onClose={close}
      />
    ),
    site: <SiteModal whom={whom} onOpen={(url) => void sheetSend(() => api.siteOpen(targets, url), (n) => t("tools.site_opened", { site: new URL(url).host, count: n }))} onClose={close} />,
    program: (
      <ProgramsModal
        whom={whom}
        launchers={launchers}
        pcs={pcs}
        onRun={(id) => void sheetSend(
            () => api.appRun(targets, id),
            (n) => t("tools.ran", { name: launchers?.find((l) => l.id === id)?.name ?? "", count: n }),
          )}
        onCloseProgram={(exe) => void sheetSend(
            () => api.appClose(targets, exe),
            (n) => t("tools.closed", { name: programName(exe, launchers ?? []), count: n }),
          )}
        onClose={close}
      />
    ),
    power:
      power === undefined ? (
        <PowerMenu whom={whom} onChoose={setPower} onClose={close} />
      ) : (
        <PowerModal
          action={power}
          count={count}
          onSend={() => void sheetSend(() => api.powerSend(targets, power, POWER_DELAY_S), (n) => t(`power.sent_${power}`, { count: n }))}
          onClose={close}
        />
      ),
  };
  return (
    <div
      role="toolbar"
      aria-label={t("rail.label")}
      aria-orientation="vertical"
      data-pops
      className="relative z-10 flex w-16 shrink-0 flex-col gap-px bg-white px-2.5 pt-3.5 pb-2.5"
    >
      {tools.map((tool) => {
        const reason = why(tool);
        const opened = tool.sheet !== undefined && open?.sheet === tool.sheet;
        const name = t(tool.text);
        return (
          <div key={tool.icon === "sound" ? "mute" : tool.icon} className={`group/tool relative ${tool.first ? "mt-1.5 border-t border-line pt-1.5" : ""}`}>
            <button
              type="button"
              aria-label={name}
              aria-description={reason || undefined}
              aria-pressed={tool.on}
              aria-expanded={tool.sheet && opened}
              disabled={reason !== ""}
              onClick={(e) => {
                if (tool.sheet) return toggle(tool.sheet, e.currentTarget);
                close();
                tool.go?.();
              }}
              className={`flex size-11 items-center justify-center rounded-md transition-colors disabled:opacity-35 [@media(max-height:47.5rem)]:h-9 [@media(max-height:39rem)]:h-7 ${
                tool.on ? (tool.color ?? "bg-ink text-white") : opened ? "bg-sunk" : "hover:not-disabled:bg-sunk"
              }`}
            >
              <Icon name={tool.icon} className="size-5.75" />
            </button>
            {!opened && (
              <span
                aria-hidden
                className="pointer-events-none invisible absolute bottom-5.5 left-[calc(100%+0.75rem)] translate-y-1/2 rounded-md bg-ink px-3 py-2 text-[0.9375rem] leading-tight font-bold whitespace-nowrap text-white opacity-0 transition-opacity group-hover/tool:visible group-hover/tool:opacity-100 group-has-focus-visible/tool:visible group-has-focus-visible/tool:opacity-100"
              >
                {name}
                {reason !== "" && <span className="block text-sm font-medium text-[#c9cad2]">{reason}</span>}
              </span>
            )}
          </div>
        );
      })}
      {open && (count > 0 || (mine && open.sheet === "wallpaper")) && (
        <div className="pointer-events-none absolute inset-y-2 left-full ml-2 flex flex-col *:last:pointer-events-auto *:last:shrink-0">
          {/* Gives way where the sheet is too tall to stand beside its button. */}
          <span className="min-h-0 shrink" style={{ height: Math.max(0, open.at - 8) }} />
          <ModalPlace value="beside">{sheets[open.sheet]}</ModalPlace>
        </div>
      )}
    </div>
  );
}
