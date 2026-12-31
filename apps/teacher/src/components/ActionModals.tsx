import type { PowerAction } from "@linor/proto";
import { Note, t, type IconName } from "@linor/ui-kit";
import { useId, useState } from "react";
import type { DemoMode } from "../api";
import { ConfirmModal } from "./ConfirmModal";
import { Radios } from "./Radios";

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

/** Seconds; 0 keeps the message until the student closes it. */
const DURATIONS = [0, 10, 30];

/** For whom a command is, under the name of its sheet. */
export const Whom = ({ text }: { text: string | undefined }) => text !== undefined && <p className="mb-3 text-muted">{text}</p>;

/** How the students see the screen of the teacher. `locked`: how many of them have a lock now. */
export function ShowModal({ whom, locked, others, onShow, onClose }: {
  whom: string;
  locked: number;
  /** Computers that are not chosen are locked too; the start opens all of them. */
  others: boolean;
  onShow: (mode: DemoMode) => void;
  onClose: () => void;
}) {
  const [mode, setMode] = useState<DemoMode>("full");
  return (
    <ConfirmModal title={t("demo.title")} icon="show" action={t("demo.begin")} onConfirm={() => onShow(mode)} onClose={onClose}>
      <Whom text={whom} />
      <Radios
        label={t("demo.title")}
        value={mode}
        onChange={(next) => setMode(next === "window" ? "window" : "full")}
        options={[
          { value: "full", text: t("demo.mode_full") },
          { value: "window", text: t("demo.mode_window") },
        ]}
      />
      {(locked > 0 || others) && (
        <Note role="note" className="mt-4">
          {others ? t("demo.unlocks") : t("demo.unlocks_some", { count: locked })}
        </Note>
      )}
    </ConfirmModal>
  );
}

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
      <Radios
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

const POWER_ICON: Record<PowerAction, IconName> = { shutdown: "power", restart: "refresh", logoff: "leave" };

export function PowerModal({ action, count, onSend, onClose }: {
  action: PowerAction;
  count: number;
  onSend: () => void;
  onClose: () => void;
}) {
  return (
    <ConfirmModal
      title={t(`power.ask_${action}`, { count })}
      icon={POWER_ICON[action]}
      action={t(`power.do_${action}`)}
      danger
      onConfirm={onSend}
      onClose={onClose}
    >
      <p>{t("power.confirm")}</p>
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
