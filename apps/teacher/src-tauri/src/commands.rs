//! Commands of the pages (1.8.13, 1.9.10).
//!
//! `command(async)`: whatever waits for the database runs outside the thread of the window. What
//! has to stay in its order (keys, sound) is without it.

use crate::app::App;
use crate::db::{
    self, Seats, M_DEMO_MBPS, M_FORMER_PERMIT, M_LANG, M_MY_NAME, M_NET_MBPS, M_ORG_NAME,
};
use crate::discovery::Discovery;
use crate::engine::{snapshot, RoomSnapshot};
use crate::error::{AppError, Result};
use crate::exam::{self, ExamArgs, ExamTemplate};
use crate::internet::{self, InternetInfo};
use crate::lesson::{ActionResult, Targets};
use crate::quiz::{self, Quiz};
use crate::reports::ReportFilter;
use crate::students::{ImportResult, PinCard, StudentInfo};
use crate::{
    agents, audio, demo, files, freeze, input, installs, journal, layer, lesson, link, lists, org,
    pairing, permits, policy, reports, revocations, rooms, roster, rotation, scan, seats, soft,
    students, templates, update, view, wallpaper, winget,
};
use linor_core::consts::{DEFAULT_LANG, LANGS, SUPPORT_CONTACT};
use linor_core::crypto::Pk;
use linor_core::policy::base::PolicySettings;
use linor_core::proto::{DemoMode, FreezeSetArgs, InputEvent, InputMode, PowerAction};
use linor_core::wallpaper::WallpaperStyle;
use serde::Serialize;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::Ordering;
use std::sync::Arc;
use tauri::ipc::{Channel, InvokeBody, Request, Response};
use tauri::{AppHandle, Manager, State, Window};
use uuid::Uuid;

type AppState<'a> = State<'a, Arc<App>>;

/// Why there is no `App`: every other command fails then.
#[derive(Debug, Clone, Serialize)]
pub struct StartFailure {
    pub code: Option<String>,
    pub error: String,
    pub dir: PathBuf,
}

#[tauri::command]
pub fn start_failure(handle: AppHandle) -> Option<StartFailure> {
    handle
        .try_state::<StartFailure>()
        .map(|f| f.inner().clone())
}

#[tauri::command(async)]
pub fn start_folder(handle: AppHandle) -> Result<()> {
    let failure = start_failure(handle).ok_or_else(|| AppError::new("not_found"))?;
    #[cfg(windows)]
    linor_win::shell::open(&failure.dir).map_err(AppError::file)?;
    Ok(())
}

#[tauri::command]
pub fn start_quit(handle: AppHandle) {
    handle.exit(1);
}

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
    /// The request for a permit was written; the permit is awaited (8.1.1).
    joining: bool,
    /// First characters of the key of this application.
    key_code: String,
    access: org::Access,
    /// A deputy administrator has to choose a password first.
    needs_password: bool,
    permit_until_ms: Option<i64>,
    /// The list of revoked permits has to be signed again (8.2.2).
    revocations_stale: bool,
    org_name: Option<String>,
    /// The installer of the students shows the same code.
    org_code: Option<String>,
    version: &'static str,
    /// Empty until the owner of the program gives it.
    contact: &'static str,
    admin_unlocked: bool,
    backup_stale: bool,
    /// The computers refuse this application until it gets a new permit.
    key_lost: bool,
    /// The permit is for all rooms, and there is one that the application does not know.
    unknown_room: bool,
    /// SQLite has found damage: some rows may not be written.
    db_damaged: bool,
    /// Permit of the computer whose backup was restored, until somebody decides about it.
    former_permit: Option<Uuid>,
}

#[tauri::command(async)]
pub fn app_status(app: AppState) -> Result<Status> {
    let access = org::access(&app)?;
    let unknown = access != org::Access::Owner && app.unknown_room.load(Ordering::Relaxed);
    Ok(Status {
        db_damaged: db::is_damaged(),
        former_permit: org::former(&app)?.filter(|_| access == org::Access::Owner),
        key_lost: org::key_lost(&app)?,
        unknown_room: unknown && permits::for_all_rooms(&app)?,
        configured: app.org_pk()?.is_some(),
        joining: permits::joining(&app)?,
        key_code: permits::key_code(&app.teacher.public()),
        needs_password: access == org::Access::Deputy && org::new_admin_key(&app)?.is_some(),
        permit_until_ms: permits::until_ms(&app)?,
        revocations_stale: app.revocations.is_stale(),
        access,
        org_name: app.db.meta(M_ORG_NAME)?,
        org_code: app.org_pk()?.map(|pk| pk.pc_code()),
        version: env!("CARGO_PKG_VERSION"),
        contact: SUPPORT_CONTACT,
        admin_unlocked: app.admin.is_unlocked(),
        // Only the owner of the key makes backups.
        backup_stale: access == org::Access::Owner && app.db.backup_stale()?,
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
) -> Result<Option<Uuid>> {
    blocking(&app, move |app| {
        org::restore(app, &path, &password, &my_name)
    })
    .await
}

#[tauri::command]
pub async fn diag_save(app: AppState<'_>, path: PathBuf) -> Result<()> {
    let texts = agents::diag(&app).await?;
    blocking(&app, move |app| app.save_diag(&path, &texts)).await
}

#[tauri::command(async)]
pub fn backup_export(app: AppState, path: PathBuf) -> Result<()> {
    app.admin.key()?;
    org::export_backup(&app, &path)
}

#[tauri::command]
pub async fn recovery_create(app: AppState<'_>, path: PathBuf, password: String) -> Result<()> {
    blocking(&app, move |app| rotation::create(app, &path, &password)).await
}

#[tauri::command]
pub async fn org_rotate(
    app: AppState<'_>,
    path: PathBuf,
    recovery_password: String,
    password: String,
) -> Result<()> {
    blocking(&app, move |app| {
        rotation::rotate(app, &path, &recovery_password, &password)
    })
    .await?;
    link::reopen(&app).await;
    Ok(())
}

#[tauri::command(async)]
pub fn org_key_info(app: AppState) -> Result<rotation::KeyInfo> {
    rotation::info(&app)
}

#[tauri::command]
pub async fn admin_unlock(app: AppState<'_>, password: String) -> Result<()> {
    blocking(&app, move |app| org::unlock(app, &password)).await
}

#[tauri::command]
pub async fn admin_set_password(app: AppState<'_>, password: String) -> Result<()> {
    blocking(&app, move |app| org::set_password(app, &password)).await
}

#[tauri::command]
pub async fn admin_change_password(app: AppState<'_>, old: String, new: String) -> Result<()> {
    blocking(&app, move |app| org::change_password(app, &old, &new)).await
}

// ---- teachers and permits ----

#[tauri::command(async)]
pub fn permit_ask(app: AppState, name: String, path: PathBuf) -> Result<()> {
    permits::ask(&app, &name, &path)
}

#[tauri::command(async)]
pub fn permit_join(app: AppState, path: PathBuf) -> Result<()> {
    permits::join(&app, &path)
}

#[tauri::command]
pub async fn permit_renew(app: AppState<'_>, path: PathBuf) -> Result<()> {
    permits::renew(&app, &path)?;
    link::reopen(&app).await;
    Ok(())
}

#[tauri::command(async)]
pub fn permit_candidate(app: AppState, path: PathBuf) -> Result<permits::Candidate> {
    permits::candidate(&app, &path)
}

#[tauri::command(async)]
pub fn permit_issue(app: AppState, args: permits::IssueArgs, path: PathBuf) -> Result<()> {
    permits::issue(&app, &args, &path)
}

#[tauri::command(async)]
pub fn permit_extend(app: AppState, serial: Uuid, until_ms: i64, path: PathBuf) -> Result<()> {
    permits::extend(&app, serial, until_ms, &path)
}

#[tauri::command(async)]
pub fn permit_list(app: AppState) -> Result<Vec<permits::PermitInfo>> {
    permits::list(&app)
}

#[tauri::command(async)]
pub fn permit_revoke(app: AppState, serial: Uuid) -> Result<()> {
    revocations::revoke(&app, serial)
}

/// The computer whose backup was restored is still in use.
#[tauri::command(async)]
pub fn former_keep(app: AppState) -> Result<()> {
    app.admin.key()?;
    app.db.set_meta(M_FORMER_PERMIT, "")
}

#[tauri::command]
pub async fn permit_renew_mine(app: AppState<'_>) -> Result<()> {
    revocations::renew_mine(&app)?;
    link::reopen(&app).await;
    Ok(())
}

#[tauri::command(async)]
pub fn revocations_reissue(app: AppState) -> Result<()> {
    revocations::reissue(&app)
}

#[tauri::command(async)]
pub fn revocations_waiting(app: AppState) -> Result<Vec<String>> {
    revocations::waiting(&app)
}

#[tauri::command]
pub fn admin_lock(app: AppState) {
    app.admin.lock();
}

#[tauri::command(async)]
pub fn room_list(app: AppState) -> Result<Vec<rooms::RoomInfo>> {
    rooms::list(&app)
}

#[tauri::command(async)]
pub fn room_create(app: AppState, name: String) -> Result<Uuid> {
    rooms::create(&app, &name)
}

#[tauri::command(async)]
pub fn room_rename(app: AppState, room_id: Uuid, name: String) -> Result<()> {
    rooms::rename(&app, room_id, &name)
}

#[tauri::command(async)]
pub fn room_classes(app: AppState, room_id: Uuid, classes: Vec<String>) -> Result<()> {
    rooms::set_classes(&app, room_id, &classes)
}

#[tauri::command]
pub async fn room_delete(app: AppState<'_>, room_id: Uuid) -> Result<()> {
    link::delete_room(&app, room_id).await
}

#[tauri::command(async)]
pub fn room_export(app: AppState, room_id: Uuid, path: PathBuf) -> Result<()> {
    rooms::export(&app, room_id, &path)
}

#[derive(Debug, Serialize)]
pub struct Settings {
    lang: String,
    my_name: String,
    /// Mbit/s; `None` is the usual limit.
    demo_mbps: Option<u32>,
    /// The same for all pictures over the internet.
    net_mbps: Option<u32>,
}

#[tauri::command(async)]
pub fn settings_get(app: AppState) -> Result<Settings> {
    Ok(Settings {
        lang: app.db.meta(M_LANG)?.unwrap_or_else(|| DEFAULT_LANG.into()),
        my_name: app.db.meta(M_MY_NAME)?.unwrap_or_default(),
        demo_mbps: app.db.meta(M_DEMO_MBPS)?.and_then(|v| v.parse().ok()),
        net_mbps: app.db.meta(M_NET_MBPS)?.and_then(|v| v.parse().ok()),
    })
}

#[tauri::command]
pub async fn settings_set(
    app: AppState<'_>,
    lang: String,
    my_name: String,
    demo_mbps: Option<u32>,
    net_mbps: Option<u32>,
) -> Result<()> {
    let limits = 1..=1000;
    let mut speeds = [demo_mbps, net_mbps].into_iter().flatten();
    if !LANGS.contains(&lang.as_str()) || speeds.any(|v| !limits.contains(&v)) {
        return Err(AppError::new("bad_request"));
    }
    if app.db.meta(M_MY_NAME)?.is_some_and(|n| n != my_name.trim()) {
        org::rename_me(&app, &my_name)?;
        link::reopen(&app).await;
    }
    for (key, speed) in [(M_DEMO_MBPS, demo_mbps), (M_NET_MBPS, net_mbps)] {
        let speed = speed.map(|v| v.to_string()).unwrap_or_default();
        app.db.set_meta(key, &speed)?;
    }
    app.db.set_meta(M_LANG, &lang)
}

// ---- internet ----

#[tauri::command(async)]
pub fn internet_info(app: AppState) -> Result<InternetInfo> {
    internet::info(&app)
}

#[tauri::command]
pub async fn internet_check(app: AppState<'_>, url: String) -> Result<()> {
    internet::check(&app, &url).await
}

#[tauri::command(async)]
pub fn internet_save(app: AppState, url: String) -> Result<()> {
    internet::save_url(&app, &url)
}

#[tauri::command(async)]
pub fn internet_set(app: AppState, room_id: Uuid, on: bool) -> Result<()> {
    internet::set_room(&app, room_id, on)
}

/// Moves a card in the layout of the room (7.2.1).
#[tauri::command(async)]
pub fn pc_seat_set(app: AppState, agent_pk: Pk, seat: (i64, i64)) -> Result<()> {
    app.db.set_agent_seat(&agent_pk, seat)?;
    app.engine.changed.send_replace(());
    Ok(())
}

#[tauri::command(async)]
pub fn seats_get(app: AppState, room_id: Uuid) -> Result<seats::Seating> {
    seats::get(&app, room_id)
}

#[tauri::command(async)]
pub fn seats_set(app: AppState, room_id: Uuid, seats: Seats) -> Result<()> {
    crate::seats::set(&app, room_id, &seats)
}

#[tauri::command]
pub async fn student_assign(
    app: AppState<'_>,
    agent_pk: Pk,
    student_id: Uuid,
) -> Result<Vec<ActionResult>> {
    lesson::student_assign(&app, &agent_pk, student_id).await
}

#[tauri::command]
pub async fn student_logout(app: AppState<'_>, targets: Targets) -> Result<Vec<ActionResult>> {
    lesson::student_logout(&app, &targets).await
}

// ---- sites, programs and sound ----

#[tauri::command]
pub async fn site_open(
    app: AppState<'_>,
    targets: Targets,
    url: String,
) -> Result<Vec<ActionResult>> {
    lesson::site_open(&app, &targets, url).await
}

#[tauri::command(async)]
pub fn launchers_get(app: AppState, room_id: Uuid) -> Result<Vec<lesson::LauncherInfo>> {
    lesson::launchers(&app, room_id)
}

#[tauri::command]
pub async fn app_run(
    app: AppState<'_>,
    targets: Targets,
    launcher_id: Uuid,
) -> Result<Vec<ActionResult>> {
    lesson::app_run(&app, &targets, launcher_id).await
}

#[tauri::command]
pub async fn app_close(
    app: AppState<'_>,
    targets: Targets,
    exe: String,
) -> Result<Vec<ActionResult>> {
    lesson::app_close(&app, &targets, exe).await
}

#[tauri::command]
pub async fn sound_mute(
    app: AppState<'_>,
    targets: Targets,
    on: bool,
) -> Result<Vec<ActionResult>> {
    lesson::sound_mute(&app, &targets, on).await
}

// ---- files ----

fn documents(handle: &AppHandle) -> Result<PathBuf> {
    let documents = handle.path().document_dir().map_err(AppError::file)?;
    Ok(documents.join("Linor"))
}

#[tauri::command]
pub async fn files_push(
    app: AppState<'_>,
    targets: Targets,
    paths: Vec<PathBuf>,
    folder: String,
) -> Result<files::Transfer> {
    files::push(&app, &targets, paths, folder).await
}

#[tauri::command]
pub async fn files_collect(
    app: AppState<'_>,
    handle: AppHandle,
    targets: Targets,
    folder: String,
    date: String,
    time: String,
) -> Result<files::Transfer> {
    let root = documents(&handle)?;
    files::collect(&app, &targets, folder, &root, &date, &time).await
}

/// Of those that can be read.
#[tauri::command(async)]
pub fn files_sizes(paths: Vec<String>) -> HashMap<String, u64> {
    let size = |path: String| Some((std::fs::metadata(&path).ok()?.len(), path));
    paths
        .into_iter()
        .filter_map(size)
        .map(|(size, path)| (path, size))
        .collect()
}

#[tauri::command(async)]
pub fn files_status(app: AppState) -> files::Transfer {
    files::status(&app)
}

#[tauri::command(async)]
pub fn files_cancel(app: AppState) {
    app.transfers.cancel();
}

#[tauri::command(async)]
pub fn files_open(handle: AppHandle, dir: PathBuf) -> Result<()> {
    files::open(&documents(&handle)?, &dir)
}

// ---- questions ----

fn tests(handle: &AppHandle) -> Result<PathBuf> {
    Ok(documents(handle)?.join("Tests"))
}

#[tauri::command]
pub async fn quiz_start(
    app: AppState<'_>,
    targets: Targets,
    quiz: Quiz,
) -> Result<Vec<ActionResult>> {
    quiz::start(&app, targets, quiz).await
}

#[tauri::command(async)]
pub fn quiz_next(app: AppState, at: usize) {
    quiz::next(&app, at);
}

#[tauri::command(async)]
pub fn quiz_stop(app: AppState) {
    quiz::stop(&app);
}

#[tauri::command(async)]
pub fn quiz_close(app: AppState) {
    quiz::close(&app);
}

#[tauri::command(async)]
pub fn quiz_past(app: AppState) -> Result<Vec<quiz::PastRun>> {
    quiz::past(&app)
}

#[tauri::command(async)]
pub fn quiz_delete(app: AppState, run_id: Uuid) -> Result<()> {
    quiz::delete(&app, run_id)
}

#[tauri::command(async)]
pub fn quiz_results(app: AppState, run_id: Option<Uuid>) -> Result<quiz::Results> {
    quiz::results(&app, run_id)
}

#[tauri::command(async)]
pub fn quiz_export(app: AppState, run_id: Option<Uuid>, path: PathBuf) -> Result<()> {
    quiz::export(&app, run_id, &path)
}

#[tauri::command(async)]
pub fn quiz_list(handle: AppHandle) -> Result<Vec<quiz::QuizFile>> {
    Ok(quiz::list(&tests(&handle)?))
}

#[tauri::command(async)]
pub fn quiz_load(handle: AppHandle, name: String) -> Result<Quiz> {
    quiz::load(&tests(&handle)?, &name)
}

#[tauri::command(async)]
pub fn quiz_save(handle: AppHandle, name: Option<String>, quiz: Quiz) -> Result<String> {
    quiz::save(&tests(&handle)?, name.as_deref(), &quiz)
}

// ---- exam ----

#[tauri::command]
pub async fn exam_start(app: AppState<'_>, exam: ExamArgs) -> Result<Vec<ActionResult>> {
    exam::start(&app, exam).await
}

#[tauri::command]
pub async fn exam_end(app: AppState<'_>) -> Result<Vec<ActionResult>> {
    exam::end(&app).await
}

#[tauri::command]
pub async fn exam_extend(app: AppState<'_>, minutes: u32) -> Result<Vec<ActionResult>> {
    exam::extend(&app, minutes).await
}

#[tauri::command(async)]
pub fn exam_close(app: AppState) {
    exam::close(&app);
}

#[tauri::command(async)]
pub fn exam_export(app: AppState, tz_offset_min: i32, path: PathBuf) -> Result<()> {
    exam::export(&app, &path, tz_offset_min)
}

#[tauri::command(async)]
pub fn exam_saved(app: AppState) -> Result<Vec<ExamTemplate>> {
    exam::saved(&app)
}

#[tauri::command(async)]
pub fn exam_save(app: AppState, name: String, exam: ExamArgs) -> Result<Uuid> {
    exam::save(&app, &name, &exam)
}

// ---- students ----

#[tauri::command(async)]
pub fn students_list(app: AppState) -> Result<Vec<StudentInfo>> {
    students::list(&app)
}

#[tauri::command(async)]
pub fn student_add(app: AppState, name: String, class: String) -> Result<Uuid> {
    students::add(&app, &name, &class)
}

#[tauri::command(async)]
pub fn student_edit(app: AppState, student_id: Uuid, name: String, class: String) -> Result<()> {
    students::edit(&app, student_id, &name, &class)
}

#[tauri::command(async)]
pub fn student_set_active(app: AppState, student_id: Uuid, active: bool) -> Result<()> {
    students::set_active(&app, student_id, active)
}

/// Deletes everything about the student for good.
#[tauri::command(async)]
pub fn student_delete(app: AppState, student_id: Uuid) -> Result<()> {
    students::delete(&app, student_id)
}

#[tauri::command(async)]
pub fn class_move(app: AppState, from: String, to: String) -> Result<()> {
    students::move_class(&app, &from, &to)
}

/// Up to 50 rows of what people did here.
#[tauri::command(async)]
pub fn audit_list(app: AppState, filter: db::AuditFilter) -> Result<db::AuditPage> {
    app.admin.check()?;
    let (people, actions) = app.db.audit_choices()?;
    Ok(db::AuditPage {
        rows: app.db.audit_page(&filter, 50)?,
        people,
        actions,
    })
}

#[tauri::command(async)]
pub fn students_import(app: AppState, path: PathBuf, write: bool) -> Result<ImportResult> {
    students::import_csv(&app, &path, write)
}

#[tauri::command]
pub async fn students_make_pins(app: AppState<'_>, ids: Vec<Uuid>) -> Result<Vec<PinCard>> {
    blocking(&app, move |app| students::make_pins(app, &ids)).await
}

#[tauri::command(async)]
pub fn roster_publish(app: AppState) -> Result<u64> {
    roster::publish(&app)
}

#[tauri::command(async)]
pub fn roster_info(app: AppState) -> Result<roster::RosterInfo> {
    roster::info(&app)
}

// ---- room and lesson ----

#[tauri::command]
pub async fn room_select(app: AppState<'_>, room_id: Option<Uuid>) -> Result<()> {
    link::select_room(&app, room_id).await
}

/// The teacher has looked at the internet and wants the relay tried now.
#[tauri::command]
pub async fn relay_retry(app: AppState<'_>) -> Result<()> {
    internet::retry(&app).await;
    Ok(())
}

/// Current state for a page that has just been opened.
#[tauri::command(async)]
pub fn room_state(app: AppState) -> Result<Option<RoomSnapshot>> {
    snapshot(&app)
}

#[tauri::command]
pub async fn lesson_start(
    app: AppState<'_>,
    room_id: Uuid,
    class: Option<String>,
    busy: lesson::Busy,
) -> Result<()> {
    match busy {
        lesson::Busy::Force => lesson::force(&app, room_id, class).await,
        lesson::Busy::Skip => lesson::begin(&app, room_id, class, busy).await,
        lesson::Busy::Refuse => lesson::start(&app, room_id, class).await,
    }
}

#[tauri::command]
pub async fn lesson_end(app: AppState<'_>) -> Result<Vec<Pk>> {
    lesson::end(&app).await
}

#[tauri::command(async)]
pub fn lesson_go_on(app: AppState) -> Result<()> {
    lesson::go_on(&app)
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

#[tauri::command(async)]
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

#[tauri::command(async)]
pub fn agent_reject(app: AppState, agent_pk: Pk) -> Result<()> {
    agents::reject(&app, &agent_pk)
}

#[tauri::command(async)]
pub fn agent_restore(app: AppState, agent_pk: Pk) -> Result<()> {
    agents::restore(&app, &agent_pk)
}

#[tauri::command]
pub async fn agent_rename(app: AppState<'_>, agent_pk: Pk, pc_name: String) -> Result<()> {
    agents::rename(&app, &agent_pk, &pc_name).await
}

#[tauri::command]
pub async fn agent_remove(app: AppState<'_>, agent_pk: Pk) -> Result<bool> {
    agents::remove(&app, &agent_pk).await
}

#[tauri::command(async)]
pub fn scan_ranges_get(app: AppState, room_id: Uuid) -> Result<Vec<String>> {
    app.db.scan_ranges(room_id)
}

#[tauri::command(async)]
pub fn scan_ranges_set(app: AppState, room_id: Uuid, ranges: Vec<String>) -> Result<()> {
    app.admin.touch()?;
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
    app.admin.touch()?;
    discovery.scan_now(room_id).await
}

// ---- internet rules ----

/// The canonical form of a rule typed by a person.
#[tauri::command]
pub async fn pair_start(app: AppState<'_>, room_id: Uuid) -> Result<pairing::PairCode> {
    pairing::start(&app, room_id).await
}

#[tauri::command]
pub async fn pair_stop(app: AppState<'_>) -> Result<()> {
    pairing::stop(&app).await;
    Ok(())
}

#[tauri::command]
pub fn rule_normalize(text: String) -> Result<String> {
    policy::normalize(&text)
}

#[tauri::command]
pub fn exe_normalize(text: &str) -> Result<String> {
    policy::normalize_exe(text)
}

#[tauri::command]
pub fn folder_normalize(text: &str) -> Result<String> {
    policy::normalize_folder(text)
}

#[tauri::command(async)]
pub fn policy_options(app: AppState) -> Result<policy::Options> {
    policy::options(&app)
}

#[tauri::command]
pub async fn list_import(
    app: AppState<'_>,
    path: PathBuf,
    name: String,
) -> Result<lists::ImportedList> {
    blocking(&app, move |app| lists::import(app, &path, &name)).await
}

#[tauri::command(async)]
pub fn policy_draft_get(app: AppState, room_id: Uuid) -> Result<PolicySettings> {
    app.admin.check()?;
    Ok(app.db.policy(room_id)?.draft)
}

#[tauri::command(async)]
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
    app.admin.touch()?;
    blocking(&app, move |_| policy::import_file(&path, list, &existing)).await
}

#[tauri::command]
pub async fn policy_publish(
    app: AppState<'_>,
    room_id: Uuid,
    force: bool,
) -> Result<Vec<ActionResult>> {
    policy::publish(&app, room_id, force).await
}

#[tauri::command(async)]
pub fn policy_accept(app: AppState, room_id: Uuid) -> Result<()> {
    policy::accept_elsewhere(&app, room_id)
}

#[tauri::command(async)]
pub fn policy_status(app: AppState, room_id: Uuid) -> Result<policy::PolicyStatus> {
    policy::status(&app, room_id)
}

#[tauri::command(async)]
pub fn policy_copy_from(app: AppState, room_id: Uuid, from_room_id: Uuid) -> Result<()> {
    policy::copy_from(&app, room_id, from_room_id)
}

// ---- rules of the lesson and the journal; open to the teacher ----

#[tauri::command]
pub async fn layer_set(app: AppState<'_>, change: layer::LayerChange) -> Result<Vec<ActionResult>> {
    layer::set(&app, change).await
}

#[tauri::command(async)]
pub fn request_refuse(app: AppState, agent_pk: Pk, host: String) {
    app.engine.state().refuse_request(&agent_pk, &host);
    app.engine.changed.send_replace(());
}

#[tauri::command]
pub async fn layer_clear(app: AppState<'_>) -> Result<Vec<ActionResult>> {
    layer::clear(&app).await
}

#[tauri::command(async)]
pub fn template_save(app: AppState, name: String) -> Result<Uuid> {
    templates::save(&app, &name)
}

#[tauri::command(async)]
pub fn template_list(app: AppState) -> Result<Vec<templates::SavedTemplate>> {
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
pub async fn logs_query(
    app: AppState<'_>,
    filter: journal::LogFilter,
) -> Result<journal::JournalPage> {
    blocking(&app, move |app| journal::query(app, &filter)).await
}

// ---- reports ----

#[tauri::command]
pub async fn report_people(app: AppState<'_>, filter: ReportFilter) -> Result<reports::People> {
    blocking(&app, move |app| reports::report_people(app, &filter)).await
}

#[tauri::command]
pub async fn report_sittings(
    app: AppState<'_>,
    filter: ReportFilter,
) -> Result<Vec<reports::Sitting>> {
    blocking(&app, move |app| reports::report_sittings(app, &filter)).await
}

#[tauri::command]
pub async fn report_sites(
    app: AppState<'_>,
    filter: ReportFilter,
    tz_offset_min: i32,
) -> Result<reports::Sites> {
    blocking(&app, move |app| {
        reports::report_sites(app, &filter, tz_offset_min)
    })
    .await
}

#[tauri::command]
pub async fn report_apps(
    app: AppState<'_>,
    filter: ReportFilter,
    tz_offset_min: i32,
) -> Result<Vec<reports::Top>> {
    blocking(&app, move |app| {
        reports::report_apps(app, &filter, tz_offset_min)
    })
    .await
}

#[tauri::command]
pub async fn report_blocked(
    app: AppState<'_>,
    filter: ReportFilter,
    tz_offset_min: i32,
) -> Result<Vec<reports::Top>> {
    blocking(&app, move |app| {
        reports::report_blocked(app, &filter, tz_offset_min)
    })
    .await
}

#[tauri::command]
pub async fn report_lessons(
    app: AppState<'_>,
    filter: ReportFilter,
) -> Result<Vec<reports::LessonRow>> {
    blocking(&app, move |app| reports::report_lessons(app, &filter)).await
}

#[tauri::command]
pub async fn report_export(
    app: AppState<'_>,
    filter: ReportFilter,
    tz_offset_min: i32,
    path: PathBuf,
) -> Result<()> {
    blocking(&app, move |app| {
        reports::export(app, &filter, tz_offset_min, &path)
    })
    .await
}

// ---- updates of the student programs ----

#[tauri::command]
pub async fn update_load_package(app: AppState<'_>, path: PathBuf) -> Result<()> {
    blocking(&app, move |app| update::load(app, &path)).await
}

#[tauri::command(async)]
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

#[tauri::command(async)]
pub fn update_auto_set(app: AppState, on: bool) -> Result<()> {
    update::set_auto(&app, on)
}

#[tauri::command(async)]
pub fn update_stop(app: AppState) -> Result<()> {
    update::stop(&app)
}

#[tauri::command(async)]
pub fn update_go_on(app: AppState) -> Result<()> {
    update::go_on(&app)
}

// ---- programs of the student computers ----

#[tauri::command(async)]
pub fn soft_state(app: AppState) -> Result<soft::SoftState> {
    soft::state(&app)
}

#[tauri::command]
pub async fn soft_programs(app: AppState<'_>, refresh: bool) -> Result<soft::Programs> {
    soft::programs(&app, refresh).await
}

/// The version of winget; `None`: there is none here, and only own files can be installed.
#[tauri::command]
pub async fn soft_winget(app: AppState<'_>) -> Result<Option<String>> {
    let version = blocking(&app, |_| Ok(winget::version())).await?;
    if version.is_some() {
        // The first search does not wait for the list of the programs then.
        static RENEWED: std::sync::Once = std::sync::Once::new();
        RENEWED.call_once(|| drop(tokio::task::spawn_blocking(winget::update_source)));
    }
    Ok(version)
}

#[tauri::command]
pub async fn soft_search(app: AppState<'_>, query: String) -> Result<Vec<winget::Found>> {
    blocking(&app, move |app| winget::search(app, &query)).await
}

/// Returns after the download, which takes minutes; `soft_state` shows it meanwhile.
#[tauri::command]
pub async fn soft_fetch(app: AppState<'_>, winget_id: String, name: String) -> Result<()> {
    blocking(&app, move |app| soft::fetch(app, &winget_id, &name)).await
}

#[tauri::command(async)]
pub fn soft_link(
    app: AppState,
    name: String,
    publisher: String,
    winget_id: Option<String>,
) -> Result<()> {
    soft::link(&app, &name, &publisher, winget_id.as_deref())
}

#[tauri::command(async)]
pub fn soft_check_latest(app: AppState) -> Result<()> {
    soft::check_latest(&app)
}

#[tauri::command]
pub async fn soft_add_file(app: AppState<'_>, path: PathBuf) -> Result<soft::Item> {
    blocking(&app, move |app| {
        soft::add_file(app, &path, soft::About::default())
    })
    .await
}

#[tauri::command(async)]
pub fn soft_set_item(
    app: AppState,
    item_id: Uuid,
    name: String,
    version: String,
    args: String,
) -> Result<()> {
    soft::set_item(&app, item_id, &name, &version, &args)
}

/// Returns at once; `soft_state` shows the progress.
#[tauri::command(async)]
pub fn soft_run(app: AppState, wanted: soft::Wanted, targets: Vec<Pk>) -> Result<()> {
    soft::run(&app, &wanted, &targets)
}

#[tauri::command]
pub async fn soft_cancel(app: AppState<'_>, order_id: Uuid, agent_pk: Option<Pk>) -> Result<()> {
    soft::cancel(&app, order_id, agent_pk.as_ref()).await
}

#[tauri::command(async)]
pub fn soft_forget(app: AppState, item_id: Uuid) -> Result<()> {
    soft::forget(&app, item_id)
}

/// Computers where a student asks to install a program; also while the section is closed.
#[tauri::command(async)]
pub fn installs_count(app: AppState) -> Result<usize> {
    installs::count(&app)
}

#[tauri::command]
pub async fn installs_list(app: AppState<'_>) -> Result<Vec<installs::InstallAsk>> {
    installs::list(&app).await
}

#[tauri::command]
pub async fn installs_answer(
    app: AppState<'_>,
    asked: installs::Asked,
    answer: installs::Answer,
) -> Result<Option<installs::InstallCode>> {
    installs::answer(&app, asked, answer).await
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

// ---- screens ----

/// The page gets the small pictures through this channel.
#[tauri::command]
pub fn thumbs_open(app: AppState, channel: Channel) {
    app.screens.open(channel);
}

#[tauri::command]
pub fn thumbs_visible(app: AppState, agent_pks: Vec<Pk>) {
    app.screens.set_visible(&agent_pks);
    app.engine.changed.send_replace(());
}

/// Not blocking for the main thread: a window cannot be made inside its own events.
#[tauri::command]
pub async fn view_window(
    app: AppState<'_>,
    handle: AppHandle,
    agent_pk: Pk,
    control: bool,
) -> Result<()> {
    view::window(&app, &handle, &agent_pk, control)
}

/// The window shows another computer. `false`: that one has a window already.
#[tauri::command]
pub async fn view_turn(app: AppState<'_>, window: Window, agent_pk: Pk) -> Result<bool> {
    view::turn(&app, &window, &agent_pk)
}

#[tauri::command]
pub async fn view_open(
    app: AppState<'_>,
    agent_pk: Pk,
    channel: Channel,
    ended: Channel<&'static str>,
) -> Result<()> {
    view::open(&app, &agent_pk, channel, ended).await
}

#[tauri::command]
pub fn view_refresh(app: AppState, agent_pk: Pk) {
    app.views.refresh(&agent_pk);
}

/// `ended` gets a message when the control stops by itself.
#[tauri::command]
pub async fn input_start(
    app: AppState<'_>,
    agent_pk: Pk,
    mode: InputMode,
    ended: Channel<()>,
) -> Result<()> {
    let ended = move || {
        // Fails only when the page has gone.
        let _ = ended.send(());
    };
    let open = || app.views.is_open(&agent_pk);
    input::start(&app, &agent_pk, mode, open, ended).await
}

#[tauri::command]
pub fn input_send(app: AppState, agent_pk: Pk, events: Vec<InputEvent>) -> Result<()> {
    app.inputs.send(&agent_pk, events)
}

#[tauri::command]
pub fn input_stop(app: AppState, agent_pk: Pk) {
    app.inputs.stop(&agent_pk);
}

#[tauri::command]
pub async fn demo_start(
    app: AppState<'_>,
    handle: AppHandle,
    targets: Targets,
    mode: DemoMode,
) -> Result<Vec<ActionResult>> {
    // Before the first picture; the end is seen by `events::run`.
    crate::events::hide_from_demo(&handle, true);
    let started = demo::start(&app, &targets, mode).await;
    if started.as_ref().is_err_and(|e| e.code != "demo_active") {
        crate::events::hide_from_demo(&handle, false);
    }
    started
}

#[tauri::command]
pub async fn demo_stop(app: AppState<'_>) -> Result<()> {
    demo::stop(&app).await;
    Ok(())
}

#[tauri::command]
pub fn audio_start(app: AppState, window: Window, targets: Targets) -> Result<()> {
    audio::start(&app, window.label(), &targets)
}

#[tauri::command(async)]
pub fn wallpaper_info(app: AppState) -> Result<wallpaper::WallpaperInfo> {
    wallpaper::info(&app)
}

#[tauri::command(async)]
pub fn wallpaper_picture(app: AppState, sha256: String) -> Result<Response> {
    wallpaper::picture(&app, &sha256).map(Response::new)
}

/// The body is a JPEG; the header `style` tells how it fills the screen.
#[tauri::command(async)]
pub fn wallpaper_set(app: AppState, request: Request) -> Result<()> {
    let bad = || AppError::new("bad_request");
    let style = request.headers().get("style").ok_or_else(bad)?;
    let style = match style.as_bytes() {
        b"fill" => WallpaperStyle::Fill,
        b"fit" => WallpaperStyle::Fit,
        _ => return Err(bad()),
    };
    match request.body() {
        InvokeBody::Raw(bytes) => wallpaper::set(&app, bytes, style),
        InvokeBody::Json(_) => Err(bad()),
    }
}

#[tauri::command(async)]
pub fn wallpaper_restyle(app: AppState, style: WallpaperStyle) -> Result<()> {
    wallpaper::restyle(&app, style)
}

#[tauri::command(async)]
pub fn wallpaper_previous(app: AppState) -> Result<()> {
    wallpaper::previous(&app)
}

#[tauri::command(async)]
pub fn wallpaper_remove(app: AppState) -> Result<()> {
    wallpaper::remove(&app)
}

/// The body is one Opus packet.
#[tauri::command]
pub fn audio_packet(app: AppState, window: Window, request: Request) -> Result<()> {
    match request.body() {
        InvokeBody::Raw(bytes) => audio::packet(&app, window.label(), bytes),
        InvokeBody::Json(_) => Err(AppError::internal("raw bytes expected")),
    }
}

#[tauri::command]
pub fn audio_stop(app: AppState) {
    audio::stop(&app);
}

#[cfg(test)]
mod tests {
    /// A new command needs its permission, or the page only gets an error.
    #[test]
    fn every_command_belongs_to_a_window() {
        let main = include_str!("../capabilities/default.json");
        let view = include_str!("../capabilities/view.json");
        let commands = include_str!("main.rs").lines();
        let commands = commands.filter_map(|l| l.trim().strip_prefix("commands::"));
        let mut count = 0;
        for name in commands.filter_map(|l| l.strip_suffix(',')) {
            let permission = format!("\"allow-{}\"", name.replace('_', "-"));
            let known = main.contains(&permission) || view.contains(&permission);
            assert!(known, "{name}");
            count += 1;
        }
        assert!(count > 100);
        assert!(!view.contains("admin") && !view.contains("permit"));
    }
}
