import { t, TextField } from "@linor/ui-kit";
import { useState, type ReactNode, type SyntheticEvent } from "react";
import { ConfirmModal } from "./ConfirmModal";

export function NameModal({ title, label, hint, initial = "", max, taken = [], action = t("common.save"), again = false, children, onSave, onClose }: {
  title: string;
  label: string;
  hint?: string;
  children?: ReactNode;
  initial?: string;
  max: number;
  /** Templates that have a name already: the same name replaces them. */
  taken?: string[];
  action?: string;
  /** The name may stay as it is. */
  again?: boolean;
  onSave: (name: string) => void;
  onClose: () => void;
}) {
  const [name, setName] = useState(initial);
  const ready = name.trim() !== "" && (again || name.trim() !== initial);
  const submit = (e: SyntheticEvent) => {
    e.preventDefault();
    if (ready) onSave(name.trim());
  };
  return (
    <ConfirmModal
      title={title}
      action={action}
      disabled={!ready}
      onConfirm={() => onSave(name.trim())}
      onClose={onClose}
    >
      {children}
      <form onSubmit={submit}>
        <TextField label={label} hint={taken.includes(name.trim()) ? t("template.replaces") : hint} value={name} onChange={setName} maxLength={max} autoFocus />
      </form>
    </ConfirmModal>
  );
}
