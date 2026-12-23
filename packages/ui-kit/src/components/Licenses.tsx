import { useState } from "react";
import { t } from "../i18n";

/** The list is large, so it is loaded when it is opened. */
export function Licenses({ load }: { load: () => Promise<{ default: string }> }) {
  const [text, setText] = useState("");
  return (
    <details
      className="mt-3 border-t border-line pt-3"
      onToggle={(e) => {
        if (e.currentTarget.open && text === "") void load().then((file) => setText(file.default));
      }}
    >
      <summary className="cursor-pointer">{t("about.licenses")}</summary>
      <pre className="mt-2 max-h-64 overflow-auto text-xs select-text">{text}</pre>
    </details>
  );
}
