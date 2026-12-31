import type { ApplockerMode, WindowsPolicy } from "@linor/proto";
import { Button, Card, Note, t, Tag } from "@linor/ui-kit";
import type { PcPolicyInfo } from "../api";
import { Check } from "./Check";

const KEYS = ["wallpaper_locked", "settings_limited", "password_locked", "store_off", "installs_locked"] as const satisfies (keyof WindowsPolicy)[];

/** What a student may not change in Windows (11.7). */
export function WindowsCard({ windows, applocker, applockerOk, pcs, published, onChange }: {
  windows: WindowsPolicy;
  /** Without it the programs that need no installation still open. */
  applocker: ApplockerMode;
  /** It can be switched on. */
  applockerOk: boolean;
  pcs: PcPolicyInfo[];
  /** The computers have rules already. */
  published: boolean;
  onChange: (part: Partial<WindowsPolicy>) => void;
}) {
  const on = KEYS.some((key) => windows[key]);
  const partly = windows.installs_locked && applocker !== "enforce";
  const admins = pcs.filter((pc) => pc.student_admin);
  const others = pcs.filter((pc) => !pc.student_admin);
  const have = others.filter((pc) => pc.state === "current").length;
  const names = admins.map((pc) => pc.pc_name).join(", ");
  const count = (tone: string, n: number, text: string) => (
    <div className={`min-w-0 flex-1 basis-44 rounded-md px-4 py-3 ${tone}`}>
      <strong className="block font-tall text-4xl leading-none font-extrabold">{n}</strong>
      <span className="font-semibold break-words">{text}</span>
    </div>
  );
  return (
    <Card title={t("windows.title")} help={t("windows.help")}>
      <Button
        kind="secondary"
        small
        icon="check"
        className="mb-4"
        disabled={KEYS.every((key) => windows[key])}
        onClick={() => onChange(Object.fromEntries(KEYS.map((key) => [key, true])))}
      >
        {t("windows.all")}
      </Button>
      <div className="space-y-3.5">
        {KEYS.map((key) => (
          <div key={key} className="flex flex-wrap items-start gap-x-3 gap-y-1">
            <Check
              label={t(`windows.${key}`)}
              help={t(`windows.${key}_help`)}
              on={windows[key]}
              onChange={(value) => onChange({ [key]: value })}
            />
            {key === "installs_locked" && windows.installs_locked && (
              <Tag tone={partly ? "yellow" : "green"}>{t(partly ? "windows.partly" : "windows.fully")}</Tag>
            )}
          </div>
        ))}
      </div>
      {partly && (
        <Note role="note" className="mt-3">
          <strong className="font-extrabold">{t("windows.partly_title")}</strong>{" "}
          <span className="font-normal">{t(applockerOk ? "windows.partly_text" : "windows.partly_later")}</span>
        </Note>
      )}
      {on && published && pcs.length > 0 && (
        <>
          <div className="mt-5 flex flex-wrap gap-1.5">
            {count("bg-ok-soft text-ok", have, t("windows.have"))}
            {others.length > have && count("bg-sun-soft text-warn", others.length - have, t("windows.waiting"))}
            {admins.length > 0 && count("bg-danger-soft text-danger-strong", admins.length, t("windows.admins", { names }))}
          </div>
          <p className="mt-2.5 text-sm text-muted">
            {[t("windows.sign_in"), admins.length > 0 && t("windows.admins_help", { names })].filter(Boolean).join(" ")}
          </p>
        </>
      )}
    </Card>
  );
}
