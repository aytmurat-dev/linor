import { t } from "@linor/ui-kit";
import { useState, type ReactNode } from "react";
import type { FreezeSetArgs } from "../api";
import { ConfirmModal } from "./ConfirmModal";
import { SelectField } from "./SelectField";

/** What the administrator confirms before the first freeze (3.7.3). */
const CHECKLIST = ["windows", "programs", "student", "bios", "tested"] as const;
const MAX_BOOTS = 10;

function Check({ label, on, onChange }: {
  label: ReactNode;
  on: boolean;
  onChange: (on: boolean) => void;
}) {
  return (
    <label className="flex items-center gap-2 py-0.5">
      <input type="checkbox" checked={on} onChange={(e) => onChange(e.target.checked)} />
      {label}
    </label>
  );
}

function RebootCheck({ on, onChange }: { on: boolean; onChange: (on: boolean) => void }) {
  return (
    <div className="mt-4">
      <Check label={t("freeze.reboot_now")} on={on} onChange={onChange} />
      <p className="text-xs text-muted">{t("freeze.reboot_hint")}</p>
    </div>
  );
}

interface Props {
  count: number;
  onSend: (args: FreezeSetArgs) => void;
  onClose: () => void;
}

export function FreezeModal({ count, first, onSend, onClose }: Props & { first: boolean }) {
  const [done, setDone] = useState<string[]>([]);
  const [reboot, setReboot] = useState(false);
  return (
    <ConfirmModal
      title={t("freeze.freeze")}
      action={t("freeze.freeze")}
      disabled={first && done.length < CHECKLIST.length}
      onConfirm={() => onSend({ mode: "frozen", thaw_boots: 0, reboot })}
      onClose={onClose}
    >
      <p className="mb-2 font-medium">{t("freeze.count", { count })}</p>
      <p>{t("freeze.freeze_text")}</p>
      {first && (
        <fieldset className="mt-4 rounded-md border border-line p-3">
          <legend className="px-1 font-medium">{t("freeze.checklist.title")}</legend>
          {CHECKLIST.map((item) => (
            <Check
              key={item}
              label={t(`freeze.checklist.${item}`)}
              on={done.includes(item)}
              onChange={(on) => setDone(on ? [...done, item] : done.filter((x) => x !== item))}
            />
          ))}
        </fieldset>
      )}
      <RebootCheck on={reboot} onChange={setReboot} />
    </ConfirmModal>
  );
}

export function ThawModal({ count, onSend, onClose }: Props) {
  const [boots, setBoots] = useState("1");
  const [reboot, setReboot] = useState(false);
  const counted = Array.from({ length: MAX_BOOTS }, (_, i) => ({
    value: String(i + 1),
    text: t("freeze.boots_option", { count: i + 1 }),
  }));
  return (
    <ConfirmModal
      title={t("freeze.thaw")}
      action={t("freeze.thaw")}
      danger
      onConfirm={() => onSend({ mode: "thawed", thaw_boots: Number(boots), reboot })}
      onClose={onClose}
    >
      <p className="mb-2 font-medium">{t("freeze.count", { count })}</p>
      <p className="mb-4">{t("freeze.thaw_text")}</p>
      <SelectField
        label={t("freeze.boots_label")}
        value={boots}
        onChange={setBoots}
        options={[...counted, { value: "0", text: t("freeze.boots_forever") }]}
      />
      <RebootCheck on={reboot} onChange={setReboot} />
      <p className="mt-4 rounded-md bg-ground p-3 text-xs">{t("freeze.update_hint")}</p>
    </ConfirmModal>
  );
}

export function RestartModal({ count, onSend, onClose }: {
  count: number;
  onSend: () => void;
  onClose: () => void;
}) {
  return (
    <ConfirmModal
      title={t("freeze.restart")}
      action={t("freeze.restart")}
      danger
      onConfirm={onSend}
      onClose={onClose}
    >
      <p className="mb-2 font-medium">{t("freeze.count", { count })}</p>
      <p>{t("freeze.restart_text")}</p>
    </ConfirmModal>
  );
}
