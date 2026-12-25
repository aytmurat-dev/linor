//! A zip with the logs and a summary for the support (8.6.6).

use crate::error::Result;
use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use zip::write::SimpleFileOptions;
use zip::ZipWriter;

/// Files of the log directory. Keys and databases live elsewhere and have no such names.
pub fn log_files(dir: &Path) -> Vec<PathBuf> {
    let entries = std::fs::read_dir(dir).into_iter().flatten().flatten();
    let mut files: Vec<PathBuf> = entries
        .filter(|e| e.file_type().is_ok_and(|t| t.is_file()))
        .filter(|e| e.file_name().to_string_lossy().contains(".log"))
        .map(|e| e.path())
        .collect();
    files.sort();
    files
}

/// The last `max` bytes of the logs of one program, the oldest line first.
pub fn log_tail(dir: &Path, name: &str, max: u64) -> String {
    let mut files = log_files(dir);
    files.retain(|f| {
        f.file_name()
            .is_some_and(|n| n.to_string_lossy().starts_with(name))
    });
    let mut parts = Vec::new();
    let mut left = max;
    // The names end with the date.
    for path in files.iter().rev() {
        let mut bytes = Vec::new();
        let read = File::open(path).and_then(|mut file| {
            let len = file.metadata()?.len();
            file.seek(SeekFrom::Start(len.saturating_sub(left)))?;
            file.take(left).read_to_end(&mut bytes)
        });
        left -= read.unwrap_or_default() as u64;
        parts.push(String::from_utf8_lossy(&bytes).into_owned());
        if left == 0 {
            break;
        }
    }
    parts.reverse();
    parts.concat()
}

/// `texts`: names and contents of the other files.
pub fn write(
    out: &Path,
    summary: &str,
    logs: &[PathBuf],
    texts: &[(String, String)],
) -> Result<()> {
    let mut zip = ZipWriter::new(File::create(out)?);
    let options = SimpleFileOptions::default();
    zip.start_file("summary.txt", options)
        .map_err(io::Error::from)?;
    zip.write_all(summary.as_bytes())?;
    for (name, text) in texts {
        zip.start_file(name.as_str(), options)
            .map_err(io::Error::from)?;
        zip.write_all(text.as_bytes())?;
    }
    for path in logs {
        // A log of a former day may be deleted meanwhile.
        let Ok(mut log) = File::open(path) else {
            continue;
        };
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        zip.start_file(format!("logs/{name}"), options)
            .map_err(io::Error::from)?;
        io::copy(&mut log, &mut zip)?;
    }
    zip.finish().map_err(io::Error::from)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_logs_and_the_summary() {
        let dir = std::env::temp_dir().join(format!("linor-diag-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(dir.join("x.log")).unwrap();
        for name in [
            "agent.log.2026-01-02",
            "agent.log.2026-01-01",
            "identity.key",
            "a.sqlite",
        ] {
            std::fs::write(dir.join(name), name).unwrap();
        }
        let out = dir.join("out.zip");
        // `agent.log.2026-01-02` is the whole text of the newer file.
        assert_eq!(log_tail(&dir, "agent", 25), "01-01agent.log.2026-01-02");
        assert_eq!(log_tail(&dir, "agent", 5), "01-02");
        assert_eq!(log_tail(&dir, "launcher", 5), "");
        let texts = [("pcs/a.txt".to_owned(), "a".to_owned())];
        write(&out, "summary", &log_files(&dir), &texts).unwrap();
        let mut zip = zip::ZipArchive::new(File::open(&out).unwrap()).unwrap();
        let names: Vec<_> = zip.file_names().map(|n| n.unwrap().into_owned()).collect();
        assert_eq!(
            names,
            [
                "summary.txt",
                "pcs/a.txt",
                "logs/agent.log.2026-01-01",
                "logs/agent.log.2026-01-02"
            ]
        );
        let text = io::read_to_string(zip.by_name("summary.txt").unwrap()).unwrap();
        assert_eq!(text, "summary");
        std::fs::remove_dir_all(dir).unwrap();
    }
}
