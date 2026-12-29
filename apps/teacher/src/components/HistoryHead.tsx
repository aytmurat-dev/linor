import { Segments, t } from "@linor/ui-kit";
import type { ReactNode } from "react";
import { useStore } from "../store";

/** The head of the reports and of the journal: two sides of one page. */
export function HistoryHead({ children }: { children?: ReactNode }) {
  const page = useStore((s) => s.page);
  return (
    <header className="mb-6 flex flex-wrap items-center gap-x-6 gap-y-3">
      <h1 className="text-[2rem] leading-tight font-extrabold tracking-tight">{t("nav.history")}</h1>
      <Segments
        label={t("nav.history")}
        value={page === "journal" ? "journal" : "reports"}
        options={[
          { value: "reports", text: t("report.title") },
          { value: "journal", text: t("journal.title") },
        ]}
        onChange={(next) => useStore.setState({ page: next })}
      />
      <div className="ml-auto">{children}</div>
    </header>
  );
}
