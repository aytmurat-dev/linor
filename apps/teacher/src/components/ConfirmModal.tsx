import { Button, Modal, t } from "@linor/ui-kit";
import type { ReactNode } from "react";

export function ConfirmModal({ title, children, action, danger = false, disabled = false, onConfirm, onClose }: {
  title: string;
  children: ReactNode;
  action: string;
  danger?: boolean;
  disabled?: boolean;
  onConfirm: () => void;
  onClose: () => void;
}) {
  return (
    <Modal
      title={title}
      onClose={onClose}
      footer={
        <>
          <Button kind="secondary" onClick={onClose}>
            {t("common.cancel")}
          </Button>
          <Button kind={danger ? "danger" : "primary"} disabled={disabled} onClick={onConfirm}>
            {action}
          </Button>
        </>
      }
    >
      {children}
    </Modal>
  );
}

/** Asks before changes are lost. */
export function UnsavedModal({ onLeave, onClose }: { onLeave: () => void; onClose: () => void }) {
  return (
    <ConfirmModal title={t("common.unsaved")} action={t("common.discard")} danger onConfirm={onLeave} onClose={onClose}>
      <p>{t("common.unsaved_text")}</p>
    </ConfirmModal>
  );
}
