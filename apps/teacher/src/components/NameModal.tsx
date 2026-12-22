import { t, TextField } from "@linor/ui-kit";
import { useState, type SyntheticEvent } from "react";
import { ConfirmModal } from "./ConfirmModal";

export function NameModal({ title, label, initial = "", max, onSave, onClose }: {
  title: string;
  label: string;
  initial?: string;
  max: number;
  onSave: (name: string) => void;
  onClose: () => void;
}) {
  const [name, setName] = useState(initial);
  const ready = name.trim() !== "" && name.trim() !== initial;
  const submit = (e: SyntheticEvent) => {
    e.preventDefault();
    if (ready) onSave(name.trim());
  };
  return (
    <ConfirmModal
      title={title}
      action={t("common.save")}
      disabled={!ready}
      onConfirm={() => onSave(name.trim())}
      onClose={onClose}
    >
      <form onSubmit={submit}>
        <TextField label={label} value={name} onChange={setName} maxLength={max} autoFocus />
      </form>
    </ConfirmModal>
  );
}
