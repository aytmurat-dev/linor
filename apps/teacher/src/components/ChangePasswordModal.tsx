import { errorText, t, TextField } from "@linor/ui-kit";
import { useState } from "react";
import * as api from "../api";
import { useStore } from "../store";
import { ConfirmModal } from "./ConfirmModal";
import { MIN_PASSWORD } from "./PasswordModal";

export function ChangePasswordModal({ onClose }: { onClose: () => void }) {
  const { status, notify, refresh, run } = useStore();
  const [old, setOld] = useState("");
  const [password, setPassword] = useState("");
  const [repeat, setRepeat] = useState("");
  const [error, setError] = useState<api.AppError>();
  const [working, setWorking] = useState(false);
  const ready = !working && old !== "" && password.length >= MIN_PASSWORD && repeat === password;

  const save = async () => {
    setWorking(true);
    try {
      await api.adminChangePassword(old, password);
      onClose();
      notify(t("admin.password_changed"));
      await run(refresh);
    } catch (e) {
      setError(api.toAppError(e));
      setWorking(false);
    }
  };
  const text = error && errorText(error.code, error.params);
  const wrongNew = error?.code === "easy_password" || error?.code === "weak_password";

  return (
    <ConfirmModal
      title={t("admin.change_password")}
      action={working ? t("common.wait") : t("common.save")}
      disabled={!ready}
      onConfirm={() => void save()}
      onClose={onClose}
    >
      <div className="space-y-3">
        <TextField
          label={t("admin.old_password")}
          type="password"
          value={old}
          onChange={setOld}
          error={wrongNew ? undefined : text}
          autoFocus
        />
        <TextField
          label={t("admin.new_password")}
          type="password"
          value={password}
          onChange={setPassword}
          hint={t("wizard.password_hint")}
          error={wrongNew ? text : undefined}
        />
        <TextField
          label={t("wizard.password_repeat")}
          type="password"
          value={repeat}
          onChange={setRepeat}
          error={repeat !== "" && repeat !== password ? t("wizard.password_mismatch") : undefined}
        />
        {status?.access === "owner" && <p className="text-muted">{t("admin.old_backups")}</p>}
      </div>
    </ConfirmModal>
  );
}
