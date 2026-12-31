import { SelectField, t } from "@linor/ui-kit";
import { useState } from "react";
import type { FreezeSetArgs } from "../api";
import { Check } from "./Check";
import { ConfirmModal } from "./ConfirmModal";

/** What the administrator confirms before the first freeze (3.7.3). */
export const CHECKLIST = ["windows", "programs", "bios", "student", "tested"] as const;
const MAX_BOOTS = 10;

function RebootCheck({ on, onChange }: { on: boolean; onChange: (on: boolean) => void }) {
  return (
    <div className="mt-4">
      <Check label={t("freeze.reboot_now")} on={on} onChange={onChange} />
      <p className="mt-1 ml-7 text-sm text-muted">{t("freeze.reboot_hint")}</p>
    </div>
  );
}

interface Props {
  count: number;
  onSend: (args: FreezeSetArgs) => void;
  onClose: () => void;
}

export function FreezeModal({ count, onSend, onClose }: Props) {
  const [reboot, setReboot] = useState(false);
  return (
    <ConfirmModal
      title={t("freeze.freeze_ask", { count })}
      action={t("freeze.freeze")}
      onConfirm={() => onSend({ mode: "frozen", thaw_boots: 0, reboot })}
      onClose={onClose}
    >
      <p>{t("freeze.freeze_text")}</p>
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
      title={t("freeze.thaw_ask", { count })}
      action={t("freeze.thaw")}
      onConfirm={() => onSend({ mode: "thawed", thaw_boots: Number(boots), reboot })}
      onClose={onClose}
    >
      <SelectField
        label={t("freeze.boots_label")}
        value={boots}
        onChange={setBoots}
        options={[...counted, { value: "0", text: t("freeze.boots_forever") }]}
      />
      <p className="mt-2 text-muted">{t(boots === "0" ? "freeze.thaw_forever" : "freeze.thaw_text")}</p>
      <RebootCheck on={reboot} onChange={setReboot} />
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
      title={t("freeze.restart_ask", { count })}
      action={t("freeze.restart")}
      onConfirm={onSend}
      onClose={onClose}
    >
      <p>{t("freeze.restart_text")}</p>
    </ConfirmModal>
  );
}
