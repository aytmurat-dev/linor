import i18next from "i18next";
import { initReactI18next } from "react-i18next";
import kaa from "../../../locales/kaa.json";
import ru from "../../../locales/ru.json";
import uzCyrl from "../../../locales/uz-Cyrl.json";
import uzLatn from "../../../locales/uz-Latn.json";

export const LANGS = ["uz-Latn", "uz-Cyrl", "kaa", "ru"] as const;
export type Lang = (typeof LANGS)[number];
export type TextKey = keyof typeof uzLatn;

const SOURCE: Lang = "uz-Latn";

void i18next.use(initReactI18next).init({
  resources: {
    "uz-Latn": { translation: uzLatn },
    "uz-Cyrl": { translation: uzCyrl },
    kaa: { translation: kaa },
    ru: { translation: ru },
  },
  lng: SOURCE,
  fallbackLng: SOURCE,
  // Keys are flat and contain dots.
  keySeparator: false,
  nsSeparator: false,
  // React escapes the text itself.
  interpolation: { escapeValue: false },
  initAsync: false,
});

/** Unknown codes fall back to the source language. */
export function setLang(lang: string): void {
  const known = (LANGS as readonly string[]).includes(lang) ? lang : SOURCE;
  document.documentElement.lang = known;
  void i18next.changeLanguage(known);
}

export function t(key: TextKey, params?: Record<string, string | number>): string {
  return i18next.t(key, params ?? {});
}

/** Text for an error code (F.6.7): `error.<code>`, or the general text for unknown codes. */
export function errorText(code: string, params?: Record<string, unknown>): string {
  const key = `error.${code}`;
  return i18next.t(i18next.exists(key) ? key : "error.internal", params ?? {});
}
