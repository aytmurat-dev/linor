import { SelectField, t, TextField } from "@linor/ui-kit";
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

/** One choice from a list, or a text when the list is empty. */
function ChoiceModal({ title, action, label, empty, options, onChoose, onClose }: {
  title: string;
  action: string;
  label: string;
  empty: string;
  options: { value: string; text: string }[];
  onChoose: (value: string) => void;
  onClose: () => void;
}) {
  const [chosen, setValue] = useState<string>();
  // The list lives: what is sent is what the window shows.
  const value = options.find((o) => o.value === chosen)?.value ?? options[0]?.value ?? "";
  return (
    <ConfirmModal title={title} action={action} disabled={value === ""} onConfirm={() => onChoose(value)} onClose={onClose}>
      {options.length === 0 ? (
        <p className="text-muted">{empty}</p>
      ) : (
        <SelectField label={label} value={value} onChange={setValue} options={options} />
      )}
    </ConfirmModal>
  );
}

/** Starts a program of the policy (7.5.2). */
export function RunModal({ launchers, onRun, onClose }: {
  launchers: LauncherInfo[];
  onRun: (id: string) => void;
  onClose: () => void;
}) {
  return (
    <ChoiceModal
      title={t("tools.run")}
      action={t("tools.do_run")}
      label={t("tools.program")}
      empty={t("tools.no_launchers")}
      options={launchers.map((l) => ({ value: l.id, text: l.name }))}
      onChoose={onRun}
      onClose={onClose}
    />
  );
}

/** Closes a program that somebody in the room uses now (7.5.3). */
export function CloseModal({ pcs, onClose, onCloseProgram }: {
  pcs: PcInfo[];
  onClose: () => void;
  onCloseProgram: (exe: string) => void;
}) {
  const active = pcs.flatMap((pc) => (pc.active ? [pc.active.exe] : []));
  // The desktop itself is not a program that can be closed.
  const list = [...new Set(active)].filter((exe) => exe !== "explorer.exe" && !exe.startsWith("linor-"));
  const count = (exe: string) => active.filter((x) => x === exe).length;
  return (
    <ChoiceModal
      title={t("tools.close")}
      action={t("tools.do_close")}
      label={t("tools.program")}
      empty={t("tools.no_programs")}
      options={list.sort().map((exe) => ({ value: exe, text: `${exe} (${count(exe)})` }))}
      onChoose={onCloseProgram}
      onClose={onClose}
    />
  );
}
