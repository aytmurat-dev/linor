import { Button, LicenseList, Mark, parseLicenses, t, type LicensePart } from "@linor/ui-kit";
import { useState } from "react";
import type { UiInfo } from "../api";

/** The icon beside the clock: `tray.rs`. */
const TRAY = [
  ["tray.normal", "bg-field text-white"],
  ["tray.lesson", "bg-green text-white"],
  ["tray.viewing", "bg-sun"],
] as const;

export function AboutView({ info }: { info: UiInfo }) {
  const [parts, setParts] = useState<LicensePart[]>();
  const { config } = info;
  if (parts) {
    return (
      <main className="h-full overflow-y-auto bg-white p-6">
        <div className="mb-4 flex items-center justify-between gap-4">
          <h1 className="text-2xl leading-tight font-extrabold">{t("about.licenses")}</h1>
          <Button autoFocus small kind="secondary" icon="back" onClick={() => setParts(undefined)}>
            {t("tray.about")}
          </Button>
        </div>
        <LicenseList parts={parts} />
      </main>
    );
  }
  // The list is large, so it is loaded when it is opened.
  const open = async () => setParts(parseLicenses((await import("../../../../../THIRD_PARTY.md?raw")).default));
  return (
    <main className="h-full overflow-y-auto bg-white p-6">
      <div className="mb-4 flex items-center gap-3.5">
        <Mark className="size-8.5" />
        <div>
          <h1 className="text-[1.625rem] leading-tight font-extrabold">{t("app.name")}</h1>
          <p className="text-muted">{t("about.version", { version: info.version })}</p>
        </div>
      </div>
      {config && (
        <dl className="mb-4 grid grid-cols-[auto_1fr] gap-x-4.5 gap-y-1 select-text">
          <dt className="text-muted">{t("about.pc_name")}</dt>
          <dd className="font-bold">{config.pc_name}</dd>
          <dt className="text-muted">{t("about.pc_code_long")}</dt>
          <dd className="font-mono">{config.pc_code_long}</dd>
        </dl>
      )}
      <h2 className="border-t border-line pt-4 text-xl font-extrabold">{t("about.sees")}</h2>
      <p className="mt-1">
        {t("about.privacy")}
        {config && config.log_days > 0 && ` ${t("about.privacy_log", { days: config.log_days })}`}
      </p>
      <h2 className="mt-4 text-xl font-extrabold">{t("about.tray")}</h2>
      <ul className="mt-2.5 mb-5 flex flex-col gap-2.5">
        {TRAY.map(([text, color]) => (
          <li key={text} className="flex items-center gap-3">
            <span aria-hidden className={`flex size-6.5 items-center justify-center rounded-sm ${color}`}>
              <Mark className="size-4.5" />
            </span>
            {t(text)}
          </li>
        ))}
      </ul>
      <Button small kind="secondary" onClick={() => void open()}>
        {t("about.licenses")}
      </Button>
    </main>
  );
}
