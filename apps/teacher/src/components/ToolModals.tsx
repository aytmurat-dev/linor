import type { PowerAction } from "@linor/proto";
import { Button, Icon, Modal, t, TextField } from "@linor/ui-kit";
import { useState } from "react";
import type { LauncherInfo, PcInfo } from "../api";
import { ConfirmModal } from "./ConfirmModal";

/** The address as the computers want it; `undefined` when it is not one. */
export function siteUrl(text: string): string | undefined {
  const trimmed = text.trim();
  const url = /^[a-z][a-z0-9+.-]*:\/\//i.test(trimmed) ? trimmed : `https://${trimmed}`;
  if (trimmed === "" || !URL.canParse(url)) return undefined;
  const { protocol, href } = new URL(url);
  return ["http:", "https:"].includes(protocol) && href.length <= 2000 ? href : undefined;
}

export function SiteModal({ onOpen, onClose }: { onOpen: (url: string) => void; onClose: () => void }) {
  const [text, setText] = useState("");
  const url = siteUrl(text);
  return (
    <ConfirmModal
      title={t("tools.site")}
      action={t("tools.do_open")}
      disabled={url === undefined}
      onConfirm={() => url !== undefined && onOpen(url)}
      onClose={onClose}
    >
      <TextField
        label={t("tools.address")}
        placeholder="example.com"
        maxLength={2000}
        autoFocus
        value={text}
        onChange={setText}
        error={text.trim() !== "" && url === undefined ? t("tools.bad_address") : undefined}
      />
    </ConfirmModal>
  );
}

/** The programs that somebody in the room uses now, and on how many computers. */
export function openPrograms(pcs: PcInfo[]): { exe: string; count: number }[] {
  const active = pcs.flatMap((pc) => (pc.active ? [pc.active.exe] : []));
  // The desktop itself is not a program that can be closed.
  const list = [...new Set(active)].filter((exe) => exe !== "explorer.exe" && !exe.startsWith("linor-"));
  return list.sort().map((exe) => ({ exe, count: active.filter((x) => x === exe).length }));
}

const ITEM =
  "-mx-2.5 flex min-h-11 w-[calc(100%+1.25rem)] items-center justify-between gap-3 rounded-lg px-2.5 text-left font-bold hover:bg-sunk disabled:pointer-events-none disabled:opacity-45";
const PART = "mb-1 text-[0.9375rem] font-semibold text-muted";

/** Starts a program of the policy (7.5.2) or closes one that is in use (7.5.3). */
export function ProgramsModal({ launchers, pcs, onRun, onCloseProgram, onClose }: {
  /** Undefined until they are known. */
  launchers: LauncherInfo[] | undefined;
  pcs: PcInfo[];
  onRun: (id: string) => void;
  onCloseProgram: (exe: string) => void;
  onClose: () => void;
}) {
  const open = openPrograms(pcs);
  return (
    <Modal title={t("dock.program")} onClose={onClose}>
      <section aria-label={t("tools.run")}>
        <h3 className={PART}>{t("tools.do_run")}</h3>
        {launchers?.length === 0 && <p>{t("tools.no_launchers")}</p>}
        {launchers?.map((l) => (
          <button key={l.id} type="button" className={ITEM} onClick={() => onRun(l.id)}>
            {l.name}
            <Icon name="run" className="size-4.5" />
          </button>
        ))}
      </section>
      <section aria-label={t("tools.close")} className="mt-3 border-t border-line pt-3">
        <h3 className={PART}>{t("tools.do_close")}</h3>
        {open.length === 0 && <p>{t("tools.no_programs")}</p>}
        {open.map(({ exe, count }) => (
          <button key={exe} type="button" className={ITEM} onClick={() => onCloseProgram(exe)}>
            <span className="min-w-0 truncate">{exe}</span>
            <span className="shrink-0 text-sm text-muted">{t("apps.on_pcs", { count })}</span>
          </button>
        ))}
      </section>
    </Modal>
  );
}

export function SoundModal({ onMute, onClose }: { onMute: (on: boolean) => void; onClose: () => void }) {
  return (
    <Modal
      title={t("tools.sound")}
      onClose={onClose}
      footer={
        <>
          <Button icon="mute" onClick={() => onMute(true)}>
            {t("tools.mute")}
          </Button>
          <Button kind="secondary" icon="sound" onClick={() => onMute(false)}>
            {t("tools.unmute")}
          </Button>
        </>
      }
    >
      <p className="text-muted">{t("tools.sound_help")}</p>
    </Modal>
  );
}

const POWER: PowerAction[] = ["restart", "shutdown", "logoff"];

/** What to do with the computers; the question comes after it. */
export function PowerMenu({ onChoose, onClose }: { onChoose: (action: PowerAction) => void; onClose: () => void }) {
  return (
    <Modal title={t("power.title")} onClose={onClose}>
      <p className="mb-2 text-muted">{t("power.help")}</p>
      {POWER.map((action) => (
        <button key={action} type="button" className={ITEM} onClick={() => onChoose(action)}>
          {t(`power.do_${action}`)}
        </button>
      ))}
    </Modal>
  );
}
