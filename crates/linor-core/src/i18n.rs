//! Translations for text shown without a WebView (F.6).

use crate::consts::DEFAULT_LANG;
use std::collections::BTreeMap;
use std::sync::OnceLock;

const FILES: [(&str, &str); 4] = [
    ("uz-Latn", include_str!("../../../locales/uz-Latn.json")),
    ("uz-Cyrl", include_str!("../../../locales/uz-Cyrl.json")),
    ("kaa", include_str!("../../../locales/kaa.json")),
    ("ru", include_str!("../../../locales/ru.json")),
];

type Table = BTreeMap<String, String>;

fn tables() -> &'static BTreeMap<&'static str, Table> {
    static TABLES: OnceLock<BTreeMap<&'static str, Table>> = OnceLock::new();
    TABLES.get_or_init(|| {
        FILES
            .iter()
            .map(|(lang, text)| (*lang, serde_json::from_str(text).unwrap_or_default()))
            .collect()
    })
}

/// Text of `key` in `lang` with `{{name}}` replaced from `params`.
/// Falls back to `uz-Latn`, then to the key itself.
pub fn t(lang: &str, key: &str, params: &[(&str, &str)]) -> String {
    let find = |l: &str| tables().get(l).and_then(|table| table.get(key));
    let mut text = find(lang)
        .or_else(|| find(DEFAULT_LANG))
        .cloned()
        .unwrap_or_else(|| key.to_owned());
    for (name, value) in params {
        text = text.replace(&format!("{{{{{name}}}}}"), value);
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn files_have_the_same_keys_and_no_empty_values() {
        let parsed: Vec<(&str, Table)> = FILES
            .iter()
            .map(|(lang, text)| (*lang, serde_json::from_str(text).expect(lang)))
            .collect();
        let keys: Vec<&String> = parsed[0].1.keys().collect();
        for (lang, table) in &parsed {
            assert_eq!(table.keys().collect::<Vec<_>>(), keys, "{lang}");
            for (key, value) in table {
                assert!(!value.trim().is_empty(), "{lang}: {key}");
                let ok = |c: char| c.is_ascii_lowercase() || c.is_ascii_digit() || "_.".contains(c);
                assert!(key.contains('.') && key.chars().all(ok), "{key}");
            }
        }
    }

    /// Names in `{{...}}`, sorted.
    fn variables(text: &str) -> Vec<&str> {
        let parts = text.split("{{").skip(1);
        let mut names: Vec<_> = parts.filter_map(|p| Some(p.split_once("}}")?.0)).collect();
        names.sort_unstable();
        names
    }

    #[test]
    fn variables_are_the_same_in_every_language() {
        let source: Table = serde_json::from_str(FILES[0].1).unwrap();
        for (lang, text) in FILES {
            let table: Table = serde_json::from_str(text).unwrap();
            for (key, value) in &table {
                assert_eq!(variables(value), variables(&source[key]), "{lang}: {key}");
            }
        }
    }

    #[test]
    fn uzbek_latin_uses_only_the_ascii_apostrophe() {
        let table: Table = serde_json::from_str(FILES[0].1).unwrap();
        for (key, value) in table {
            let bad = ['\u{2019}', '\u{2018}', '\u{02BB}', '\u{02BC}', '\u{0060}'];
            assert!(!value.contains(bad), "{key}: {value}");
        }
    }

    #[test]
    fn fallback() {
        assert_eq!(t("uz-Latn", "app.name", &[]), "Linor");
        assert_eq!(t("xx", "app.name", &[]), "Linor");
        assert_eq!(t("ru", "no.such_{{n}}", &[("n", "1")]), "no.such_1");
    }
}
