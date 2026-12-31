//! Names and places of the transferred files (7.4).

use std::fs::Metadata;
use std::path::{Path, PathBuf};

pub(crate) const MAX_NAME: usize = 120;
const MAX_PATH: usize = 200;
const MAX_PARTS: usize = 16;
const FORBIDDEN: [char; 9] = ['\\', '/', ':', '*', '?', '"', '<', '>', '|'];

/// Characters that hide the real end of a name: `ish<U+202E>xcod.exe` looks like a document.
fn is_hidden(c: char) -> bool {
    matches!(c, '\u{200B}'..='\u{200F}' | '\u{202A}'..='\u{202E}' | '\u{2066}'..='\u{2069}')
}

fn is_bad(c: char) -> bool {
    FORBIDDEN.contains(&c) || c.is_control() || is_hidden(c)
}

/// Windows runs these, or a link in them, when a person only wants to look. Scripts that the
/// students write themselves (`js`, `bat`, `ps1`, `vbs`) are works and not here.
const RUNS: [&str; 21] = [
    "appref-ms",
    "chm",
    "com",
    "cpl",
    "exe",
    "hta",
    "jar",
    "jse",
    "library-ms",
    "lnk",
    "msc",
    "msi",
    "msp",
    "pif",
    "scf",
    "scr",
    "search-ms",
    "searchconnector-ms",
    "settingcontent-ms",
    "url",
    "vbe",
];

/// A double click on this file starts a program.
pub fn is_program(name: &str) -> bool {
    let ext = name.rsplit_once('.').map(|(_, ext)| ext);
    ext.is_some_and(|ext| RUNS.iter().any(|r| ext.eq_ignore_ascii_case(r)))
}

/// Windows opens a device under these names, with any extension.
fn is_device(name: &str) -> bool {
    let stem = name.split('.').next().unwrap_or_default().trim_end();
    let stem = stem.to_ascii_uppercase();
    let port = stem
        .strip_prefix("COM")
        .or_else(|| stem.strip_prefix("LPT"));
    matches!(&*stem, "CON" | "PRN" | "AUX" | "NUL")
        || port.is_some_and(|n| {
            let mut n = n.chars();
            matches!(n.next(), Some('0'..='9' | '¹' | '²' | '³')) && n.next().is_none()
        })
}

/// The name of one file or folder.
pub fn valid_name(name: &str) -> bool {
    (1..=MAX_NAME).contains(&name.chars().count())
        && !name.contains(is_bad)
        && !name.ends_with(['.', ' '])
        && !is_device(name)
}

/// A path below the chosen folder; its parts are separated with `/`. Explorer cannot open or
/// delete what is much deeper.
pub fn valid_rel_path(path: &str) -> bool {
    path.chars().count() <= MAX_PATH
        && path.split('/').count() <= MAX_PARTS
        && path.split('/').all(valid_name)
}

/// Turns any text, for example the name of a person, into the name of a folder.
pub fn safe_name(text: &str) -> String {
    let clean: String = text
        .chars()
        .map(|c| if is_bad(c) { '_' } else { c })
        .take(MAX_NAME)
        .collect();
    let mut clean = clean.replace("..", "__");
    if is_device(&clean) {
        clean = std::iter::once('_')
            .chain(clean.chars())
            .take(MAX_NAME)
            .collect();
    }
    if clean.is_empty() || clean.ends_with(['.', ' ']) {
        clean.pop();
        clean.push('_');
    }
    clean
}

/// `a.txt`, `a (2).txt`, `a (3).txt` and so on.
pub fn numbered(dir: &Path, name: &str) -> impl Iterator<Item = PathBuf> {
    let (dir, name) = (dir.to_owned(), name.to_owned());
    (1u32..).map(move |n| {
        if n == 1 {
            return dir.join(&name);
        }
        match name.rsplit_once('.').filter(|(stem, _)| !stem.is_empty()) {
            Some((stem, ext)) => dir.join(format!("{stem} ({n}).{ext}")),
            None => dir.join(format!("{name} ({n})")),
        }
    })
}

/// The first of these paths that nothing has.
pub fn free_path(dir: &Path, name: &str) -> PathBuf {
    numbered(dir, name)
        .find(|path| std::fs::symlink_metadata(path).is_err())
        .unwrap_or_else(|| dir.join(name))
}

/// A junction, a symbolic link or another reparse point.
pub fn is_link(meta: &Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        const REPARSE_POINT: u32 = 0x400;
        meta.file_attributes() & REPARSE_POINT != 0
    }
    #[cfg(not(windows))]
    meta.file_type().is_symlink()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_cannot_leave_the_folder() {
        for good in [
            "a",
            "1-dars.docx",
            ".gitignore",
            "O'quvchi ishi (2).txt",
            "ў",
            "console.txt",
            "COM10",
            "LPT",
        ] {
            assert!(valid_name(good), "{good}");
        }
        assert!(valid_name(&"ў".repeat(120)));
        let long = "a".repeat(121);
        let device = format!("nul.{}", "a".repeat(116));
        let bad = [
            "CON",
            "nul.txt",
            "Aux .c",
            "com1",
            "LPT³.x",
            &device,
            "",
            ".",
            "..",
            "a.",
            "a ",
            r"a\b",
            "a/b",
            "C:",
            "a*",
            "a?",
            "\"",
            "<",
            ">",
            "|",
            "a\nb",
            &long,
            "ish\u{202E}xcod.exe",
            "a\u{200B}",
            "\u{2066}a",
        ];
        for bad in bad {
            assert!(!valid_name(bad), "{bad}");
            let safe = safe_name(bad);
            assert!(valid_name(&safe), "{bad} -> {safe}");
        }
        assert_eq!(safe_name("Ali: 5/A"), "Ali_ 5_A");
        assert_eq!(safe_name(&format!("{} b", "a".repeat(119))).len(), 120);
        assert!(valid_rel_path("a/b/c.txt") && valid_name("referat...docx"));
        for bad in [
            "", "/a", "a/", "a//b", "../a", "a/../b", r"C:\a", "a/C:/b", r"\\h\s",
        ] {
            assert!(!valid_rel_path(bad), "{bad}");
        }
        assert!(valid_rel_path(&["a"; 16].join("/")) && !valid_rel_path(&["a"; 17].join("/")));
        assert!(!valid_rel_path(
            &["a".repeat(100), "b".repeat(100)].join("/")
        ));
    }

    #[test]
    fn programs_are_known_by_the_last_part() {
        for name in ["ish.docx.lnk", "a.EXE", ".url", "x.library-ms"] {
            assert!(is_program(name), "{name}");
        }
        for name in [
            "exe",
            "a.exe.txt",
            "a.docx",
            "sayt.js",
            "a.bat",
            "a.ps1",
            "a.vbs",
        ] {
            assert!(!is_program(name), "{name}");
        }
    }

    #[test]
    fn a_used_name_gets_a_number() {
        let dir = std::env::temp_dir().join(format!("linor-files-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        for wanted in ["a.b.txt", "a.b (2).txt", "a.b (3).txt"] {
            let path = free_path(&dir, "a.b.txt");
            assert_eq!(path, dir.join(wanted));
            std::fs::write(path, "1").unwrap();
        }
        for name in [".env", "a"] {
            std::fs::write(dir.join(name), "1").unwrap();
        }
        assert_eq!(free_path(&dir, ".env"), dir.join(".env (2)"));
        assert_eq!(free_path(&dir, "a"), dir.join("a (2)"));
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
