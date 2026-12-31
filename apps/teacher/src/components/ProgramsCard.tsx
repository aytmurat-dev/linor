import type { ApplockerMode, AppsPolicy, Launcher } from "@linor/proto";
import { Button, Card, errorText, IconButton, type IconName, Note, t, TextField } from "@linor/ui-kit";
import { useState, type SyntheticEvent } from "react";
import * as api from "../api";
import { Check } from "./Check";
import { ConfirmModal } from "./ConfirmModal";
import { Radios } from "./Radios";

/** Ready sets of programs (5.6.9, 5.6.10). */
export const SETS = {
  browsers: ["opera.exe", "brave.exe", "vivaldi.exe", "browser.exe", "tor.exe"],
  messengers: ["telegram.exe", "discord.exe", "whatsapp.exe"],
  system: [
    "taskmgr.exe",
    "regedit.exe",
    "cmd.exe",
    "powershell.exe",
    "powershell_ise.exe",
    "wt.exe",
    "mmc.exe",
  ],
} as const;
const SET_NAMES = ["browsers", "messengers", "system"] as const;

function NameList({ label, placeholder, action, icon, names, shown = names, normalize, onChange }: {
  label: string;
  placeholder: string;
  action: string;
  icon: IconName;
  names: string[];
  /** Without those that something else on the page stands for. */
  shown?: string[];
  normalize: (text: string) => Promise<string>;
  onChange: (names: string[]) => void;
}) {
  const [text, setText] = useState("");
  const [error, setError] = useState<string>();
  const [working, setWorking] = useState(false);
  const add = async (e: SyntheticEvent) => {
    e.preventDefault();
    if (text.trim() === "" || working) return;
    setWorking(true);
    try {
      const name = await normalize(text);
      // Windows does not look at the letter case.
      if (names.some((n) => n.toLowerCase() === name.toLowerCase())) setError(t("apps.duplicate"));
      else {
        onChange([...names, name].sort());
        setText("");
      }
    } catch (e) {
      setError(errorText(api.toAppError(e).code));
    }
    setWorking(false);
  };
  return (
    <div className="max-w-xl">
      {shown.length > 0 && (
        <ul className="mb-2.5 max-h-64 overflow-y-auto border-t border-line">
          {shown.map((name) => (
            <li key={name} className="flex items-center gap-2 border-b border-line py-0.5">
              <span className="min-w-0 flex-1 break-all select-text">{name}</span>
              <IconButton
                icon="x"
                label={`${t("apps.remove")}: ${name}`}
                className="text-muted hover:text-danger"
                onClick={() => onChange(names.filter((n) => n !== name))}
              />
            </li>
          ))}
        </ul>
      )}
      <form onSubmit={(e) => void add(e)} className="flex items-start gap-2">
        <div className="min-w-0 flex-1">
          <input
            aria-label={label}
            aria-invalid={error !== undefined}
            value={text}
            placeholder={placeholder}
            onChange={(e) => {
              setText(e.target.value);
              setError(undefined);
            }}
            className="h-11 w-full rounded-md border-[1.5px] border-field bg-white px-3 aria-invalid:border-danger"
          />
          {error !== undefined && <p className="mt-1.5 text-xs font-semibold text-danger">{error}</p>}
        </div>
        <Button type="submit" kind="secondary" icon={icon} disabled={text.trim() === "" || working}>
          {action}
        </Button>
      </form>
    </div>
  );
}

const MAX_LAUNCHERS = 50;

/** A full path to a program, as F.1 rule 8 wants it. */
export function launcherPath(path: string): boolean {
  return (
    path.length <= 260 &&
    /^[a-z]:\\/i.test(path) &&
    !/[:*?/"<>|]/.test(path.slice(3)) &&
    !/[\u0000-\u001f]/.test(path) &&
    !path.split("\\").some((part) => part === "." || part === "..") &&
    path.toLowerCase().endsWith(".exe")
  );
}

function LauncherModal({ onAdd, onClose }: { onAdd: (launcher: Launcher) => void; onClose: () => void }) {
  const [name, setName] = useState("");
  const [path, setPath] = useState("");
  const [args, setArgs] = useState("");
  const [error, setError] = useState<string>();
  const [n, p] = [name.trim(), path.trim()];
  const ready = n !== "" && p !== "";
  const add = () => {
    if (!ready) return;
    if (!launcherPath(p)) return setError(t("apps.bad_launcher_path"));
    onAdd({ id: crypto.randomUUID(), name: n, path: p, args: args.trim() });
  };
  const submit = (e: SyntheticEvent) => {
    e.preventDefault();
    add();
  };
  return (
    <ConfirmModal
      title={t("apps.launcher_add")}
      action={t("apps.add")}
      disabled={!ready}
      onConfirm={add}
      onClose={onClose}
    >
      <form onSubmit={submit} className="space-y-3">
        <TextField label={t("apps.launcher_name")} value={name} maxLength={40} onChange={setName} autoFocus />
        <TextField
          label={t("apps.launcher_path")}
          value={path}
          maxLength={260}
          placeholder={"C:\\Program Files\\Scratch 3\\Scratch 3.exe"}
          error={error}
          onChange={(value) => {
            setPath(value);
            setError(undefined);
          }}
        />
        <TextField label={t("apps.launcher_args")} value={args} maxLength={260} onChange={setArgs} />
        <button type="submit" hidden />
      </form>
    </ConfirmModal>
  );
}

/** Programs that a teacher may start on the computers (7.1.8). */
function LaunchersCard({ launchers, onChange }: {
  launchers: Launcher[];
  onChange: (launchers: Launcher[]) => void;
}) {
  const [adding, setAdding] = useState(false);
  return (
    <Card title={t("apps.launchers")} help={t("apps.launchers_help")}>
      {launchers.length > 0 && (
        <ul className="mb-3 border-t border-line">
          {launchers.map((l) => (
            <li key={l.id} className="flex flex-wrap items-center gap-x-4 border-b border-line py-1">
              <strong className="w-37 truncate">{l.name}</strong>
              <span className="min-w-0 flex-1 basis-60 text-[0.9375rem] break-all text-muted select-text">
                {l.args === "" ? l.path : `${l.path} ${l.args}`}
              </span>
              <IconButton
                icon="x"
                label={`${t("apps.remove")}: ${l.name}`}
                className="text-muted hover:text-danger"
                onClick={() => onChange(launchers.filter((x) => x.id !== l.id))}
              />
            </li>
          ))}
        </ul>
      )}
      <Button
        kind="secondary"
        small
        icon="plus"
        disabled={launchers.length >= MAX_LAUNCHERS}
        onClick={() => setAdding(true)}
      >
        {t("apps.launcher_add")}
      </Button>
      {adding && (
        <LauncherModal
          onAdd={(launcher) => {
            setAdding(false);
            onChange([...launchers, launcher]);
          }}
          onClose={() => setAdding(false)}
        />
      )}
    </Card>
  );
}

/** Which programs may run (5.6.9, 5.6.10). */
export function ProgramsCard({ apps, applockerOk, onChange }: {
  apps: AppsPolicy;
  /** The computers apply AppLocker. */
  applockerOk: boolean;
  onChange: (part: Partial<AppsPolicy>) => void;
}) {
  const denied = new Set(apps.deny_exe);
  const whole = SET_NAMES.filter((set) => SETS[set].every((name) => denied.has(name)));
  const inSets = new Set<string>(whole.flatMap((set) => SETS[set]));
  const setAll = (names: readonly string[], on: boolean) => {
    const rest = apps.deny_exe.filter((n) => !names.includes(n));
    onChange({ deny_exe: on ? [...rest, ...names].sort() : rest });
  };
  const locked = !applockerOk;
  return (
    <>
      <Card title={t("apps.title")} help={t("apps.deny_help")}>
        <div className="space-y-3.5">
          {SET_NAMES.map((set) => (
            <Check
              key={set}
              label={t(`apps.set_${set}`)}
              help={set === "system" ? t("apps.set_system_help") : undefined}
              title={SETS[set].join(", ")}
              on={whole.includes(set)}
              onChange={(on) => setAll(SETS[set], on)}
            />
          ))}
          <NameList
            label={t("apps.exe")}
            placeholder={t("apps.exe_example")}
            action={t("rules.forbid")}
            icon="ban"
            names={apps.deny_exe}
            shown={apps.deny_exe.filter((name) => !inSets.has(name))}
            normalize={api.exeNormalize}
            onChange={(deny_exe) => onChange({ deny_exe })}
          />
        </div>
      </Card>
      <LaunchersCard launchers={apps.launchers} onChange={(launchers) => onChange({ launchers })} />
      <Card title={t("apps.applocker")} help={t("apps.applocker_help")}>
        <Radios
          label={t("apps.applocker")}
          value={apps.applocker}
          onChange={(mode) => onChange({ applocker: mode as ApplockerMode })}
          options={[
            { value: "off", text: t("apps.applocker_state_off"), help: t("apps.applocker_off") },
            {
              value: "audit",
              text: t("apps.applocker_audit"),
              help: t("apps.applocker_audit_help"),
              disabled: locked,
            },
            {
              value: "enforce",
              text: t("apps.applocker_enforce"),
              help: t("apps.applocker_enforce_help"),
              disabled: locked,
            },
          ]}
        />
        {locked && (
          <Note role="note" className="mt-4">
            {t("apps.applocker_not_ready")}
          </Note>
        )}
        {(!locked || apps.allow_paths.length > 0) && (
          <section aria-label={t("apps.allow_paths")} className="mt-5">
            <h3 className="font-bold">{t("apps.allow_paths")}</h3>
            <p className="mb-2.5 text-sm text-muted">{t("apps.allow_paths_help")}</p>
            <NameList
              label={t("apps.folder")}
              placeholder={"D:\\Dasturlar\\"}
              action={t("apps.add")}
              icon="plus"
              names={apps.allow_paths}
              normalize={api.folderNormalize}
              onChange={(allow_paths) => onChange({ allow_paths })}
            />
          </section>
        )}
      </Card>
    </>
  );
}
