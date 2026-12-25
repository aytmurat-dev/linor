import { Button, Card, errorText, t, TextField } from "@linor/ui-kit";
import { useCallback, useEffect, useState } from "react";
import * as api from "../api";
import { LoadError, useLoad } from "../load";
import { useStore } from "../store";
import { ConfirmModal } from "./ConfirmModal";
import { MIN_PASSWORD } from "./PasswordModal";

const ASK_MS = 5000;
/** These answers are about the password that is being thought up. */
const NEW_PASSWORD = ["easy_password", "weak_password", "same_password"];

/** Makes the recovery key, or gives the organization another key with it. */
function KeyModal({ rotate, onDone, onClose }: {
  rotate: boolean;
  onDone: () => void;
  onClose: () => void;
}) {
  const [recovery, setRecovery] = useState("");
  const [password, setPassword] = useState("");
  const [repeat, setRepeat] = useState("");
  const [error, setError] = useState<api.AppError>();
  const [working, setWorking] = useState(false);
  const ready =
    !working && (!rotate || recovery !== "") && password.length >= MIN_PASSWORD && repeat === password;

  const save = async () => {
    setWorking(true);
    setError(undefined);
    try {
      const path = await (rotate ? api.chooseRecoveryFile() : api.chooseRecoveryTarget());
      if (path !== null) {
        await (rotate ? api.orgRotate(path, recovery, password) : api.recoveryCreate(path, password));
        return onDone();
      }
    } catch (e) {
      setError(api.toAppError(e));
    }
    setWorking(false);
  };
  const text = error && errorText(error.code, error.params);
  const wrongNew = !rotate || (error !== undefined && NEW_PASSWORD.includes(error.code));

  return (
    <ConfirmModal
      title={t(rotate ? "org_key.rotate" : "org_key.create")}
      action={t(working ? "common.wait" : rotate ? "org_key.choose" : "common.save")}
      danger={rotate}
      disabled={!ready}
      onConfirm={() => void save()}
      onClose={onClose}
    >
      <div className="space-y-3">
        <p>{t(rotate ? "org_key.rotate_text" : "org_key.create_text")}</p>
        {rotate && (
          <TextField
            label={t("org_key.recovery_password")}
            type="password"
            value={recovery}
            onChange={setRecovery}
            error={wrongNew ? undefined : text}
            autoFocus
          />
        )}
        <TextField
          label={t(rotate ? "org_key.new_password" : "org_key.recovery_password")}
          type="password"
          value={password}
          onChange={setPassword}
          hint={t(rotate ? "wizard.password_hint" : "org_key.password_hint")}
          error={wrongNew ? text : undefined}
          autoFocus={!rotate}
        />
        <TextField
          label={t("wizard.password_repeat")}
          type="password"
          value={repeat}
          onChange={setRepeat}
          error={repeat !== "" && repeat !== password ? t("wizard.password_mismatch") : undefined}
        />
      </div>
    </ConfirmModal>
  );
}

/** The key of the organization after a theft (H01-04). */
export function OrgKeyCard() {
  const { notify, refresh, run } = useStore();
  const [info, setInfo] = useState<api.OrgKeyInfo>();
  const [open, setOpen] = useState(false);
  const { load, failed } = useLoad(useCallback(async () => setInfo(await api.orgKeyInfo()), []));
  useEffect(() => {
    void load();
    const timer = setInterval(() => void load(), ASK_MS);
    return () => clearInterval(timer);
  }, [load]);
  const rotate = info?.recovery === true;
  const done = () => {
    setOpen(false);
    notify(t(rotate ? "org_key.rotated" : "org_key.created"));
    void load();
    void run(refresh);
  };

  return (
    <Card className="mt-6 max-w-2xl">
      <h2 className="mb-3 text-lg font-semibold">{t("org_key.title")}</h2>
      <LoadError text={failed} onRetry={() => void load()} />
      {info && (
        <>
          <p className={`mb-4 ${rotate ? "" : "text-warn"}`}>
            {t(rotate ? "org_key.help" : "org_key.missing")}
          </p>
          {info.left.length > 0 && (
            <p role="status" className="mb-4 text-warn">
              {t("org_key.left", { count: info.left.length, names: info.left.join(", ") })}
            </p>
          )}
          <Button kind={rotate ? "danger" : "primary"} onClick={() => setOpen(true)}>
            {t(rotate ? "org_key.rotate" : "org_key.create")}
          </Button>
        </>
      )}
      {open && <KeyModal rotate={rotate} onDone={done} onClose={() => setOpen(false)} />}
    </Card>
  );
}
