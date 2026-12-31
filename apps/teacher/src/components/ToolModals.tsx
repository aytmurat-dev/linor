import type { PowerAction } from "@linor/proto";
import { Button, Icon, Modal, t, TextField } from "@linor/ui-kit";
import { useState } from "react";
import type { LauncherInfo, PcInfo } from "../api";
import { inUse, programName } from "../programs";
import { CloseProgramModal, Whom } from "./ActionModals";
import { ConfirmModal } from "./ConfirmModal";

/** The address as the computers want it; `undefined` when it is not one. */
export function siteUrl(text: string): string | undefined {
  const trimmed = text.trim();
  const url = /^[a-z][a-z0-9+.-]*:\/\//i.test(trimmed) ? trimmed : `https://${trimmed}`;
  if (trimmed === "" || !URL.canParse(url)) return undefined;
  const { protocol, href } = new URL(url);
  return ["http:", "https:"].includes(protocol) && href.length <= 2000 ? href : undefined;
}

export function SiteModal({ whom, onOpen, onClose }: { whom?: string; onOpen: (url: string) => void; onClose: () => void }) {
  const [text, setText] = useState("");
  const url = siteUrl(text);
  return (
    <ConfirmModal
      title={t("tools.site_title")}
      action={t("tools.do_open")}
      disabled={url === undefined}
      onConfirm={() => url !== undefined && onOpen(url)}
      onClose={onClose}
    >
      <Whom text={whom} />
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
  const active = pcs.flatMap((pc) => inUse(pc)?.exe ?? []);
  return [...new Set(active)].sort().map((exe) => ({ exe, count: active.filter((x) => x === exe).length }));
}

const ITEM =
  "flex min-h-11 w-full items-center justify-between gap-3 border-b border-line px-2.5 text-left font-bold hover:bg-sunk disabled:pointer-events-none disabled:opacity-45";
const PART = "mb-1 text-[0.9375rem] font-semibold text-muted";

/** Starts a program of the policy (7.5.2) or closes one that is in use (7.5.3). */
export function ProgramsModal({ whom, launchers, pcs, onRun, onCloseProgram, onClose }: {
  whom?: string;
  /** Undefined until they are known. */
  launchers: LauncherInfo[] | undefined;
  pcs: PcInfo[];
  onRun: (id: string) => void;
  onCloseProgram: (exe: string) => void;
  onClose: () => void;
}) {
  const [closing, setClosing] = useState<string>();
  const open = openPrograms(pcs);
  const named = (exe: string) => programName(exe, launchers ?? []);
  if (closing !== undefined)
    return <CloseProgramModal name={named(closing)} onSend={() => onCloseProgram(closing)} onClose={onClose} />;
  return (
    <Modal
      title={t("tools.run")}
      onClose={onClose}
      footer={
        <Button kind="secondary" onClick={onClose}>
          {t("common.close")}
        </Button>
      }
    >
      <Whom text={whom} />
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
      <section aria-label={t("tools.close")} className="mt-5">
        <h3 className={PART}>{t("tools.do_close")}</h3>
        {open.length === 0 && <p>{t("tools.no_programs")}</p>}
        {open.map(({ exe, count }) => (
          <button key={exe} type="button" className={ITEM} onClick={() => setClosing(exe)}>
            <span className="min-w-0 truncate" title={exe}>{named(exe)}</span>
            <span className="shrink-0 text-sm text-muted">{t("apps.on_pcs", { count })}</span>
          </button>
        ))}
      </section>
    </Modal>
  );
}

const POWER: PowerAction[] = ["restart", "shutdown", "logoff"];

/** What to do with the computers; the question comes after it. */
export function PowerMenu({ whom, onChoose, onClose }: { whom?: string; onChoose: (action: PowerAction) => void; onClose: () => void }) {
  return (
    <Modal title={t("power.title")} onClose={onClose}>
      <p className="mb-2 text-muted">{whom === undefined ? t("power.help") : `${whom}. ${t("power.help")}`}</p>
      {POWER.map((action) => (
        <button key={action} type="button" className={ITEM} onClick={() => onChoose(action)}>
          {t(`power.do_${action}`)}
        </button>
      ))}
    </Modal>
  );
}
