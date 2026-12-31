import { Button, LicenseList, Mark, parseLicenses, t, type LicensePart } from "@linor/ui-kit";
import { useEffect, useState } from "react";
import { PAGE, PageHead } from "../components/PageHead";
import { useStore } from "../store";

/** The programs of others that Linor is made of. */
export function LicensesPage({ version, onBack }: { version: string; onBack: () => void }) {
  const run = useStore((s) => s.run);
  const [parts, setParts] = useState<LicensePart[]>([]);
  // The list is large, so it is loaded when it is opened.
  useEffect(() => {
    void run(async () => setParts(parseLicenses((await import("../../../../THIRD_PARTY.md?raw")).default)));
  }, [run]);
  return (
    <main className={PAGE}>
      <PageHead title={t("settings.licenses")} help={`Linor Teacher ${version}`}>
        <Button kind="secondary" icon="back" onClick={onBack}>
          {t("settings.title")}
        </Button>
      </PageHead>
      <div className="flex flex-wrap items-start gap-x-14 gap-y-8">
        <section className="flex max-w-90 flex-[1_1_17.5rem] flex-col gap-3">
          <Mark className="size-16" />
          <p className="text-[1.0625rem]">{t("settings.licenses_text")}</p>
        </section>
        <section className="min-w-0 flex-[999_1_32.5rem]">
          <LicenseList parts={parts} />
        </section>
      </div>
    </main>
  );
}
