import { Button, Card, Desks, errorText, Icon, Note, t, TextField } from "@linor/ui-kit";
import { useCallback, useEffect, useState } from "react";
import * as api from "../api";
import { LoadError, useLoad } from "../load";
import { useStore } from "../store";
import { dateText, whenText } from "../text";
import { BackupButton } from "../components/BackupButton";
import { ChangePasswordModal } from "../components/ChangePasswordModal";
import { ConfirmModal } from "../components/ConfirmModal";
import { PageHead } from "../components/PageHead";
import { MIN_PASSWORD } from "../components/PasswordModal";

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
      title={t(rotate ? "org_key.rotate_title" : "org_key.create")}
      action={t(working ? "common.wait" : rotate ? "org_key.choose" : "org_key.save")}
      danger={rotate}
      disabled={!ready}
      onConfirm={() => void save()}
      onClose={onClose}
    >
      <div className="space-y-3">
        {rotate && <p className="font-bold">{t("org_key.no_way_back")}</p>}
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
          label={t(rotate ? "admin.new_repeat" : "wizard.password_repeat")}
          type="password"
          value={repeat}
          onChange={setRepeat}
          error={repeat !== "" && repeat !== password ? t("wizard.password_mismatch") : undefined}
        />
      </div>
    </ConfirmModal>
  );
}

const DAY_MS = 86_400_000;

/** The state of the last backup, and the button that makes the next one. */
function Saved({ backup, onSaved }: { backup: api.OrgKeyInfo["backup"]; onSaved: () => void }) {
  const stale = useStore((s) => s.status?.backup_stale === true);
  const [now] = useState(Date.now);
  const { saved_ms, policies, permits } = backup;
  const days = saved_ms === null ? 0 : Math.floor((now - saved_ms) / DAY_MS);
  const changes = [
    policies > 0 && t("backup.policies", { count: policies }),
    permits > 0 && t("backup.permits", { count: permits }),
  ].filter(Boolean);
  const text =
    saved_ms === null
      ? t("backup.never_text")
      : !stale
        ? t("backup.fresh_text", { when: whenText(saved_ms) })
        : changes.length > 0
          ? t("backup.since", { list: changes.join(", ") })
          : t(backup.changed ? "backup.since_any" : "backup.old_text");
  const title =
    saved_ms === null
      ? t("backup.never")
      : !stale
        ? t("backup.fresh")
        : days > 0
          ? t("backup.days", { count: days })
          : t("backup.old");
  return (
    <>
      <section className={`flex flex-wrap items-center gap-x-8 gap-y-4 rounded-lg px-6 py-5 ${stale ? "bg-sun" : "bg-ok-soft"}`}>
        <div className="min-w-0 flex-1 basis-80">
          <h2 className={`font-tall text-[2.75rem] leading-none font-extrabold ${stale ? "" : "text-ok"}`}>{title}</h2>
          <p className="mt-2 font-semibold">{text}</p>
        </div>
        <BackupButton again={!stale} onSaved={onSaved} />
      </section>
      <p className="mt-2.5 mb-7 max-w-prose text-[0.9375rem] text-muted">{t("backup.where")}</p>
    </>
  );
}

/** The backup, the keys of the organization after a theft (H01-04) and the password. */
export function BackupTab() {
  const { rooms, notify, refresh, run } = useStore();
  const [info, setInfo] = useState<api.OrgKeyInfo>();
  const [open, setOpen] = useState(false);
  const [changing, setChanging] = useState(false);
  const { load, failed } = useLoad(useCallback(async () => setInfo(await api.orgKeyInfo()), []));
  useEffect(() => {
    void load();
    const timer = setInterval(() => void load(), ASK_MS);
    return () => clearInterval(timer);
  }, [load]);
  const rotate = info?.recovery === true;
  const left = info?.left ?? [];
  const total = Math.max(left.length, rooms.reduce((sum, room) => sum + room.active, 0));
  const done = () => {
    setOpen(false);
    notify(t(rotate ? "org_key.rotated" : "org_key.created"));
    void load();
    void run(refresh);
  };

  return (
    <>
      <PageHead title={t("admin.tab_backup")} help={t("backup.help")} />
      <LoadError text={failed} onRetry={() => void load()} />
      {info && (
        <>
          <Saved backup={info.backup} onSaved={() => void load()} />
          <Card title={t("org_key.recovery")} help={t("org_key.recovery_help")}>
            {rotate ? (
              <>
                <p className="mb-3 inline-flex items-center gap-1.5 rounded-sm bg-ok-soft px-2.5 py-1 text-sm font-bold text-ok">
                  <Icon name="check" className="size-4" />
                  {info.recovery_ms === null ? t("org_key.exists") : t("org_key.made", { date: dateText(info.recovery_ms) })}
                </p>
                <p className="max-w-prose">{t("org_key.keep")}</p>
              </>
            ) : (
              <>
                <Note icon="key" className="mb-3">
                  {t("org_key.missing")}
                </Note>
                <Button icon="key" onClick={() => setOpen(true)}>
                  {t("org_key.create")}
                </Button>
              </>
            )}
          </Card>
          {rotate && (
            <Card title={t("org_key.rotate")} help={t("org_key.rotate_help")}>
              <p className="mb-3 max-w-prose">{t("org_key.rotate_about")}</p>
              <Button kind="dangerLine" onClick={() => setOpen(true)}>
                {t("org_key.rotate_open")}
              </Button>
            </Card>
          )}
          {left.length > 0 && (
            <Card title={t("org_key.left_title")} help={t("org_key.left_help")}>
              <div role="status" className="flex flex-wrap items-start gap-x-5 gap-y-3">
                <span aria-hidden>
                  <Desks on={Array.from({ length: total }, (_, i) => i < total - left.length)} label="" className="h-3" />
                </span>
                <p className="min-w-0 flex-1 basis-80">
                  <strong>{t("org_key.left_count", { count: left.length })}</strong>{" "}
                  {t("org_key.left", { names: left.join(", ") })}
                </p>
              </div>
            </Card>
          )}
          <Card title={t("admin.password")}>
            <p className="mb-3">{t("admin.old_backups")}</p>
            <Button kind="secondary" icon="edit" onClick={() => setChanging(true)}>
              {t("admin.change_password")}
            </Button>
          </Card>
        </>
      )}
      {open && <KeyModal rotate={rotate} onDone={done} onClose={() => setOpen(false)} />}
      {changing && <ChangePasswordModal onClose={() => setChanging(false)} />}
    </>
  );
}
