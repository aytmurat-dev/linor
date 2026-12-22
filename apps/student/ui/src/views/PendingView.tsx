import type { UiConfig } from "@linor/proto";
import { t } from "@linor/ui-kit";

export function PendingView({ config }: { config: UiConfig }) {
  return (
    <main className="flex h-full flex-col justify-center border-2 border-accent bg-white px-4 text-center">
      <p>{t("pending.title")}</p>
      <p className="my-1 font-mono text-3xl font-semibold tracking-wide">{config.pc_code}</p>
      <p className="text-xs text-muted">
        {t("pending.code_long")}: <span className="font-mono">{config.pc_code_long}</span>
      </p>
    </main>
  );
}
