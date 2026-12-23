//! `cargo xtask translit`: makes `uz-Cyrl.json` from `uz-Latn.json` (8.8).

use anyhow::{Context, Result};
use std::collections::BTreeMap;
use std::path::Path;

type Table = BTreeMap<String, String>;

const APOSTROPHES: [char; 6] = [
    '\'', '\u{2019}', '\u{2018}', '\u{02BB}', '\u{02BC}', '\u{0060}',
];

/// Longer ones first: `yo'q` is й + ў.
const PAIRS: [(&str, &str); 7] = [
    ("o'", "ў"),
    ("g'", "ғ"),
    ("sh", "ш"),
    ("ch", "ч"),
    ("yo", "ё"),
    ("yu", "ю"),
    ("ya", "я"),
];

const LETTERS: [(char, char); 25] = [
    ('a', 'а'),
    ('b', 'б'),
    ('d', 'д'),
    ('e', 'е'),
    ('f', 'ф'),
    ('g', 'г'),
    ('h', 'ҳ'),
    ('i', 'и'),
    ('j', 'ж'),
    ('k', 'к'),
    ('l', 'л'),
    ('m', 'м'),
    ('n', 'н'),
    ('o', 'о'),
    ('p', 'п'),
    ('q', 'қ'),
    ('r', 'р'),
    ('s', 'с'),
    ('t', 'т'),
    ('u', 'у'),
    ('v', 'в'),
    ('x', 'х'),
    ('y', 'й'),
    ('z', 'з'),
    ('\'', 'ъ'),
];

pub struct Rules {
    /// Lower-case words that stay Latin, also with an ending: `PIN'lar`.
    keep: Vec<String>,
    /// Ready forms by the lower-case Latin word; `*` at the end allows any ending.
    exceptions: Table,
}

fn read<T: serde::de::DeserializeOwned>(root: &Path, name: &str) -> Result<T> {
    let path = root.join("locales").join(name);
    let text = std::fs::read_to_string(&path).with_context(|| path.display().to_string())?;
    serde_json::from_str(&text).with_context(|| path.display().to_string())
}

/// The first letter follows the case of the original.
fn like(original: &str, text: &str) -> String {
    let upper = original.chars().next().is_some_and(char::is_uppercase);
    let mut chars = text.chars();
    match chars.next() {
        Some(first) if upper => first.to_uppercase().chain(chars).collect(),
        _ => text.to_owned(),
    }
}

/// A file name, an address or an option of a command.
fn is_technical(token: &str) -> bool {
    let token = token.trim_matches(|c: char| ",:;!?()[]\"".contains(c));
    let inner = token.trim_end_matches(['.', ',']);
    let bytes = inner.as_bytes();
    inner.contains(['\\', '_', '^', '|'])
        || inner.starts_with("--")
        || inner.contains("://")
        || (inner.starts_with('.') && bytes.get(1).is_some_and(u8::is_ascii_alphanumeric))
        || bytes.windows(3).any(|w| {
            matches!(w[1], b'.' | b'/')
                && w[0].is_ascii_alphanumeric()
                && w[2].is_ascii_alphanumeric()
        })
}

impl Rules {
    pub fn load(root: &Path) -> Result<Self> {
        Ok(Self {
            keep: read(root, "translit-keep.json")?,
            exceptions: read(root, "translit-exceptions.json")?,
        })
    }

    fn word(&self, word: &str) -> String {
        let lower = word.to_lowercase();
        for kept in &self.keep {
            if lower == *kept {
                return word.to_owned();
            }
            if let Some(ending) = lower.strip_prefix(kept.as_str()) {
                if let Some(ending) = ending.strip_prefix(['\'', '-']) {
                    // Every kept word is ASCII, so the length is the same in both.
                    return format!("{}-{}", &word[..kept.len()], self.letters(ending, false));
                }
            }
        }
        if let Some(ready) = self.exceptions.get(&lower) {
            return like(word, ready);
        }
        for (stem, ready) in &self.exceptions {
            let ending = stem.strip_suffix('*').and_then(|s| lower.strip_prefix(s));
            if let Some(ending) = ending {
                return like(word, ready) + &self.letters(ending, false);
            }
        }
        self.letters(word, true)
    }

    /// `start`: the text begins a word.
    fn letters(&self, text: &str, start: bool) -> String {
        let mut out = String::new();
        let mut rest = text;
        while let Some(first) = rest.chars().next() {
            let lower: String = rest.chars().take(2).flat_map(char::to_lowercase).collect();
            let begins = start && rest.len() == text.len();
            let (taken, letter) = if begins && lower == "ye" {
                (2, "е")
            } else if begins && lower.starts_with('e') {
                (1, "э")
            } else if let Some((_, to)) = PAIRS
                .iter()
                .find(|(from, _)| *from == lower)
                // In `yo'` the apostrophe belongs to `o`.
                .filter(|_| lower != "yo" || !rest[2..].starts_with('\''))
            {
                (2, *to)
            } else {
                let to = LETTERS.iter().find(|(from, _)| lower.starts_with(*from));
                match to {
                    Some((_, to)) => {
                        let to = to.to_string();
                        out += &if first.is_uppercase() {
                            to.to_uppercase()
                        } else {
                            to
                        };
                    }
                    None => out.push(first),
                }
                rest = &rest[first.len_utf8()..];
                continue;
            };
            out += &like(rest, letter);
            rest = &rest[taken..];
        }
        out
    }

    pub fn text(&self, text: &str) -> String {
        let mut out = String::new();
        let mut rest = text;
        while let Some(start) = rest.find("{{") {
            let Some(end) = rest[start..].find("}}") else {
                break;
            };
            out += &self.plain(&rest[..start], out.is_empty());
            out += &rest[start..start + end + 2];
            rest = &rest[start + end + 2..];
        }
        out + &self.plain(rest, rest.len() == text.len())
    }

    /// `fresh`: not the ending of a word that a variable begins.
    fn plain(&self, text: &str, fresh: bool) -> String {
        let text: String = text
            .chars()
            .map(|c| if APOSTROPHES.contains(&c) { '\'' } else { c })
            .collect();
        let mut out = String::new();
        for token in text.split_inclusive(char::is_whitespace) {
            if is_technical(token.trim_end()) {
                out += token;
                continue;
            }
            let part = |c: char| c.is_alphabetic() || c == '\'' || c == '-';
            let mut rest = token;
            while !rest.is_empty() {
                let end = rest.find(|c| !part(c)).unwrap_or(rest.len());
                let (word, next) = rest.split_at(end);
                let joined = !fresh && out.is_empty();
                out += &match word {
                    "" => String::new(),
                    _ if joined => self.letters(word, false),
                    _ => self.compound(word),
                };
                let sign = next.chars().next().map_or(0, char::len_utf8);
                out += &next[..sign];
                rest = &next[sign..];
            }
        }
        out
    }

    /// `flesh-disk`: every part is a word, unless the whole is a kept one.
    fn compound(&self, word: &str) -> String {
        let bare = word.trim_matches('\'');
        if self
            .keep
            .iter()
            .any(|k| bare.to_lowercase().starts_with(k.as_str()))
        {
            let whole = self.word(bare);
            if whole.is_ascii() || whole.contains('-') {
                return whole;
            }
        }
        let parts: Vec<String> = word.split('-').map(|w| self.word(w)).collect();
        parts.join("-")
    }
}

pub fn make(root: &Path) -> Result<Table> {
    let rules = Rules::load(root)?;
    let latin: Table = read(root, "uz-Latn.json")?;
    // Names of the languages are the same in every language.
    let text = |k: &str, v: &str| {
        if k.starts_with("lang.") {
            v.to_owned()
        } else {
            rules.text(v)
        }
    };
    Ok(latin.iter().map(|(k, v)| (k.clone(), text(k, v))).collect())
}

/// Texts that may not fit on the page (8.8.6).
fn long(root: &Path, latin: &Table) -> Result<Vec<String>> {
    let mut found = Vec::new();
    for lang in ["uz-Cyrl", "kaa", "ru"] {
        let table: Table = read(root, &format!("{lang}.json"))?;
        for (key, text) in &table {
            let source = latin.get(key).map_or(0, |t| t.chars().count());
            if text.chars().count() * 10 > source * 16 {
                found.push(format!("{lang} {key}: {text}"));
            }
        }
    }
    Ok(found)
}

pub fn run(root: &Path) -> Result<()> {
    let table = make(root)?;
    let path = root.join("locales").join("uz-Cyrl.json");
    std::fs::write(&path, serde_json::to_string_pretty(&table)? + "\n")?;
    println!("{}: {} texts", path.display(), table.len());
    let long = long(root, &read(root, "uz-Latn.json")?)?;
    println!("longer than 1.6 of the source: {}", long.len());
    for line in long {
        println!("  {line}");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn letters_and_words() {
        let root = crate::repo_root().unwrap();
        let rules = Rules::load(&root).unwrap();
        for (latin, cyrillic) in [
            ("O'zbekcha yo'q, yo\u{2018}l", "Ўзбекча йўқ, йўл"),
            ("Yopish. Yangi yuklash", "Ёпиш. Янги юклаш"),
            ("G'alaba SHAHAR chegara", "Ғалаба ШАҲАР чегара"),
            ("Ekran, yetarli, e'tibor", "Экран, етарли, эътибор"),
            ("ma\u{02BC}lumot qat'iy", "маълумот қатъий"),
            ("PIN'lar Excel'ga LAN'dagi", "PIN-лар Excel-га LAN-даги"),
            ("Kompyuterlar paroli, parol", "Компьютерлар пароли, пароль"),
            (
                "Siz {{name}}misiz? {{count}} ta",
                "Сиз {{name}}мисиз? {{count}} та",
            ),
            (
                "telegram.exe, --force, C:\\LinorData va .lnrroom faylini",
                "telegram.exe, --force, C:\\LinorData ва .lnrroom файлини",
            ),
            ("\"Hammasiga\" (o'chiq)", "\"Ҳаммасига\" (ўчиқ)"),
        ] {
            assert_eq!(rules.text(latin), cyrillic);
        }
    }

    #[test]
    fn the_file_is_up_to_date_and_has_no_forgotten_words() {
        let root = crate::repo_root().unwrap();
        let made = make(&root).unwrap();
        let stored: Table = read(&root, "uz-Cyrl.json").unwrap();
        assert_eq!(stored, made, "run `cargo xtask translit`");
        for (key, text) in made.iter().filter(|(k, _)| !k.starts_with("lang.")) {
            for word in text.split(|c: char| !c.is_alphabetic()) {
                let latin = word.chars().any(|c| c.is_ascii_alphabetic());
                assert!(!latin || word.is_ascii(), "{key}: {word}");
            }
        }
    }
}
