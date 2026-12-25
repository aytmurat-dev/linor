//! Log files shared by all programs: one file per day, 14 days kept.

use crate::consts::{BUILD, BUILD_TIME_MS, LOG_LEVEL_FILE};
use crate::diag::log_files;
use crate::error::Result;
use crate::time::now_ms;
use std::collections::VecDeque;
use std::fs::OpenOptions;
use std::io::{self, Write};
use std::path::Path;
use std::sync::{Mutex, PoisonError};
use tracing_appender::non_blocking::WorkerGuard;
use tracing_appender::rolling::{RollingFileAppender, Rotation};
use tracing_subscriber::layer::SubscriberExt;
use tracing_subscriber::util::SubscriberInitExt;
use tracing_subscriber::{fmt, EnvFilter};

const KEEP_FILES: usize = 14;
/// Lines over this size are dropped until the next day: a log must never fill the disk.
const MAX_DAY_BYTES: u64 = 20 << 20;
const DAY_MS: i64 = 86_400_000;
const SHORT_TEXT: usize = 200;
/// More lines are dropped while nobody takes them.
const MAX_LINES: usize = 50;

/// Third-party crates are limited to warnings: their messages are not reviewed for secrets.
const FILTER: &str = "warn,linor_core=info,linor_net=info,linor_win=info,linor_store=info,\
     linor_agent=info,linor_launcher=info,linor_helper=info,linor_student_ui=info,\
     linor_student_setup=info,linor_teacher=info";

/// Only the own programs may tell more: see `FILTER`.
fn filter(dir: &Path) -> EnvFilter {
    let level = std::fs::read_to_string(dir.join(LOG_LEVEL_FILE)).unwrap_or_default();
    match level.trim() {
        "debug" => EnvFilter::new(FILTER.replace("=info", "=debug")),
        _ => EnvFilter::new(FILTER),
    }
}

/// Text of another computer for a log or an answer: one short line.
pub fn short_text(text: &str) -> String {
    text.chars()
        .take(SHORT_TEXT)
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect()
}

/// Stops writing when the file of the day is full.
struct Capped<W> {
    inner: W,
    day: i64,
    written: u64,
}

impl<W: Write> Capped<W> {
    fn write_at(&mut self, buf: &[u8], day: i64) -> io::Result<usize> {
        if day != self.day {
            (self.day, self.written) = (day, 0);
        }
        let before = self.written;
        self.written = before.saturating_add(buf.len() as u64);
        if self.written <= MAX_DAY_BYTES {
            self.inner.write_all(buf)?;
        } else if before <= MAX_DAY_BYTES {
            self.inner.write_all(b"the log of this day is full\n")?;
        }
        Ok(buf.len())
    }
}

impl<W: Write> Write for Capped<W> {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.write_at(buf, now_ms() / DAY_MS)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.inner.flush()
    }
}

/// A panic of a background thread or task is otherwise seen by nobody.
fn log_panics() {
    let default = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let text = info.payload_as_str().unwrap_or_default();
        let place = info.location().map(ToString::to_string);
        tracing::error!(place, "panic: {}", short_text(text));
        default(info);
    }));
}

/// Size of the files that were written to on `day`: a program may start many times in a day.
fn written_on(dir: &Path, name: &str, day: i64) -> u64 {
    let files = log_files(dir).into_iter().filter(|f| {
        let file = f.file_name().unwrap_or_default().to_string_lossy();
        file.starts_with(name)
    });
    files
        .filter_map(|f| std::fs::metadata(f).ok())
        .filter(|meta| {
            let at = meta.modified().ok();
            let at = at.and_then(|at| at.duration_since(std::time::UNIX_EPOCH).ok());
            at.is_some_and(|at| at.as_millis() as i64 / DAY_MS == day)
        })
        .map(|meta| meta.len())
        .sum()
}

/// Adds the lines of a short run, such as an installation, to one file.
pub fn append(path: &Path) -> Result<()> {
    let file = OpenOptions::new().create(true).append(true).open(path)?;
    let _ = tracing_subscriber::registry()
        .with(EnvFilter::new(FILTER))
        .with(fmt::layer().with_ansi(false).with_writer(Mutex::new(file)))
        .try_init();
    Ok(())
}

/// Lines of a program without a log file, until the agent takes them.
pub struct Lines(Mutex<VecDeque<String>>);

impl Lines {
    /// The lines since the last call.
    pub fn take(&self) -> Vec<String> {
        let mut lines = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        lines.drain(..).collect()
    }
}

impl Write for &Lines {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        let mut lines = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        // The first ones tell the reason.
        if lines.len() < MAX_LINES {
            lines.push_back(short_text(String::from_utf8_lossy(buf).trim_end()));
        }
        Ok(buf.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

/// For the helper and the student UI: the agent writes their lines to its log (V08C-09).
pub fn keep_lines() -> &'static Lines {
    static LINES: Lines = Lines(Mutex::new(VecDeque::new()));
    let _ = tracing_subscriber::registry()
        .with(EnvFilter::new(FILTER))
        .with(
            fmt::layer()
                .with_ansi(false)
                .without_time()
                .with_writer(|| &LINES),
        )
        .try_init();
    log_panics();
    &LINES
}

/// Starts logging to `<dir>/<name>.<date>`, for example `agent.log.2026-01-31`.
/// Keep the returned guard alive: dropping it writes the remaining lines.
pub fn init(dir: &Path, name: &str, console: bool) -> Result<WorkerGuard> {
    std::fs::create_dir_all(dir)?;
    let file = RollingFileAppender::builder()
        .rotation(Rotation::DAILY)
        .filename_prefix(name)
        .max_log_files(KEEP_FILES)
        .build(dir)
        .map_err(std::io::Error::other)?;
    let day = now_ms() / DAY_MS;
    let file = Capped {
        inner: file,
        day,
        written: written_on(dir, name, day),
    };
    let (writer, guard) = tracing_appender::non_blocking(file);
    // A second call (tests) keeps the first subscriber.
    let _ = tracing_subscriber::registry()
        .with(filter(dir))
        .with(fmt::layer().with_ansi(false).with_writer(writer))
        .with(console.then(fmt::layer))
        .try_init();
    log_panics();
    let version = env!("CARGO_PKG_VERSION");
    tracing::info!("{name}: version {version}, build {BUILD}, made {BUILD_TIME_MS}");
    Ok(guard)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_full_log_waits_for_the_next_day() {
        let mut log = Capped {
            inner: Vec::new(),
            day: 5,
            written: MAX_DAY_BYTES - 5,
        };
        for line in ["one\n", "two\n", "three\n"] {
            assert_eq!(log.write_at(line.as_bytes(), 5).unwrap(), line.len());
        }
        assert_eq!(log.inner, b"one\nthe log of this day is full\n");
        log.write_at(b"four\n", 6).unwrap();
        assert!(log.inner.ends_with(b"full\nfour\n"));
    }

    #[test]
    fn lines_wait_for_the_agent() {
        let lines = Lines(Mutex::default());
        for n in 0..=MAX_LINES {
            (&lines)
                .write_all(format!("line {n}\n").as_bytes())
                .unwrap();
        }
        let taken = lines.take();
        assert_eq!((taken.len(), taken[0].as_str()), (MAX_LINES, "line 0"));
        assert!(lines.take().is_empty());
    }

    #[test]
    fn details_only_when_asked_and_only_of_the_own_programs() {
        let dir = std::env::temp_dir().join(format!("linor-level-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        assert!(!filter(&dir).to_string().contains("debug"));
        std::fs::write(dir.join(LOG_LEVEL_FILE), "debug\r\n").unwrap();
        let text = filter(&dir).to_string();
        assert!(text.contains("linor_agent=debug") && text.contains("warn"));
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn foreign_text_is_one_short_line() {
        assert_eq!(short_text("a\nb\u{1b}[31m"), "a b [31m");
        assert_eq!(short_text(&"\u{45e}".repeat(1000)).chars().count(), 200);
    }
}
