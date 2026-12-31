import type { UiConfig } from "@linor/proto";
import { t } from "@linor/ui-kit";

export function PendingView({ config }: { config: UiConfig }) {
  return (
    <main className="flex h-full flex-col justify-between bg-sun px-6 py-5.5">
      <h1 className="text-[1.1875rem] leading-tight font-extrabold">{t("pending.title")}</h1>
      <strong className="font-mono text-[1.5625rem] leading-none whitespace-nowrap">{config.pc_code_long}</strong>
      <p className="flex items-center gap-3.5 leading-snug font-semibold">
        <span aria-hidden className="flex shrink-0 gap-1">
          {[0, 1, 2].map((i) => (
            <span
              key={i}
              className="h-3.25 w-4.5 animate-[wait_1.3s_ease-in-out_infinite] rounded-[1px] bg-ink"
              style={{ animationDelay: `${i * 0.22}s` }}
            />
          ))}
        </span>
        {t("pending.help")}
      </p>
    </main>
  );
}
