import { Licenses, t } from "@linor/ui-kit";
import type { UiInfo } from "../api";

export function AboutView({ info }: { info: UiInfo }) {
  const { config } = info;
  return (
    <main className="h-full overflow-y-auto bg-white p-5">
      <h1 className="text-xl font-semibold">{t("app.name")}</h1>
      <p className="mb-3 text-muted">{t("about.version", { version: info.version })}</p>
      {config && (
        <dl className="mb-3 grid grid-cols-[auto_1fr] gap-x-4 gap-y-1 select-text">
          <dt className="text-muted">{t("about.pc_name")}</dt>
          <dd>{config.pc_name}</dd>
          <dt className="text-muted">{t("about.pc_code")}</dt>
          <dd className="font-mono">{config.pc_code}</dd>
          <dt className="text-muted">{t("about.pc_code_long")}</dt>
          <dd className="font-mono text-xs leading-5">{config.pc_code_long}</dd>
        </dl>
      )}
      <p className="border-t border-line pt-3">{t("about.privacy")}</p>
      <Licenses load={() => import("../../../../../THIRD_PARTY.md?raw")} />
    </main>
  );
}
