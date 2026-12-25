//! Helpers of the unit tests.

use std::path::{Path, PathBuf};

pub struct TempDir(PathBuf);

impl TempDir {
    pub fn new() -> Self {
        let dir = std::env::temp_dir().join(format!("linor-teacher-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        Self(dir)
    }

    pub fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Texts and numbers of one sheet of an XLSX file, row by row.
pub fn sheet(path: &Path, number: usize) -> Vec<Vec<String>> {
    let mut book = zip::ZipArchive::new(std::fs::File::open(path).unwrap()).unwrap();
    let mut read = |name: &str| std::io::read_to_string(book.by_name(name).unwrap()).unwrap();
    let inner = |text: &str, tag: &str| -> String {
        let begin = text.find(&format!("<{tag}")).map(|at| &text[at..]);
        let begin = begin.and_then(|t| t.split_once('>')).map(|(_, t)| t);
        let text = begin.and_then(|t| t.split_once(&format!("</{tag}>")));
        text.map_or(String::new(), |(t, _)| t.replace("&apos;", "'"))
    };
    let strings = read("xl/sharedStrings.xml");
    let strings: Vec<_> = strings
        .split("<si>")
        .skip(1)
        .map(|s| inner(s, "t"))
        .collect();
    let rows = read(&format!("xl/worksheets/sheet{number}.xml"));
    let cell = |text: &str| match text.split('>').next().unwrap().contains("t=\"s\"") {
        true => strings[inner(text, "v").parse::<usize>().unwrap()].clone(),
        false => inner(text, "v"),
    };
    let rows = rows.split("<row ").skip(1);
    rows.map(|row| row.split("<c ").skip(1).map(cell).collect())
        .collect()
}
