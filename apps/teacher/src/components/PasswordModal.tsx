import { Button, errorText, Screens, t, TextField } from "@linor/ui-kit";
import { useEffect, useRef, useState, type SyntheticEvent } from "react";
import * as api from "../api";
import { useStore } from "../store";
import { ConfirmModal } from "./ConfirmModal";
import { PAGE } from "./PageHead";

export const MIN_PASSWORD = 8;

/** The password that opens the administration section; a deputy chooses it at the first opening. */
function usePassword(onUnlocked?: () => void) {
  const first = useStore((s) => s.status?.needs_password === true);
  const [password, setPassword] = useState("");
  const [repeat, setRepeat] = useState("");
  const [error, setError] = useState<string>();
  const [working, setWorking] = useState(false);
  /** Seconds until the next try. */
  const [wait, setWait] = useState(0);
  const closed = useRef(false);
  useEffect(() => {
    closed.current = false;
    return () => void (closed.current = true);
  }, []);
  useEffect(() => {
    if (wait === 0) return;
    const timer = setTimeout(() => {
      setWait(wait - 1);
      setError(wait > 1 ? errorText("too_many_attempts", { seconds: wait - 1 }) : undefined);
    }, 1000);
    return () => clearTimeout(timer);
  }, [wait]);

  const ready =
    !working && wait === 0 && (first ? password.length >= MIN_PASSWORD && repeat === password : password !== "");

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
      onUnlocked?.();
    } catch (e) {
      const { code, params } = api.toAppError(e);
      setError(errorText(code, params));
      if (code === "too_many_attempts" && typeof params.seconds === "number") setWait(params.seconds);
      setPassword("");
      setWorking(false);
    }
  };
  const submit = (e: SyntheticEvent) => {
    e.preventDefault();
    void unlock();
  };
  const field = {
    type: "password",
    value: password,
    onChange: (text: string) => {
      setPassword(text);
      if (wait === 0) setError(undefined);
    },
    error,
    autoFocus: true,
  };
  const again = {
    label: t("wizard.password_repeat"),
    type: "password",
    value: repeat,
    onChange: setRepeat,
    error: repeat !== "" && repeat !== password ? t("wizard.password_mismatch") : undefined,
  };
  return { first, working, ready, unlock, submit, field, again };
}

/** The section closed itself while something was being done: asks here, then goes on with it. */
export function PasswordModal({ onUnlocked, onClose }: { onUnlocked: () => void; onClose: () => void }) {
  const { first, working, ready, unlock, submit, field, again } = usePassword(onUnlocked);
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
        <TextField {...field} label={t("admin.password")} hint={first ? t("admin.first_hint") : undefined} />
        {first && <TextField {...again} className="mt-3" />}
        {/* Enter submits a form with two fields only when it has a button. */}
        <button type="submit" hidden />
      </form>
    </ConfirmModal>
  );
}

/** The administration section before its password. */
export function PasswordPage() {
  const { first, working, ready, submit, field, again } = usePassword();
  const action = working ? t("common.wait") : t(first ? "admin.set_password" : "admin.unlock");
  return (
    <div className="flex min-h-0 flex-1 bg-white">
      <main className={`${PAGE} basis-130 px-18! pt-26! max-lg:px-6! max-lg:pt-12!`}>
        <h1 className="max-w-md font-tall text-8xl leading-[0.87] font-black max-lg:text-7xl">
          {t(first ? "admin.first_title" : "admin.title")}
        </h1>
        <p className="mt-7 max-w-md text-lg">{t(first ? "admin.first_note" : "admin.locked_note")}</p>
        <form onSubmit={submit} className="mt-7 max-w-105">
          {first ? (
            <div className="space-y-4">
              <TextField {...field} label={t("admin.password")} hint={t("admin.first_hint")} />
              <TextField {...again} />
              <Button type="submit" disabled={!ready} className="min-h-13! w-full">
                {action}
              </Button>
            </div>
          ) : (
            <div className="flex items-start gap-2">
              <TextField {...field} className="min-w-0 flex-1" label={t("admin.password")} />
              <Button type="submit" disabled={!ready} className="mt-7">
                {action}
              </Button>
            </div>
          )}
        </form>
        {!first && <p className="mt-6 max-w-md text-muted">{t("admin.forgotten")}</p>}
      </main>
      <div aria-hidden className="min-w-0 flex-1 basis-85 overflow-hidden max-md:hidden">
        <Screens tone="ink" />
      </div>
    </div>
  );
}
