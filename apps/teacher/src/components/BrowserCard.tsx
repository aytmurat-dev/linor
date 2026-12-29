import type { BrowserPolicy } from "@linor/proto";
import { Card, Note, t } from "@linor/ui-kit";
import { Check } from "./Check";

/** Settings of Chrome and Edge (5.5). */
export function BrowserCard({ browser, ready, onChange }: {
  browser: BrowserPolicy;
  /** The stores have the extension. */
  ready: boolean;
  onChange: (part: Partial<BrowserPolicy>) => void;
}) {
  return (
    <Card title={t("browser.title")}>
      <div className="space-y-3">
        <Check
          label={t("browser.force_extension")}
          on={browser.force_extension}
          // An old draft may have it on: switching it off is always possible.
          disabled={!ready && !browser.force_extension}
          onChange={(force_extension) => onChange({ force_extension })}
        />
        {!ready && <Note role="note">{t("browser.not_published")}</Note>}
        <Check
          label={t("browser.incognito")}
          on={browser.incognito}
          onChange={(incognito) => onChange({ incognito })}
        />
        <Check
          label={t("browser.devtools")}
          on={browser.devtools}
          onChange={(devtools) => onChange({ devtools })}
        />
      </div>
    </Card>
  );
}
