//! Commands of the pages (1.8.13, 1.9.10).

use crate::app::App;
use crate::db::{M_LANG, M_MY_NAME, M_ORG_NAME};
use crate::discovery::Discovery;
use crate::engine::{snapshot, RoomSnapshot};
use crate::error::{AppError, Result};
use crate::lesson::{ActionResult, Targets};
use crate::{
    agents, freeze, journal, layer, lesson, link, org, policy, rooms, scan, templates, update,
};
use linor_core::consts::{DEFAULT_LANG, LANGS};
use linor_core::crypto::Pk;
use linor_core::policy::base::PolicySettings;
use linor_core::proto::{FreezeSetArgs, GuardNowData, PowerAction, TemplateInfo};
use serde::Serialize;
use std::path::PathBuf;
use std::sync::Arc;
use tauri::{AppHandle, State};
use uuid::Uuid;

type AppState<'a> = State<'a, Arc<App>>;

/// Password functions take about a second and must not block the window.
async fn blocking<T: Send + 'static>(
    app: &AppState<'_>,
    f: impl FnOnce(&App) -> Result<T> + Send + 'static,
) -> Result<T> {
    let app = Arc::clone(app);
    tokio::task::spawn_blocking(move || f(&app))
        .await
        .map_err(AppError::internal)?
}

#[derive(Debug, Serialize)]
pub struct Status {
    configured: bool,
    org_name: Option<String>,
    version: &'static str,
    admin_unlocked: bool,
    backup_stale: bool,
}

#[tauri::command]
pub fn app_status(app: AppState) -> Result<Status> {
    Ok(Status {
        configured: app.org_pk()?.is_some(),
        org_name: app.db.meta(M_ORG_NAME)?,
        version: env!("CARGO_PKG_VERSION"),
        admin_unlocked: app.admin.is_unlocked(),
        backup_stale: app.db.backup_stale()?,
    })
}

#[tauri::command]
pub async fn org_create(
    app: AppState<'_>,
    org_name: String,
    my_name: String,
    password: String,
) -> Result<()> {
    blocking(&app, move |app| {
        org::create(app, &org_name, &my_name, &password)
    })
    .await
}

#[tauri::command]
pub async fn org_restore(
    app: AppState<'_>,
    path: PathBuf,
    password: String,
    my_name: String,
) -> Result<()> {
    blocking(&app, move |app| {
        org::restore(app, &path, &password, &my_name)
    })
    .await
}

#[tauri::command]
pub fn backup_export(app: AppState, path: PathBuf) -> Result<()> {
    app.admin.key()?;
    org::export_backup(&app, &path)
}

#[tauri::command]
pub async fn admin_unlock(app: AppState<'_>, password: String) -> Result<()> {
    blocking(&app, move |app| org::unlock(app, &password)).await
}

#[tauri::command]
pub fn admin_lock(app: AppState) {
    app.admin.lock();
}

#[tauri::command]
pub fn room_list(app: AppState) -> Result<Vec<rooms::RoomInfo>> {
    rooms::list(&app)
}

#[tauri::command]
pub fn room_create(app: AppState, name: String) -> Result<Uuid> {
    rooms::create(&app, &name)
}

#[tauri::command]
pub fn room_rename(app: AppState, room_id: Uuid, name: String) -> Result<()> {
    rooms::rename(&app, room_id, &name)
}

#[tauri::command]
pub async fn room_delete(app: AppState<'_>, room_id: Uuid) -> Result<()> {
    link::delete_room(&app, room_id).await
}

#[tauri::command]
pub fn room_export(app: AppState, room_id: Uuid, path: PathBuf) -> Result<()> {
    rooms::export(&app, room_id, &path)
}

#[derive(Debug, Serialize)]
pub struct Settings {
    lang: String,
    my_name: String,
}

#[tauri::command]
pub fn settings_get(app: AppState) -> Result<Settings> {
    Ok(Settings {
        lang: app.db.meta(M_LANG)?.unwrap_or_else(|| DEFAULT_LANG.into()),
        my_name: app.db.meta(M_MY_NAME)?.unwrap_or_default(),
    })
}

#[tauri::command]
pub async fn settings_set(app: AppState<'_>, lang: String, my_name: String) -> Result<()> {
    if !LANGS.contains(&lang.as_str()) {
        return Err(AppError::new("bad_request"));
    }
    if app.db.meta(M_MY_NAME)?.is_some_and(|n| n != my_name.trim()) {
        org::rename_me(&app, &my_name)?;
        link::reopen(&app).await;
    }
    app.db.set_meta(M_LANG, &lang)
}

// ---- room and lesson ----

#[tauri::command]
pub async fn room_select(app: AppState<'_>, room_id: Option<Uuid>) -> Result<()> {
    link::select_room(&app, room_id).await
}

/// Current state for a page that has just been opened.
#[tauri::command]
pub fn room_state(app: AppState) -> Result<Option<RoomSnapshot>> {
    snapshot(&app)
}

#[tauri::command]
pub async fn lesson_start(app: AppState<'_>, room_id: Uuid) -> Result<()> {
    lesson::start(&app, room_id).await
}

#[tauri::command]
pub async fn lesson_end(app: AppState<'_>) -> Result<()> {
    lesson::end(&app).await
}

#[tauri::command]
pub async fn lock_set(
    app: AppState<'_>,
    targets: Targets,
    on: bool,
    text: String,
) -> Result<Vec<ActionResult>> {
    lesson::lock_set(&app, &targets, on, text).await
}

#[tauri::command]
pub async fn msg_send(
    app: AppState<'_>,
    targets: Targets,
    text: String,
    duration_s: u32,
) -> Result<Vec<ActionResult>> {
    lesson::msg_send(&app, &targets, text, duration_s).await
}

#[tauri::command]
pub async fn power_send(
    app: AppState<'_>,
    targets: Targets,
    action: PowerAction,
    delay_s: u32,
) -> Result<Vec<ActionResult>> {
    lesson::power_send(&app, &targets, action, delay_s).await
}

/// Confirmed closing: the lesson ends first.
#[tauri::command]
pub async fn app_quit(app: AppState<'_>, handle: AppHandle) -> Result<()> {
    if app.engine.lesson_active() {
        if let Err(e) = lesson::end(&app).await {
            tracing::error!("lesson end: {e}");
        }
    }
    handle.exit(0);
    Ok(())
}

// ---- computers ----

#[tauri::command]
pub fn agent_list(app: AppState) -> Result<Vec<agents::AgentInfo>> {
    agents::list(&app)
}

#[tauri::command]
pub async fn agent_approve(
    app: AppState<'_>,
    agent_pk: Pk,
    pc_name: String,
    code_tail: Option<String>,
) -> Result<()> {
    agents::approve(&app, &agent_pk, &pc_name, code_tail.as_deref()).await
}

#[tauri::command]
pub async fn agent_approve_all(
    app: AppState<'_>,
    room_id: Uuid,
    agent_pks: Vec<Pk>,
    prefix: String,
) -> Result<Vec<ActionResult>> {
    agents::approve_all(&app, room_id, &agent_pks, &prefix).await
}

#[tauri::command]
pub fn agent_reject(app: AppState, agent_pk: Pk) -> Result<()> {
    agents::reject(&app, &agent_pk)
}

#[tauri::command]
pub fn agent_restore(app: AppState, agent_pk: Pk) -> Result<()> {
    agents::restore(&app, &agent_pk)
}

#[tauri::command]
pub async fn agent_rename(app: AppState<'_>, agent_pk: Pk, pc_name: String) -> Result<()> {
    agents::rename(&app, &agent_pk, &pc_name).await
}

#[tauri::command]
pub fn agent_remove(app: AppState, agent_pk: Pk) -> Result<()> {
    agents::remove(&app, &agent_pk)
}

#[tauri::command]
pub fn scan_ranges_get(app: AppState, room_id: Uuid) -> Result<Vec<String>> {
    app.db.scan_ranges(room_id)
}

#[tauri::command]
pub fn scan_ranges_set(app: AppState, room_id: Uuid, ranges: Vec<String>) -> Result<()> {
    app.admin.key()?;
    app.db.room(room_id)?;
    scan::expand(&ranges)?;
    app.db.set_scan_ranges(room_id, &ranges)
}

#[tauri::command]
pub async fn scan_now(
    app: AppState<'_>,
    discovery: State<'_, Arc<Discovery>>,
    room_id: Uuid,
) -> Result<()> {
    app.admin.key()?;
    discovery.scan_now(room_id).await
}

// ---- internet rules ----

/// The canonical form of a rule typed by a person.
#[tauri::command]
pub fn rule_normalize(text: String) -> Result<String> {
    policy::normalize(&text)
}

#[tauri::command]
pub fn policy_draft_get(app: AppState, room_id: Uuid) -> Result<PolicySettings> {
    app.admin.check()?;
    Ok(app.db.policy(room_id)?.draft)
}

#[tauri::command]
pub fn policy_draft_set(app: AppState, room_id: Uuid, draft: PolicySettings) -> Result<()> {
    policy::set_draft(&app, room_id, &draft)
}

#[tauri::command]
pub async fn policy_import_rules(
    app: AppState<'_>,
    path: PathBuf,
    list: policy::List,
    existing: Vec<String>,
) -> Result<policy::Imported> {
    app.admin.key()?;
    blocking(&app, move |_| policy::import_file(&path, list, &existing)).await
}

#[tauri::command]
pub async fn policy_publish(app: AppState<'_>, room_id: Uuid) -> Result<Vec<ActionResult>> {
    policy::publish(&app, room_id).await
}

#[tauri::command]
pub fn policy_status(app: AppState, room_id: Uuid) -> Result<policy::PolicyStatus> {
    policy::status(&app, room_id)
}

#[tauri::command]
pub fn policy_copy_from(app: AppState, room_id: Uuid, from_room_id: Uuid) -> Result<()> {
    policy::copy_from(&app, room_id, from_room_id)
}

// ---- rules of the lesson and the journal; open to the teacher ----

#[tauri::command]
pub async fn layer_set(app: AppState<'_>, change: layer::LayerChange) -> Result<Vec<ActionResult>> {
    layer::set(&app, change).await
}

#[tauri::command]
pub async fn layer_clear(app: AppState<'_>) -> Result<Vec<ActionResult>> {
    layer::clear(&app).await
}

#[tauri::command]
pub fn template_save(app: AppState, name: String) -> Result<Uuid> {
    templates::save(&app, &name)
}

#[tauri::command]
pub fn template_list(app: AppState) -> Result<Vec<TemplateInfo>> {
    templates::list(&app)
}

#[tauri::command]
pub async fn template_delete(app: AppState<'_>, template_id: Uuid) -> Result<()> {
    templates::delete(&app, template_id).await
}

#[tauri::command]
pub async fn template_apply(app: AppState<'_>, template_id: Uuid) -> Result<Vec<ActionResult>> {
    layer::use_template(&app, template_id).await
}

/// The program in use and the last hosts of one connected computer.
#[tauri::command]
pub async fn guard_now(app: AppState<'_>, agent_pk: Pk) -> Result<GuardNowData> {
    link::guard_now(&app, &agent_pk).await
}

#[tauri::command]
pub async fn logs_query(
    app: AppState<'_>,
    filter: journal::LogFilter,
) -> Result<journal::JournalPage> {
    blocking(&app, move |app| journal::query(app, &filter)).await
}

// ---- updates of the student programs ----

#[tauri::command]
pub async fn update_load_package(app: AppState<'_>, path: PathBuf) -> Result<()> {
    blocking(&app, move |app| update::load(app, &path)).await
}

#[tauri::command]
pub fn update_status(app: AppState) -> Result<update::UpdateStatus> {
    update::status(&app)
}

/// Returns at once; `update_status` shows the progress.
#[tauri::command]
pub async fn update_push(app: AppState<'_>, targets: Targets) -> Result<()> {
    let jobs = update::push(&app, &targets)?;
    let app = Arc::clone(&app);
    tokio::spawn(async move { update::deliver(&app, jobs).await });
    Ok(())
}

#[tauri::command]
pub fn update_auto_set(app: AppState, on: bool) -> Result<()> {
    update::set_auto(&app, on)
}

#[tauri::command]
pub async fn freeze_status(app: AppState<'_>, room_id: Uuid) -> Result<Vec<freeze::PcFreeze>> {
    freeze::status(&app, room_id).await
}

#[tauri::command]
pub async fn freeze_set(
    app: AppState<'_>,
    room_id: Uuid,
    targets: Targets,
    args: FreezeSetArgs,
) -> Result<Vec<ActionResult>> {
    freeze::set(&app, room_id, &targets, &args).await
}
