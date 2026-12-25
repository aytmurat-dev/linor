//! Start order of the agent (1.3.10) and its Windows tasks.

use crate::app::{App, Config, VERSION};
use crate::freeze::is_servicing_session;
use crate::run::Agent;
use crate::state;
use crate::unpair;
use crate::update::report_version;
use crate::win::children::{supervise, Children};
use crate::win::ensure::ensure_loop;
use crate::win::links::{Check, Pipes};
use crate::win::WindowsPlatform;
use anyhow::{Context, Result};
use linor_core::consts::{
    AGENT_DB_FILE, BIN_DIR, DB_DIR, EXIT_RESTART, HELPER_EXE, LOGS_DIR, STUDENT_UI_EXE,
};
use linor_core::time::now_ms;
use linor_store::Db;
use linor_win::event::NamedEvent;
use linor_win::netcfg::guard_dns_restore;
use linor_win::paths::{data_dir, ensure_data_dirs};
use linor_win::process::{process_exe_path, stop_programs_in};
use serde_json::json;
use std::sync::atomic::Ordering;
use std::sync::Arc;
use std::time::Duration;

/// Returns the exit code.
pub fn run(console: bool, stop_event: &str) -> Result<i32> {
    #[cfg(feature = "crash_on_start")]
    std::thread::spawn(|| {
        std::thread::sleep(Duration::from_secs(2));
        std::process::exit(1);
    });
    // Without a log the work goes on.
    let _guard = linor_core::logging::init(&data_dir().join(LOGS_DIR), "agent.log", console)
        .inspect_err(|e| eprintln!("log: {e}"));
    tracing::info!("agent {VERSION} starts");
    let result = start(stop_event);
    match &result {
        Ok(code) => tracing::info!(code, "agent stopped"),
        Err(e) => tracing::error!("agent failed: {e:#}"),
    }
    result
}

fn start(stop_event: &str) -> Result<i32> {
    let data = ensure_data_dirs().context("data directories")?;
    let db = Db::open(&data.join(DB_DIR).join(AGENT_DB_FILE)).context("database")?;
    unpair::clean(&data, &db, || Ok(guard_dns_restore(&data)?));
    match linor_win::sysinfo::machine_id() {
        Ok(Some(id)) => {
            if let Err(e) = state::forget_copied_identity(&data, &id) {
                tracing::error!("identity: {e:#}");
            }
        }
        Ok(None) => {}
        Err(e) => tracing::error!("machine: {e}"),
    }
    let loaded = state::load(&data, now_ms())?;
    let app = App::new(Config::new(data), loaded, db, Arc::new(WindowsPlatform));
    let state = app.state();
    tracing::info!(state = state.as_str(), "state");
    let detail = json!({"ver": VERSION, "state": state});
    app.db.log_event("boot", None, Some(&detail));
    if let Err(e) = report_version(&app) {
        tracing::error!("last version: {e:#}");
    }
    watch_stop_event(&app, stop_event)?;

    let runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()?;
    let result = runtime.block_on(serve(app.clone()));
    // A blocking call (PowerShell) must not hold the exit back.
    runtime.shutdown_timeout(Duration::from_secs(1));
    app.db.flush()?;
    result?;
    let restart = app.update.restart.load(Ordering::SeqCst);
    Ok(if restart { EXIT_RESTART } else { 0 })
}

async fn serve(app: Arc<App>) -> Result<()> {
    let own = process_exe_path(std::process::id())?;
    let dir = own.parent().context("directory of the agent")?;
    if let Err(e) = stop_programs_in(
        &app.cfg.data_dir.join(BIN_DIR),
        &[HELPER_EXE, STUDENT_UI_EXE],
    ) {
        tracing::error!("old processes: {e}");
    }
    let pipes = Pipes::create(dir).context("pipes")?;
    let children = Arc::new(Children::new(dir, &pipes.helper_name, &pipes.ui_name));
    let expected = children.clone();
    let check: Check = Arc::new(move |role, pid| expected.is_expected(role, pid));
    let pipes = tokio::spawn(pipes.serve(app.clone(), check));
    let mut tasks = vec![tokio::spawn(ensure_loop(app.clone(), dir.into()))];
    if !is_servicing_session(&app).await {
        tasks.push(tokio::spawn(supervise(app.clone(), children.clone())));
    }
    let result = Agent::run(app.clone()).await;
    for task in tasks {
        task.abort();
    }
    app.open_screen().await;
    pipes.abort();
    children.stop_all();
    result
}

/// The launcher signals this event when the service has to stop.
fn watch_stop_event(app: &Arc<App>, name: &str) -> Result<()> {
    let event = match NamedEvent::open(name) {
        Ok(event) => event,
        Err(e) => {
            // Started by hand: there is no launcher.
            tracing::warn!("no stop event: {e}");
            return Ok(());
        }
    };
    let app = app.clone();
    std::thread::Builder::new()
        .name("stop-event".into())
        .spawn(move || {
            event.wait(None);
            app.shutdown.send_replace(true);
        })?;
    Ok(())
}
