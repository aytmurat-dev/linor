//! Freezing (3.4–3.8): commands, the count of the starts, the overlay and maintenance.
//! Changes that `ensure_state()` makes on a frozen computer are lost with every restart, so
//! it carries out all of them at every start. Everything in `DATA_DIR` survives.

use crate::app::{lock, App};
use crate::commands::{blocking, data, empty, parse, CmdError, Reply};
use crate::conn::ConnCtx;
use crate::events::Event;
use crate::state::state_file;
use anyhow::{ensure, Context, Result};
use linor_core::consts::{
    BOOTSTAT_FILE, COUNTERS_FILE, COUNTER_MAINT_STARTED, COUNTER_MAINT_STATE,
    COUNTER_OVERLAY_EARLY, COUNTER_THAW_BOOTS, DEFENDER_DIRS, DEFENDER_EVERY_MS, DEFENDER_FIRST_MS,
    DISK_CHECK_MS, DISK_LOW_END_MB, DISK_LOW_MB, FREEZE_REBOOT_S, FREEZE_TICK_MS, FROZEN_KEYS,
    FROZEN_PROFILE_FILE, LINOR_DATA_DIR, MAINT_IDLE, MAINT_LATE_MS, MAINT_REBOOT_S,
    MAINT_REQUEST_FILE, MAINT_SERVICING, OVERLAY_CHECK_MS, OVERLAY_EARLY_MS, OVERLAY_REBOOT_S,
    REG_NO_AUTO_UPDATE, REG_STORE, REG_STORE_DOWNLOAD, REG_WINDOWS_UPDATE, TMP_DIR, UWF_BOOT_FIX,
    UWF_REGISTRY_COMMIT,
};
use linor_core::freeze::{
    count_boot, maintenance_refusal, overlay_fits, overlay_mb, profile_action, Level,
    ProfileAction, UwfCmd, UwfStatus,
};
use linor_core::i18n::t;
use linor_core::policy::base::FreezePolicy;
use linor_core::proto::{
    ErrCode, FreezeGetData, FreezeMode, FreezeSetArgs, FreezeState, FreezeStatus, OverlayEvent,
    OverlayUse, PowerAction, UiMsg,
};
use linor_core::state::{atomic_write, read_json_opt, set_json_field};
use linor_core::updaters::{Change, UpdatePolicy, Updaters};
use serde_json::{json, Value};
use std::io::ErrorKind;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tokio::sync::Notify;
use tokio::time::MissedTickBehavior;

/// Windows may need this long to close the programs.
const RESTART_GRACE: Duration = Duration::from_secs(120);
const PROFILE_RETRY: Duration = Duration::from_secs(30 * 60);
const META_LAST_BOOT: &str = "last_boot";
const MB: u64 = 1 << 20;
const BY_AGENT: &str = "agent";

/// Maintenance session, state now, state after the next start.
type ProfileState = (bool, FreezeState, FreezeState);

#[derive(Default)]
struct Cache {
    /// The last state that was read.
    uwf: Option<UwfStatus>,
    thaw_boots_left: u32,
    disk_free_mb: u64,
    level: Level,
    disk_low: bool,
    /// The start of Windows was counted.
    booted: bool,
    /// State for which the profile was set.
    profile: Option<ProfileState>,
    /// Session of the connected UI, and the one that was told about the freezing.
    ui_session: Option<u32>,
    told: Option<u32>,
    /// The computer restarts for maintenance or is in the middle of it.
    maintenance: bool,
    late_reported: bool,
    /// Windows should have restarted before this moment.
    restart_by: Option<Instant>,
    /// The profile could not be set; tried again after this moment.
    profile_after: Option<(ProfileState, Instant)>,
}

impl Cache {
    fn restart_failed(&self) -> bool {
        self.restart_by.is_some_and(|by| Instant::now() > by)
    }
}

#[derive(Default)]
pub struct Freeze {
    /// One change at a time.
    gate: Arc<tokio::sync::Mutex<()>>,
    cache: Mutex<Cache>,
    /// The state has changed.
    wake: Notify,
}

impl App {
    pub fn freeze_status(&self) -> FreezeStatus {
        let cache = lock(&self.freeze.cache);
        FreezeStatus {
            current: current(&cache),
            next: next(&cache),
            thaw_boots_left: cache.thaw_boots_left,
        }
    }

    /// The Windows feature is on.
    pub fn can_freeze(&self) -> bool {
        let cache = lock(&self.freeze.cache);
        cache.uwf.as_ref().is_some_and(|u| u.feature_enabled)
    }

    /// Lessons wait for the end of the maintenance (3.8.5).
    pub fn in_maintenance(&self) -> bool {
        lock(&self.freeze.cache).maintenance
    }

    pub fn notice(&self, code: &str, params: &[(&str, String)]) {
        let params = params.iter().map(|(k, v)| ((*k).to_owned(), v.clone()));
        self.ui.send(UiMsg::Notice {
            code: code.into(),
            params: params.collect(),
        });
    }

    /// The computer goes off in `seconds`. `folder`: the only place where files survive.
    pub fn leave_notice(&self, code: &str, seconds: u32) {
        let mut params = vec![("seconds", seconds.to_string())];
        if current(&lock(&self.freeze.cache)) == FreezeState::Frozen {
            params.push(("folder", t(self.lang(), "freeze.folder_name", &[])));
        }
        self.notice(code, &params);
    }

    /// The student UI of a session is connected.
    pub fn ui_ready(&self, session_id: u32) {
        self.resend_ui_state();
        self.login_ready();
        self.desktop.ui_ready();
        crate::installs::resend(self);
        lock(&self.freeze.cache).ui_session = Some(session_id);
        self.tell_frozen();
    }

    /// Warnings about the overlay and the disk that still hold.
    pub fn overlay_now(&self) -> Vec<OverlayEvent> {
        let cache = lock(&self.freeze.cache);
        let (used_mb, max_mb) = overlay_use(&cache);
        let low = cache.disk_low.then_some("disk_low");
        let levels = [level_name(cache.level), low].into_iter().flatten();
        let event = |level: &str| OverlayEvent {
            used_mb,
            max_mb,
            level: level.into(),
        };
        levels.map(event).collect()
    }

    /// Tells every user once where files survive (3.5.7).
    fn tell_frozen(&self) {
        let mut cache = lock(&self.freeze.cache);
        if current(&cache) != FreezeState::Frozen || cache.ui_session == cache.told {
            return;
        }
        cache.told = cache.ui_session;
        drop(cache);
        self.notice(
            "frozen_info",
            &[("folder", t(self.lang(), "freeze.folder_name", &[]))],
        );
    }
}

fn current(cache: &Cache) -> FreezeState {
    cache
        .uwf
        .as_ref()
        .map_or_else(Default::default, UwfStatus::current)
}

fn next(cache: &Cache) -> FreezeState {
    cache
        .uwf
        .as_ref()
        .map_or_else(Default::default, UwfStatus::next)
}

/// Use and size of the overlay; zeros while the computer is not frozen.
fn overlay_use(cache: &Cache) -> (u64, u64) {
    let frozen = current(cache) == FreezeState::Frozen;
    let uwf = cache.uwf.as_ref().filter(|_| frozen);
    uwf.map_or((0, 0), |u| (u.used_mb, u.max_mb))
}

fn level_name(level: Level) -> Option<&'static str> {
    match level {
        Level::Normal => None,
        Level::Warning => Some("warning"),
        Level::Critical => Some("critical"),
    }
}

fn counters(app: &App) -> Value {
    let file = state_file(&app.cfg.data_dir, COUNTERS_FILE);
    read_json_opt(&file).ok().flatten().unwrap_or_default()
}

fn set_counter(app: &App, key: &str, value: Value) -> Result<()> {
    let file = state_file(&app.cfg.data_dir, COUNTERS_FILE);
    set_json_field(&file, key, value).with_context(|| key.to_owned())
}

fn set_thaw_boots(app: &App, left: u32) -> Result<()> {
    set_counter(app, COUNTER_THAW_BOOTS, json!(left))
}

fn thaw_boots(app: &App) -> u32 {
    let left = counters(app)[COUNTER_THAW_BOOTS].as_u64().unwrap_or(0);
    u32::try_from(left).unwrap_or(0)
}

fn servicing_expected(app: &App) -> bool {
    counters(app)[COUNTER_MAINT_STATE] == MAINT_SERVICING
}

fn policy(app: &App) -> FreezePolicy {
    let policy = app.guard.policy();
    policy
        .map(|p| p.base.settings.freeze.clone())
        .unwrap_or_default()
}

fn log(app: &App, mode: &str, thaw_boots: u32, by: &str) {
    let detail = json!({"mode": mode, "thaw_boots": thaw_boots, "by": by});
    app.db.log_event("freeze", None, Some(&detail));
}

/// Reads the state from Windows. After an error nothing is known.
fn refresh(app: &App) -> Result<UwfStatus> {
    let read = app.platform.uwf_status();
    {
        let mut cache = lock(&app.freeze.cache);
        cache.uwf = read.as_ref().ok().cloned();
        cache.thaw_boots_left = thaw_boots(app);
    }
    app.changed();
    app.tell_frozen();
    read.context("UWF")
}

fn read_disk(app: &App) -> Result<u64> {
    let free = app.platform.free_space(&app.cfg.data_dir)? / MB;
    lock(&app.freeze.cache).disk_free_mb = free;
    Ok(free)
}

// ---- commands ----

pub async fn get(app: &Arc<App>) -> Reply {
    let _gate = app.freeze.gate.clone().lock_owned().await;
    let here = app.clone();
    let reply = blocking(move || -> Result<FreezeGetData> {
        let uwf = refresh(&here).unwrap_or_else(|e| {
            tracing::error!("{e:#}");
            UwfStatus::off()
        });
        Ok(FreezeGetData {
            current: uwf.current(),
            next: uwf.next(),
            thaw_boots_left: thaw_boots(&here),
            overlay: OverlayUse {
                r#type: uwf.overlay_type,
                max_mb: uwf.max_mb,
                used_mb: uwf.used_mb,
            },
            disk_free_mb: read_disk(&here)?,
        })
    });
    data(&reply.await?)
}

pub async fn set(app: &Arc<App>, ctx: &ConnCtx, args: Value) -> Reply {
    let args: FreezeSetArgs = parse(args)?;
    args.check()
        .map_err(|msg| CmdError::new(ErrCode::BadRequest, msg))?;
    if args.mode == FreezeMode::Frozen && !app.cfg.freeze {
        return Err(CmdError::new(ErrCode::Unsupported, "freezing is off"));
    }
    // The work of the students would be lost: the lesson ends first.
    if args.reboot && app.lesson_state(&mut app.inner()).is_some() {
        return Err(CmdError::new(ErrCode::Busy, "a lesson is active"));
    }
    let _gate = app.freeze.gate.clone().lock_owned().await;
    let (here, by) = (app.clone(), ctx.holder_name.clone());
    let done = blocking(move || -> Result<Result<(), CmdError>> {
        let uwf = refresh(&here)?;
        if !uwf.feature_enabled {
            return Ok(Err(CmdError::new(ErrCode::BadRequest, "UWF is off")));
        }
        let mut size_mb = None;
        if args.mode == FreezeMode::Frozen && !uwf.current_enabled {
            size_mb = overlay_size(&here)?;
            if size_mb.is_none() {
                return Ok(Err(CmdError::new(ErrCode::TooLarge, "disk space")));
            }
        }
        change(&here, &uwf, &args, &by, size_mb).map(Ok)
    });
    done.await??;
    app.freeze.wake.notify_one();
    empty()
}

/// `size_mb`: of the overlay, while it can be changed.
fn change(
    app: &App,
    uwf: &UwfStatus,
    args: &FreezeSetArgs,
    by: &str,
    size_mb: Option<u64>,
) -> Result<()> {
    match args.mode {
        FreezeMode::Frozen => {
            if let Some(size_mb) = size_mb {
                configure(app, uwf, size_mb)?;
            } else if !uwf.volume_next {
                app.platform.uwf(&UwfCmd::ProtectVolume)?;
            }
            app.platform.uwf(&UwfCmd::FilterEnable)?;
            set_thaw_boots(app, 0)?;
            log(app, "frozen", 0, by);
        }
        FreezeMode::Thawed => {
            app.platform.uwf(&UwfCmd::FilterDisable)?;
            set_thaw_boots(app, args.thaw_boots)?;
            log(app, "thawed", args.thaw_boots, by);
        }
    }
    if let Err(e) = refresh(app) {
        tracing::error!("{e:#}");
    }
    if args.reboot {
        app.leave_notice("reboot_soon", FREEZE_REBOOT_S);
        app.platform.power(PowerAction::Restart, FREEZE_REBOOT_S)?;
    }
    Ok(())
}

/// Size of the overlay; `None`: there is no room for it.
fn overlay_size(app: &App) -> Result<Option<u64>> {
    let settings = policy(app);
    let (free_mb, memory_mb) = (read_disk(app)?, app.platform.memory()? / MB);
    let size_mb = overlay_mb(&settings, free_mb, memory_mb);
    let fits = overlay_fits(settings.overlay_type, size_mb, free_mb, memory_mb);
    Ok(fits.then_some(size_mb))
}

/// Prepares the computer (3.5.1). Only while the filter is off; may be repeated.
fn configure(app: &App, uwf: &UwfStatus, size_mb: u64) -> Result<()> {
    if let Err(e) = app.platform.prepare_shared_dir() {
        tracing::error!("{LINOR_DATA_DIR}: {e:#}");
    }
    let settings = policy(app);
    let part = |pct: u8| size_mb * u64::from(pct) / 100;
    let run = |cmd: UwfCmd| {
        let done = app.platform.uwf(&cmd);
        done.with_context(|| format!("{cmd:?}"))
    };
    run(UwfCmd::Overlay {
        kind: settings.overlay_type,
        size_mb,
    })?;
    run(UwfCmd::Thresholds {
        warn_mb: part(settings.warn_pct),
        crit_mb: part(settings.crit_pct),
    })?;
    if !uwf.volume_next {
        run(UwfCmd::ProtectVolume)?;
    }
    let data_dir = app.cfg.data_dir.display().to_string();
    for path in [&data_dir, LINOR_DATA_DIR] {
        run(UwfCmd::FileExclusion(path.to_owned()))?;
    }
    if UWF_BOOT_FIX == "bootstat_exclusion" {
        run(UwfCmd::FileExclusion(BOOTSTAT_FILE.into()))?;
    }
    // Another antivirus may have replaced Defender, so this is not required.
    let dirs = DEFENDER_DIRS.iter();
    let defender = dirs.map(|d| UwfCmd::FileExclusion((*d).to_owned()));
    let keys = FROZEN_KEYS.iter();
    let keys = keys.map(|k| UwfCmd::RegistryExclusion((*k).to_owned()));
    for cmd in defender.chain(keys) {
        if let Err(e) = run(cmd) {
            tracing::warn!("{e:#}");
        }
    }
    let name = t(app.lang(), "freeze.folder_name", &[]);
    app.platform.prepare_freeze(&name)?;
    if let Err(e) = apply_profile(app, false) {
        // `sync_profile` repeats it.
        tracing::error!("profile: {e:#}");
    }
    Ok(())
}

// ---- profile (3.5.6) ----

/// `frozen`: the changes go to the overlay, so the two values are also stored on the disk.
fn apply_profile(app: &App, frozen: bool) -> Result<()> {
    let file = state_file(&app.cfg.data_dir, FROZEN_PROFILE_FILE);
    let now = app.platform.updaters()?;
    let before: Option<Updaters> = read_json_opt(&file)?;
    let record = Updaters::record(before.clone(), &now);
    if before.as_ref() != Some(&record) {
        atomic_write(&file, &serde_json::to_vec(&record)?)?;
    }
    let changes = now.turn_off();
    let (mut steps, mut stored, mut failed) = ([false; 4], Vec::new(), 0);
    for change in &changes {
        let step = match change {
            Change::Policy(UpdatePolicy::Windows, _) => 0,
            Change::Policy(UpdatePolicy::Store, _) => 1,
            Change::Task { .. } => 2,
            Change::Service { .. } => 3,
        };
        if let Err(e) = app.platform.change_updater(change) {
            tracing::error!("{change:?}: {e:#}");
            failed += 1;
            continue;
        }
        steps[step] = true;
        if let (true, true, Change::Policy(policy, _)) = (frozen, UWF_REGISTRY_COMMIT, change) {
            let (key, value) = match policy {
                UpdatePolicy::Windows => (REG_WINDOWS_UPDATE, REG_NO_AUTO_UPDATE),
                UpdatePolicy::Store => (REG_STORE, REG_STORE_DOWNLOAD),
            };
            let done = app.platform.uwf(&UwfCmd::RegistryCommit {
                key: format!(r"HKLM\{key}"),
                value: value.into(),
            });
            if let Err(e) = &done {
                tracing::error!("{value} is not stored: {e:#}");
            }
            stored.push(done.is_ok());
        }
    }
    let changed = steps.contains(&true);
    let committed = !stored.is_empty() && !stored.contains(&false);
    tracing::info!(changed, committed, ?steps, "frozen_profile");
    ensure!(failed == 0, "{failed} changes have failed");
    Ok(())
}

fn change_all(app: &App, changes: &[Change]) -> Result<()> {
    let mut failed = 0;
    for change in changes {
        if let Err(e) = app.platform.change_updater(change) {
            tracing::error!("{change:?}: {e:#}");
            failed += 1;
        }
    }
    ensure!(failed == 0, "{failed} changes have failed");
    Ok(())
}

fn revert_profile(app: &App) -> Result<()> {
    let file = state_file(&app.cfg.data_dir, FROZEN_PROFILE_FILE);
    let Some(before) = read_json_opt::<Updaters>(&file)? else {
        return Ok(());
    };
    change_all(app, &app.platform.updaters()?.restore(&before))?;
    std::fs::remove_file(&file)?;
    tracing::info!("frozen_profile is reverted");
    Ok(())
}

/// Sets the profile that fits the state, once for every state.
fn sync_profile(app: &App) -> Result<()> {
    let state = {
        let mut cache = lock(&app.freeze.cache);
        let Some(uwf) = &cache.uwf else { return Ok(()) };
        let state = (uwf.servicing, uwf.current(), uwf.next());
        let waits = |(failed, at)| failed == state && Instant::now() < at;
        if cache.profile == Some(state) || cache.profile_after.is_some_and(waits) {
            return Ok(());
        }
        // Every attempt starts PowerShell, so a failed one is not repeated at once.
        cache.profile_after = Some((state, Instant::now() + PROFILE_RETRY));
        state
    };
    match profile_action(state.0, state.1, state.2) {
        ProfileAction::AllowUpdates => {
            change_all(app, &app.platform.updaters()?.allow_windows())?;
        }
        ProfileAction::Apply => apply_profile(app, state.1 == FreezeState::Frozen)?,
        ProfileAction::Revert => revert_profile(app)?,
        ProfileAction::Nothing => {}
    }
    let mut cache = lock(&app.freeze.cache);
    cache.profile = Some(state);
    cache.profile_after = None;
    Ok(())
}

/// The updates of this session are turned off.
fn profile_is_on(app: &App) -> bool {
    use FreezeState::Frozen;
    let cache = lock(&app.freeze.cache);
    let profile = cache.profile;
    profile.is_some_and(|(servicing, now, next)| !servicing && (now == Frozen || next == Frozen))
}

// ---- start of Windows (3.5.5, 3.8.6) ----

fn boot(app: &App) -> Result<()> {
    let uwf = refresh(app)?;
    lock(&app.freeze.cache).maintenance = uwf.servicing;
    let id = app.platform.boot_id()?;
    if app.db.meta_get(META_LAST_BOOT)?.as_deref() != Some(&id) {
        count(app, &uwf)?;
        finish_maintenance(app, &uwf)?;
        app.db.meta_set(META_LAST_BOOT, &id)?;
    }
    lock(&app.freeze.cache).booted = true;
    Ok(())
}

fn count(app: &App, uwf: &UwfStatus) -> Result<()> {
    let left = thaw_boots(app);
    if uwf.servicing || uwf.current() != FreezeState::Thawed || left == 0 {
        return Ok(());
    }
    let (left, freeze) = count_boot(left);
    if freeze {
        // Before the counter: after an error the next attempt has to find the old number.
        app.platform.uwf(&UwfCmd::FilterEnable)?;
        log(app, "frozen", 0, BY_AGENT);
    }
    set_thaw_boots(app, left)?;
    refresh(app).map(|_| ())
}

fn finish_maintenance(app: &App, uwf: &UwfStatus) -> Result<()> {
    if uwf.servicing || uwf.current() != FreezeState::Frozen || !servicing_expected(app) {
        return Ok(());
    }
    set_counter(app, COUNTER_MAINT_STATE, json!(MAINT_IDLE))?;
    log(app, "maintenance_done", 0, BY_AGENT);
    Ok(())
}

// ---- overlay and disk (3.6) ----

fn check_overlay(app: &App) -> Result<()> {
    if lock(&app.freeze.cache).uwf.as_ref().map(UwfStatus::current) != Some(FreezeState::Frozen) {
        return Ok(());
    }
    let uwf = refresh(app)?;
    if uwf.max_mb == 0 {
        return Ok(());
    }
    let policy = policy(app);
    let (old, new) = {
        let mut cache = lock(&app.freeze.cache);
        if cache.level == Level::Critical && cache.restart_failed() {
            tracing::error!("the computer has not restarted");
            cache.level = Level::Warning;
        }
        let old = cache.level;
        let pct = uwf.used_mb * 100 / uwf.max_mb;
        cache.level = old.next(pct, policy.warn_pct, policy.crit_pct);
        (old, cache.level)
    };
    let early = app.platform.uptime_ms() < OVERLAY_EARLY_MS;
    let early_starts = counters(app)[COUNTER_OVERLAY_EARLY].as_u64().unwrap_or(0);
    if !early && early_starts > 0 && new < Level::Critical {
        set_counter(app, COUNTER_OVERLAY_EARLY, json!(0))?;
    }
    let (true, Some(level)) = (new > old, level_name(new)) else {
        return Ok(());
    };
    overlay_event(app, level, uwf.used_mb, uwf.max_mb);
    if new == Level::Warning {
        app.notice("overlay_warning", &[]);
        return Ok(());
    }
    if early {
        // A computer that restarts for ever cannot be reached: rather not frozen (V02C-09).
        let again = early_starts > 0;
        if again {
            tracing::error!("the overlay is full after every start: the computer is thawed");
            app.platform.uwf(&UwfCmd::FilterDisable)?;
            set_thaw_boots(app, 0)?;
            log(app, "thawed", 0, BY_AGENT);
        }
        set_counter(app, COUNTER_OVERLAY_EARLY, json!(u8::from(!again)))?;
    }
    let seconds = OVERLAY_REBOOT_S.to_string();
    app.notice("overlay_critical", &[("seconds", seconds)]);
    restart(app, OVERLAY_REBOOT_S)
}

/// Restarts Windows after a warning. `restart_failed` tells later that it did not happen.
fn restart(app: &App, delay_s: u32) -> Result<()> {
    let by = Duration::from_secs(delay_s.into()) + RESTART_GRACE;
    lock(&app.freeze.cache).restart_by = Some(Instant::now() + by);
    app.platform.power(PowerAction::Restart, delay_s)
}

fn overlay_event(app: &App, level: &str, used_mb: u64, max_mb: u64) {
    let detail = json!({"level": level, "used_mb": used_mb});
    app.db.log_event("overlay", None, Some(&detail));
    app.send_event(Event::Overlay(OverlayEvent {
        used_mb,
        max_mb,
        level: level.into(),
    }));
}

fn check_disk(app: &App) -> Result<()> {
    let free = read_disk(app)?;
    let (used_mb, max_mb) = {
        let mut cache = lock(&app.freeze.cache);
        if free > DISK_LOW_END_MB {
            cache.disk_low = false;
        }
        if free >= DISK_LOW_MB || cache.disk_low {
            return Ok(());
        }
        cache.disk_low = true;
        overlay_use(&cache)
    };
    overlay_event(app, "disk_low", used_mb, max_mb);
    app.notice("disk_low", &[]);
    Ok(())
}

// ---- maintenance (3.8) ----

/// Windows installs its updates in this session: no helper and no UI are started.
pub async fn is_servicing_session(app: &Arc<App>) -> bool {
    let here = app.clone();
    let read = move || servicing_expected(&here) && refresh(&here).is_ok_and(|uwf| uwf.servicing);
    let servicing = tokio::task::spawn_blocking(read).await.unwrap_or(false);
    if servicing {
        tracing::info!("maintenance session");
        lock(&app.freeze.cache).maintenance = true;
    }
    servicing
}

const MAINT_REQUEST_AGE: Duration = Duration::from_secs(3600);

fn check_maintenance(app: &App) -> Result<()> {
    if app.soft.is_busy() {
        // The request stays for the next pass.
        return Ok(());
    }
    let request = app.cfg.data_dir.join(TMP_DIR).join(MAINT_REQUEST_FILE);
    let written = std::fs::metadata(&request).and_then(|m| m.modified());
    match std::fs::remove_file(&request) {
        Ok(()) => {}
        Err(e) if e.kind() == ErrorKind::NotFound => return late_maintenance(app),
        Err(e) => return Err(e.into()),
    }
    // Left while the agent did not work: the night of the maintenance is over.
    if written.is_ok_and(|at| at.elapsed().is_ok_and(|age| age > MAINT_REQUEST_AGE)) {
        tracing::warn!("no maintenance: the request is old");
        return Ok(());
    }
    let uwf = refresh(app)?;
    {
        // Under the lock of the lessons, so none begins after the check.
        let mut inner = app.inner();
        let lesson = app.current_lesson(&mut inner).is_some();
        let running = servicing_expected(app);
        if let Some(reason) = maintenance_refusal(uwf.current(), lesson, running) {
            tracing::warn!("no maintenance: {reason}");
            return Ok(());
        }
        lock(&app.freeze.cache).maintenance = true;
    }
    let started = begin_maintenance(app);
    if started.is_err() {
        lock(&app.freeze.cache).maintenance = false;
        set_counter(app, COUNTER_MAINT_STATE, json!(MAINT_IDLE))?;
    }
    started
}

fn begin_maintenance(app: &App) -> Result<()> {
    set_counter(app, COUNTER_MAINT_STARTED, json!(app.clock.now_ms()))?;
    set_counter(app, COUNTER_MAINT_STATE, json!(MAINT_SERVICING))?;
    app.platform.uwf(&UwfCmd::ServicingEnable)?;
    let seconds = MAINT_REBOOT_S.to_string();
    app.notice("maintenance_soon", &[("seconds", seconds)]);
    restart(app, MAINT_REBOOT_S)
}

fn late_maintenance(app: &App) -> Result<()> {
    {
        let mut cache = lock(&app.freeze.cache);
        let servicing = cache.uwf.as_ref().is_some_and(|uwf| uwf.servicing);
        if cache.maintenance && !servicing && cache.restart_failed() {
            // Lessons must not wait for a restart that does not come. The next start of Windows
            // still installs the updates.
            tracing::error!("no maintenance: the computer has not restarted");
            cache.maintenance = false;
        }
    }
    if lock(&app.freeze.cache).late_reported || !servicing_expected(app) {
        return Ok(());
    }
    let started = counters(app)[COUNTER_MAINT_STARTED].as_i64().unwrap_or(0);
    if app.clock.now_ms() - started > MAINT_LATE_MS {
        tracing::error!("the maintenance has not ended after six hours");
        lock(&app.freeze.cache).late_reported = true;
    }
    Ok(())
}

// ---- background ----

/// A task of the loop that is due after some time.
struct Every {
    last: Option<Instant>,
    period: Duration,
}

impl Every {
    fn new(ms: u64) -> Self {
        Self {
            last: None,
            period: Duration::from_millis(ms),
        }
    }

    fn due(&mut self) -> bool {
        let due = self.last.is_none_or(|last| last.elapsed() >= self.period);
        if due {
            self.last = Some(Instant::now());
        }
        due
    }
}

/// One pass of the loop. A failed step is repeated by a later pass.
fn step(app: &App, overlay: bool, disk: bool) {
    let report = |name: &str, result: Result<()>| {
        if let Err(e) = result {
            tracing::error!("freeze, {name}: {e:#}");
        }
    };
    if !lock(&app.freeze.cache).booted {
        report("start", boot(app));
    }
    // The profile must not change before the start is counted.
    if lock(&app.freeze.cache).booted {
        report("profile", sync_profile(app));
        report("maintenance", check_maintenance(app));
        if overlay {
            report("overlay", check_overlay(app));
        }
    }
    if disk {
        report("disk", check_disk(app));
    }
}

pub async fn freeze_loop(app: Arc<App>) {
    let mut every = tokio::time::interval(Duration::from_millis(FREEZE_TICK_MS));
    every.set_missed_tick_behavior(MissedTickBehavior::Delay);
    let mut overlay = Every::new(OVERLAY_CHECK_MS);
    let mut disk = Every::new(DISK_CHECK_MS);
    let mut defender = Every::new(DEFENDER_EVERY_MS);
    loop {
        tokio::select! {
            _ = every.tick() => {}
            () = app.freeze.wake.notified() => {}
        }
        let (check_overlay, check_disk) = (overlay.due(), disk.due());
        let gate = app.freeze.gate.clone().lock_owned().await;
        let here = app.clone();
        let done = tokio::task::spawn_blocking(move || {
            let _gate = gate;
            step(&here, check_overlay, check_disk);
        });
        if let Err(e) = done.await {
            tracing::error!("freeze: {e}");
        }
        let old_enough = app.platform.uptime_ms() >= DEFENDER_FIRST_MS;
        if old_enough && profile_is_on(&app) && defender.due() {
            // Takes minutes, so nothing waits for it.
            let platform = app.platform.clone();
            tokio::task::spawn_blocking(move || match platform.update_defender() {
                Ok(()) => tracing::info!("Defender definitions are updated"),
                Err(e) => tracing::warn!("Defender definitions: {e:#}"),
            });
        }
    }
}
