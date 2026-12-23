import { type Lang, LANGS, SelectField, t, type TextKey } from "@linor/ui-kit";

const NAMES: Record<Lang, TextKey> = {
  "uz-Latn": "lang.uz_latn",
  "uz-Cyrl": "lang.uz_cyrl",
  kaa: "lang.kaa",
  ru: "lang.ru",
};

/** `kaa` has no translation yet, so it is offered only where it is already chosen (8.8.4). */
export function LangField({ label, value, onChange }: {
  label: string;
  value: string;
  onChange: (lang: Lang) => void;
}) {
  return (
    <SelectField
      label={label}
      value={value}
      onChange={(lang) => onChange(lang as Lang)}
      options={LANGS.filter((l) => l !== "kaa" || value === l).map((l) => ({ value: l, text: t(NAMES[l]) }))}
    />
  );
}
