import { Button, Modal, t, type IconName } from "@linor/ui-kit";
import type { ReactNode } from "react";

export function ConfirmModal({ title, children, action, icon, danger = false, disabled = false, stay = t("common.cancel"), onConfirm, onClose }: {
  title: string;
  children: ReactNode;
  action: string;
  icon?: IconName;
  danger?: boolean;
  disabled?: boolean;
  /** The button that changes nothing. */
  stay?: string;
  onConfirm: () => void;
  onClose: () => void;
}) {
  return (
    <Modal
      title={title}
      onClose={onClose}
      footer={
        <>
          <Button kind={danger ? "danger" : "primary"} icon={icon} disabled={disabled} onClick={onConfirm}>
            {action}
          </Button>
          <Button kind="secondary" onClick={onClose}>
            {stay}
          </Button>
        </>
      }
    >
      {children}
    </Modal>
  );
}

/** Asks before changes are lost. `text`: whose changes; without `onSave` they cannot be saved yet. */
export function UnsavedModal({ text, onSave, onLeave, onClose }: {
  text: string;
  onSave: (() => void) | undefined;
  onLeave: () => void;
  onClose: () => void;
}) {
  return (
    <Modal
      title={t("common.unsaved")}
      onClose={onClose}
      footer={
        <>
          <Button disabled={!onSave} onClick={onSave}>
            {t("common.save_leave")}
          </Button>
          <Button kind="secondary" onClick={onLeave}>
            {t("common.discard")}
          </Button>
          <Button kind="secondary" onClick={onClose}>
            {t("common.cancel")}
          </Button>
        </>
      }
    >
      <p>{text}</p>
    </Modal>
  );
}
