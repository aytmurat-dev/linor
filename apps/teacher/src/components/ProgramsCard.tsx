import type { ApplockerMode, AppsPolicy } from "@linor/proto";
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
    </Card>
  );
}
