import type { PowerAction } from "@linor/proto";
import { t } from "@linor/ui-kit";
import { useId, useState } from "react";
import { ConfirmModal } from "./ConfirmModal";
import { SelectField } from "./SelectField";

function TextArea({ label, value, onChange, max }: {
  label: string;
  value: string;
  onChange: (value: string) => void;
  max: number;
}) {
  const id = useId();
  return (
    <div className="mb-3">
      <label htmlFor={id} className="mb-1 block font-medium">
        {label}
      </label>
      <textarea
        id={id}
        rows={4}
        maxLength={max}
        value={value}
        onChange={(e) => onChange(e.target.value)}
        className="w-full resize-none rounded-md border border-line bg-white px-2.5 py-1.5"
        autoFocus
      />
      <p className="text-right text-xs text-muted">
        {value.length}/{max}
      </p>
    </div>
  );
}

export function LockModal({ onSend, onClose }: { onSend: (text: string) => void; onClose: () => void }) {
  const [text, setText] = useState(() => t("lock.default_text"));
  return (
    <ConfirmModal
      title={t("lock.dialog_title")}
      action={t("room.lock")}
      onConfirm={() => onSend(text.trim())}
      onClose={onClose}
    >
      <TextArea label={t("lock.text")} value={text} onChange={setText} max={200} />
    </ConfirmModal>
  );
}

/** Seconds; 0 keeps the message until the student closes it. */
const DURATIONS = [0, 10, 30, 60, 300];

export function MessageModal({ onSend, onClose }: {
  onSend: (text: string, durationS: number) => void;
  onClose: () => void;
}) {
  const [text, setText] = useState("");
  const [duration, setDuration] = useState("0");
  return (
    <ConfirmModal
      title={t("msg.dialog_title")}
      action={t("msg.send")}
      disabled={text.trim() === ""}
      onConfirm={() => onSend(text.trim(), Number(duration))}
      onClose={onClose}
    >
      <TextArea label={t("msg.text")} value={text} onChange={setText} max={500} />
      <SelectField
        label={t("msg.duration")}
        value={duration}
        onChange={setDuration}
        options={DURATIONS.map((s) => ({
          value: String(s),
          text: s === 0 ? t("msg.until_closed") : t("msg.seconds", { seconds: s }),
        }))}
      />
    </ConfirmModal>
  );
}

export function PowerModal({ action, count, onSend, onClose }: {
  action: PowerAction;
  count: number;
  onSend: () => void;
  onClose: () => void;
}) {
  const name = t(`power.do_${action}`);
  return (
    <ConfirmModal title={name} action={name} danger onConfirm={onSend} onClose={onClose}>
      <p>{t("power.confirm", { count })}</p>
    </ConfirmModal>
  );
}
