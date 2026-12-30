import type { PowerAction } from "@linor/proto";
import { SelectField, t } from "@linor/ui-kit";
import { useId, useState } from "react";
import { ConfirmModal } from "./ConfirmModal";

function TextArea({ label, value, onChange, max }: {
  label: string;
  value: string;
  onChange: (value: string) => void;
  max: number;
}) {
  const id = useId();
  return (
    <div className="mb-3">
      <label htmlFor={id} className="mb-1.5 block text-[0.9375rem] font-semibold">
        {label}
      </label>
      <textarea
        id={id}
        rows={3}
        maxLength={max}
        value={value}
        onChange={(e) => onChange(e.target.value)}
        className="w-full resize-none rounded-md border-[1.5px] border-field bg-white px-3 py-2.5"
        autoFocus
      />
      <p className="text-right text-xs text-muted">
        {value.length}/{max}
      </p>
    </div>
  );
}

/** Another text on the locked screens; null: it is not known what they say. */
export function LockModal({ text: now, onSend, onClose }: {
  text: string | null;
  onSend: (text: string) => void;
  onClose: () => void;
}) {
  const [text, setText] = useState(() => now ?? t("lock.default_text"));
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

/** For whom a command is, under the name of its sheet. */
export const Whom = ({ text }: { text: string | undefined }) => text !== undefined && <p className="mb-3 text-muted">{text}</p>;

export function MessageModal({ whom, onSend, onClose }: {
  whom?: string;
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
      <Whom text={whom} />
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

/** Ends the program where it runs, also when it asks to save first. */
export function CloseProgramModal({ name, onSend, onClose }: { name: string; onSend: () => void; onClose: () => void }) {
  return (
    <ConfirmModal title={t("apps.close_one", { name })} action={t("tools.do_close")} danger onConfirm={onSend} onClose={onClose}>
      <p>{t("apps.close_confirm")}</p>
    </ConfirmModal>
  );
}
