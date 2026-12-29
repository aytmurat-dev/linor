import type { UiConfig } from "@linor/proto";
import { t } from "@linor/ui-kit";

export function PendingView({ config }: { config: UiConfig }) {
  return (
    <main className="flex h-full flex-col justify-between bg-sun px-6 py-5">
      <h1 className="text-lg leading-tight font-extrabold">{t("pending.title")}</h1>
      <p className="font-mono text-[2.5rem] leading-none font-bold tracking-wide">{config.pc_code}</p>
      <div className="text-sm leading-snug">
        <p>{t("pending.help")}</p>
        <p className="mt-1">
          {t("pending.code_long")}: <span className="font-mono">{config.pc_code_long}</span>
        </p>
      </div>
    </main>
  );
}
