import type { ApplockerMode, AppsPolicy, Launcher } from "@linor/proto";
import { Button, Card, errorText, t, TextField } from "@linor/ui-kit";
import { useState, type SyntheticEvent } from "react";
import * as api from "../api";
import { Check } from "./Check";
import { SelectField } from "./SelectField";

/** Ready sets of programs (5.6.9, 5.6.10). */
export const SETS = {
  browsers: ["firefox.exe", "opera.exe", "brave.exe", "vivaldi.exe", "browser.exe", "tor.exe"],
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

function NameList({ title, help, label, placeholder, names, normalize, onChange }: {
  title: string;
  help: string;
  label: string;
  placeholder: string;
  names: string[];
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
    <section aria-label={title}>
      <h3 className="font-semibold">{`${title} (${names.length})`}</h3>
      <p className="mb-2 text-xs text-muted">{help}</p>
      <form onSubmit={(e) => void add(e)} className="flex items-start gap-2">
        <TextField
          className="min-w-0 flex-1"
          label={label}
          value={text}
          placeholder={placeholder}
          error={error}
          onChange={(value) => {
            setText(value);
            setError(undefined);
          }}
        />
        <Button type="submit" className="mt-6.5" disabled={text.trim() === "" || working}>
          {t("apps.add")}
        </Button>
      </form>
      <ul className="mt-2 max-h-64 overflow-y-auto">
        {names.map((name) => (
          <li key={name} className="flex items-center gap-2 border-b border-line py-1 last:border-0">
            <span className="min-w-0 flex-1 break-all select-text">{name}</span>
            <button
              type="button"
              aria-label={`${t("apps.remove")}: ${name}`}
              title={t("apps.remove")}
              onClick={() => onChange(names.filter((n) => n !== name))}
              className="rounded px-2 text-lg leading-none text-muted hover:bg-ground hover:text-danger"
            >
              &times;
            </button>
          </li>
        ))}
      </ul>
    </section>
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

/** Programs that a teacher may start on the computers (7.1.8). */
function LauncherList({ launchers, onChange }: {
  launchers: Launcher[];
  onChange: (launchers: Launcher[]) => void;
}) {
  const [name, setName] = useState("");
  const [path, setPath] = useState("");
  const [args, setArgs] = useState("");
  const [error, setError] = useState<string>();
  const full = launchers.length >= MAX_LAUNCHERS;
  const add = (e: SyntheticEvent) => {
    e.preventDefault();
    const [n, p] = [name.trim(), path.trim()];
    if (n === "" || p === "" || full) return;
    if (!launcherPath(p)) return setError(t("apps.bad_launcher_path"));
    onChange([...launchers, { id: crypto.randomUUID(), name: n, path: p, args: args.trim() }]);
    setName("");
    setPath("");
    setArgs("");
  };
  return (
    <section aria-label={t("apps.launchers")}>
      <h3 className="font-semibold">{`${t("apps.launchers")} (${launchers.length})`}</h3>
      <p className="mb-2 text-xs text-muted">{t("apps.launchers_help")}</p>
      <form onSubmit={add} className="grid items-start gap-2 md:grid-cols-[1fr_2fr_1fr_auto]">
        <TextField label={t("apps.launcher_name")} value={name} maxLength={40} onChange={setName} />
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
        <Button
          type="submit"
          className="mt-6.5"
          disabled={name.trim() === "" || path.trim() === "" || full}
        >
          {t("apps.add")}
        </Button>
      </form>
      <ul className="mt-2 max-h-64 overflow-y-auto">
        {launchers.map((l) => (
          <li key={l.id} className="flex items-center gap-2 border-b border-line py-1 last:border-0">
            <span className="w-40 shrink-0 truncate font-medium">{l.name}</span>
            <span className="min-w-0 flex-1 break-all text-muted select-text">
              {l.args === "" ? l.path : `${l.path} ${l.args}`}
            </span>
            <button
              type="button"
              aria-label={`${t("apps.remove")}: ${l.name}`}
              title={t("apps.remove")}
              onClick={() => onChange(launchers.filter((x) => x.id !== l.id))}
              className="rounded px-2 text-lg leading-none text-muted hover:bg-ground hover:text-danger"
            >
              &times;
            </button>
          </li>
        ))}
      </ul>
    </section>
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
  const setAll = (names: readonly string[], on: boolean) => {
    const rest = apps.deny_exe.filter((n) => !names.includes(n));
    onChange({ deny_exe: on ? [...rest, ...names].sort() : rest });
  };
  return (
    <Card title={t("apps.title")}>
      <div className="grid gap-x-8 gap-y-5 lg:grid-cols-2">
        <div className="space-y-4">
          <NameList
            title={t("apps.deny")}
            help={t("apps.deny_help")}
            label={t("apps.exe")}
            placeholder="telegram.exe"
            names={apps.deny_exe}
            normalize={api.exeNormalize}
            onChange={(deny_exe) => onChange({ deny_exe })}
          />
          <section aria-label={t("apps.sets")} className="space-y-2">
            <h3 className="font-semibold">{t("apps.sets")}</h3>
            {SET_NAMES.map((set) => (
              <div key={set}>
                <Check
                  label={t(`apps.set_${set}`)}
                  on={SETS[set].every((name) => denied.has(name))}
                  onChange={(on) => setAll(SETS[set], on)}
                />
                <p className="ml-6 text-xs text-muted">{SETS[set].join(", ")}</p>
                {set === "system" && (
                  <p className="ml-6 text-xs text-warn">{t("apps.set_system_help")}</p>
                )}
              </div>
            ))}
          </section>
        </div>
        <div className="space-y-4">
          <div>
            <SelectField
              label={t("apps.applocker")}
              value={apps.applocker}
              disabled={!applockerOk && apps.applocker === "off"}
              onChange={(mode) => onChange({ applocker: mode as ApplockerMode })}
              options={[
                { value: "off", text: t("apps.applocker_state_off") },
                { value: "audit", text: t("apps.applocker_audit") },
                { value: "enforce", text: t("apps.applocker_enforce") },
              ]}
            />
            {!applockerOk && <p className="mt-1 text-warn">{t("apps.applocker_not_ready")}</p>}
            <p className="mt-1 text-xs text-muted">{t("apps.applocker_help")}</p>
          </div>
          <NameList
            title={t("apps.allow_paths")}
            help={t("apps.allow_paths_help")}
            label={t("apps.folder")}
            placeholder={"D:\\Dasturlar\\"}
            names={apps.allow_paths}
            normalize={api.folderNormalize}
            onChange={(allow_paths) => onChange({ allow_paths })}
          />
        </div>
      </div>
      <div className="mt-5">
        <LauncherList launchers={apps.launchers} onChange={(launchers) => onChange({ launchers })} />
      </div>
    </Card>
  );
}
