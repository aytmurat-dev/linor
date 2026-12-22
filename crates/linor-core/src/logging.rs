//! Log files shared by all programs: one file per day, 14 days kept.

use crate::error::Result;
use std::path::Path;
use tracing_appender::non_blocking::WorkerGuard;
use tracing_appender::rolling::{RollingFileAppender, Rotation};
use tracing_subscriber::layer::SubscriberExt;
use tracing_subscriber::util::SubscriberInitExt;
use tracing_subscriber::{fmt, EnvFilter};

const KEEP_FILES: usize = 14;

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
    let (writer, guard) = tracing_appender::non_blocking(file);
    // Third-party crates are limited to warnings: their messages are not reviewed for secrets.
    let filter = EnvFilter::new(
        "warn,linor_core=info,linor_net=info,linor_win=info,linor_store=info,\
         linor_agent=info,linor_launcher=info,linor_helper=info,linor_student_ui=info,\
         linor_teacher=info",
    );
    // A second call (tests) keeps the first subscriber.
    let _ = tracing_subscriber::registry()
        .with(filter)
        .with(fmt::layer().with_ansi(false).with_writer(writer))
        .with(console.then(fmt::layer))
        .try_init();
    Ok(guard)
}
