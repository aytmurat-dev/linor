import { errorText, t, TextField } from "@linor/ui-kit";
import { useState, type SyntheticEvent } from "react";
import * as api from "../api";
import { useStore } from "../store";
import { ConfirmModal } from "./ConfirmModal";

/** Opens the administration section, then continues with what was asked. */
export function PasswordModal({ onUnlocked, onClose }: { onUnlocked: () => void; onClose: () => void }) {
  const [password, setPassword] = useState("");
  const [error, setError] = useState<string>();
  const [working, setWorking] = useState(false);

  const unlock = async () => {
    if (working || password === "") return;
    setWorking(true);
    try {
      await api.adminUnlock(password);
      useStore.setState({ adminUnlocked: true, unlocking: null });
      onUnlocked();
    } catch (e) {
      const { code, params } = api.toAppError(e);
      setError(errorText(code, params));
      setPassword("");
      setWorking(false);
    }
  };
  const submit = (e: SyntheticEvent) => {
    e.preventDefault();
    void unlock();
  };

  return (
    <ConfirmModal
      title={t("admin.title")}
      action={working ? t("common.wait") : t("admin.unlock")}
      disabled={working || password === ""}
      onConfirm={() => void unlock()}
      onClose={onClose}
    >
      <p className="mb-3 text-muted">{t("admin.locked_note")}</p>
      <form onSubmit={submit}>
        <TextField
          label={t("admin.password")}
          type="password"
          value={password}
          onChange={setPassword}
          error={error}
          autoFocus
        />
      </form>
    </ConfirmModal>
  );
}
