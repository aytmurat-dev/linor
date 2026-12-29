import { Licenses, Mark, t } from "@linor/ui-kit";
import type { UiInfo } from "../api";

/** The icon beside the clock: `tray.rs`. */
const TRAY = [
  ["tray.normal", "bg-field text-white"],
  ["tray.lesson", "bg-green text-white"],
  ["tray.viewing", "bg-sun"],
] as const;

export function AboutView({ info }: { info: UiInfo }) {
  const { config } = info;
  return (
    <main className="h-full overflow-y-auto bg-white p-6">
      <div className="mb-4 flex items-center gap-3">
        <Mark className="size-9" />
        <div>
          <h1 className="text-2xl leading-tight font-extrabold">{t("app.name")}</h1>
          <p className="text-sm text-muted">{t("about.version", { version: info.version })}</p>
        </div>
      </div>
      {config && (
        <dl className="mb-3 grid grid-cols-[auto_1fr] gap-x-4 gap-y-1 select-text">
          <dt className="text-muted">{t("about.pc_name")}</dt>
          <dd className="font-bold">{config.pc_name}</dd>
          <dt className="text-muted">{t("about.pc_code")}</dt>
          <dd className="font-mono">{config.pc_code}</dd>
          <dt className="text-muted">{t("about.pc_code_long")}</dt>
          <dd className="font-mono text-xs leading-5">{config.pc_code_long}</dd>
        </dl>
      )}
      <h2 className="border-t border-line pt-4 text-lg font-extrabold">{t("about.sees")}</h2>
      <p className="mt-1">{t("about.privacy")}</p>
      <h2 className="mt-4 text-lg font-extrabold">{t("about.tray")}</h2>
      <ul className="mt-2 flex flex-col gap-1.5">
        {TRAY.map(([text, color]) => (
          <li key={text} className="flex items-center gap-2.5">
            <span aria-hidden className={`flex size-6 items-center justify-center rounded-sm ${color}`}>
              <Mark className="size-4.5" />
            </span>
            {t(text)}
          </li>
        ))}
      </ul>
      <Licenses load={() => import("../../../../../THIRD_PARTY.md?raw")} />
    </main>
  );
}
