import { errorText, t, TextField } from "@linor/ui-kit";
import { useEffect, useRef, useState, type SyntheticEvent } from "react";
import * as api from "../api";
import { useStore } from "../store";
import { ConfirmModal } from "./ConfirmModal";

export const MIN_PASSWORD = 8;

/** Opens the administration section, then continues with what was asked. */
export function PasswordModal({ onUnlocked, onClose }: { onUnlocked: () => void; onClose: () => void }) {
  // A deputy administrator chooses the password at the first opening.
  const first = useStore((s) => s.status?.needs_password === true);
  const [password, setPassword] = useState("");
  const [repeat, setRepeat] = useState("");
  const [error, setError] = useState<string>();
  const [working, setWorking] = useState(false);
  const closed = useRef(false);
  useEffect(() => {
    closed.current = false;
    return () => void (closed.current = true);
  }, []);

  const ready = !working && (first ? password.length >= MIN_PASSWORD && repeat === password : password !== "");

  const unlock = async () => {
    if (!ready) return;
    setWorking(true);
    try {
      await (first ? api.adminSetPassword(password) : api.adminUnlock(password));
      // Cancelled while the password was checked.
      if (closed.current) return await api.adminLock();
      useStore.setState((s) => ({
        adminUnlocked: true,
        unlocking: null,
        status: s.status && { ...s.status, needs_password: false },
      }));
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
      disabled={!ready}
      onConfirm={() => void unlock()}
      onClose={onClose}
    >
      <p className="mb-3 text-muted">{t(first ? "admin.first_note" : "admin.locked_note")}</p>
      <form onSubmit={submit}>
        <TextField
          label={t("admin.password")}
          type="password"
          value={password}
          onChange={setPassword}
          error={error}
          hint={first ? t("wizard.password_hint") : undefined}
          autoFocus
        />
        {first && (
          <TextField
            className="mt-3"
            label={t("wizard.password_repeat")}
            type="password"
            value={repeat}
            onChange={setRepeat}
            error={repeat !== "" && repeat !== password ? t("wizard.password_mismatch") : undefined}
          />
        )}
        {/* Enter submits a form with two fields only when it has a button. */}
        <button type="submit" hidden />
      </form>
    </ConfirmModal>
  );
}
