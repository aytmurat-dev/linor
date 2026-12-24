//! The commands. Every step prints one line unless `--quiet` is given.

use crate::check::{edition_ok, feature_enabled, is_newer, windows_ok};
use crate::fail::{
    text, Fail, OrFail, Result, BAD_WINDOWS, FOREIGN_DIR, FROZEN, NEED_ADMIN, OTHER,
};
use crate::room::{self, RoomFile};
use crate::{pair, payload, Cmd, InstallArgs};
use linor_core::consts::{
    AGENT_EXE, BIN_DIR, CURRENT_FILE, DATA_PARENT_DIR, DIAG_FILE, FW_BLOCK_DNS, FW_BLOCK_DOT,
    FW_DISCOVERY, FW_LAN, FW_NET, HELPER_EXE, KF_FOCUS, KF_STATIC, LAUNCHER_EXE, LOGS_DIR, NMH_EXE,
    PORT_DISCOVERY, PREVIOUS_FILE, PRODUCT, REG_DATA_DIR, REG_DISABLE_LOCK, REG_INSTALL_DIR,
    REG_KEY, REG_LAN_RANGES, REG_LAUNCHER_VERSION, REG_NATIVE_HOSTS, REG_POLICY_SYSTEM, SETUP_EXE,
    SETUP_LOG_FILE, STATE_DIR, STUDENT_NAME, STUDENT_UI_EXE, TASK_MAINTENANCE, TASK_WATCHDOG,
    UPSTREAM_DNS_FILE,
};
use linor_core::diag::{self, log_files};
use linor_core::logging;
use linor_core::net::valid_cidr;
use linor_core::proto::AgentState;
use linor_core::state::atomic_write;
use linor_win::error::WinError;
use linor_win::fs::{delete_on_reboot, dir_owner_is_admin, is_plain_dir};
use linor_win::netcfg::guard_dns_restore;
use linor_win::paths::{
    create_inner_dir, create_private_dir, data_dir, ensure_dirs_in, install_dir, restrict_dir,
};
use linor_win::proc::{run_hidden, system_exe};
use linor_win::process::{is_elevated, stop_programs_in};
use linor_win::{applocker, browsers, firewall, kf, registry, service, tasks, uwf};
use std::io::Write;
use std::net::{Ipv4Addr, SocketAddr};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

const WINDOWS_KEY: &str = r"SOFTWARE\Microsoft\Windows NT\CurrentVersion";
const ENVIRONMENT_KEY: &str = r"SYSTEM\CurrentControlSet\Control\Session Manager\Environment";
const UNINSTALL_KEY: &str = r"SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\Linor Student";
const FEATURES: [&str; 2] = ["Client-KeyboardFilter", "Client-UnifiedWriteFilter"];
const REBOOT_REQUIRED: i32 = 3010;
const STOP_WAIT: Duration = Duration::from_secs(15);
/// Additional wait for a service that did not stop in time.
const LATE_STOP_WAIT: Duration = Duration::from_secs(45);
const IDENTITY_WAIT: Duration = Duration::from_secs(10);
/// A program file stays locked for a moment after its process ends.
const FILE_WAIT: Duration = Duration::from_secs(10);
const DISM_WAIT: Duration = Duration::from_secs(30 * 60);
const ROOM_EXTENSION: &str = "lnrroom";

pub fn run(cmd: Option<Cmd>) -> Result<()> {
    if !is_elevated().or_fail("token")? {
        return Err(Fail::new(NEED_ADMIN, "setup.need_admin", &[]));
    }
    open_log();
    tracing::info!(version = env!("CARGO_PKG_VERSION"), ?cmd, "setup starts");
    match cmd {
        // Printed without administrator rights.
        Some(Cmd::Help) => Ok(()),
        Some(Cmd::Diag { file }) => diag(file),
        None => install(&InstallArgs {
            room: room_beside_setup(),
            ..InstallArgs::default()
        }),
        Some(Cmd::Install(args)) => install(&args),
        Some(Cmd::Uninstall {
            keep_data,
            from_temp,
        }) => uninstall(keep_data, from_temp),
        Some(Cmd::Status) => status(),
        Some(Cmd::ImportRoom { file }) => import_room(&file),
        Some(Cmd::PrepareImage) => prepare_image(),
        Some(Cmd::Pair) => pair_room(),
        Some(Cmd::SetLanRanges { ranges }) => set_lan_ranges(&ranges),
    }
}

fn say(key: &str, params: &[(&str, &str)]) {
    let line = text(key, params);
    tracing::info!("{line}");
    println!("{line}");
}

/// A step failed, but the work goes on.
fn warn(line: &str) {
    tracing::warn!("{line}");
    eprintln!("{line}");
}

/// `setup.log` lies in a directory that ordinary users cannot change. Without it the work
/// goes on.
fn open_log() {
    let dir = Path::new(DATA_PARENT_DIR);
    let opened = create_private_dir(dir)
        .or_fail(DATA_PARENT_DIR)
        .and_then(|_| check_dir(dir))
        .and_then(|()| logging::append(&dir.join(SETUP_LOG_FILE)).or_fail(SETUP_LOG_FILE));
    if let Err(e) = opened {
        eprintln!("{}", e.text);
    }
}

/// The only room file in the directory of this program.
fn room_beside_setup() -> Option<PathBuf> {
    let own = std::env::current_exe().ok()?;
    let mut rooms = std::fs::read_dir(own.parent()?)
        .ok()?
        .filter_map(|entry| Some(entry.ok()?.path()))
        .filter(|path| {
            path.extension()
                .is_some_and(|e| e.eq_ignore_ascii_case(ROOM_EXTENSION))
        });
    let first = rooms.next()?;
    rooms.next().is_none().then_some(first)
}

fn current_version(data: &Path) -> Option<String> {
    let text = std::fs::read_to_string(data.join(CURRENT_FILE)).ok()?;
    let version = text.trim();
    (!version.is_empty()).then(|| version.to_owned())
}

/// Repeats a file operation while an ending process still holds the file.
fn retry<T>(mut action: impl FnMut() -> std::io::Result<T>) -> std::io::Result<T> {
    let deadline = Instant::now() + FILE_WAIT;
    loop {
        match action() {
            Err(_) if Instant::now() < deadline => {
                std::thread::sleep(Duration::from_millis(200));
            }
            result => return result,
        }
    }
}

// ---- checks (1.7.4) ----

fn check_windows() -> Result<()> {
    let read = |key: &str, name: &str| {
        registry::get_string(key, name)
            .or_fail(name)
            .map(Option::unwrap_or_default)
    };
    let build = read(WINDOWS_KEY, "CurrentBuildNumber")?;
    let architecture = read(ENVIRONMENT_KEY, "PROCESSOR_ARCHITECTURE")?;
    if !windows_ok(build.parse().unwrap_or(0), &architecture) {
        return Err(Fail::new(BAD_WINDOWS, "setup.bad_windows", &[]));
    }
    let edition = read(WINDOWS_KEY, "EditionID")?;
    if !edition_ok(&edition) {
        let params = [("edition", edition.as_str())];
        return Err(Fail::new(BAD_WINDOWS, "setup.bad_edition", &params));
    }
    Ok(())
}

/// A directory prepared by an ordinary user could redirect the files of SYSTEM.
fn check_dir(path: &Path) -> Result<()> {
    let trusted = match is_plain_dir(path) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(e) => return Err(e).or_fail(&path.display().to_string()),
        Ok(plain) => plain && dir_owner_is_admin(path).or_fail("owner")?,
    };
    if trusted {
        return Ok(());
    }
    let shown = path.display().to_string();
    let params = [("path", shown.as_str())];
    Err(Fail::new(FOREIGN_DIR, "setup.dir_foreign", &params))
}

/// The directories whose files setup and the service trust.
fn check_product_dirs(data: &Path) -> Result<()> {
    check_dir(Path::new(DATA_PARENT_DIR))?;
    check_dir(data)?;
    check_dir(&data.join(STATE_DIR))
}

fn check_ranges(ranges: &[String]) -> Result<()> {
    match ranges.iter().find(|r| !valid_cidr(r)) {
        Some(bad) => Err(Fail::new(OTHER, "setup.bad_range", &[("range", bad)])),
        None => Ok(()),
    }
}

// ---- install (1.7.5) ----

fn install(args: &InstallArgs) -> Result<()> {
    let say = |key: &str, params: &[(&str, &str)]| {
        if args.quiet {
            tracing::info!("{}", text(key, params));
        } else {
            say(key, params);
        }
    };
    let data = data_dir();
    check_windows()?;
    check_product_dirs(&data)?;
    let payload = payload::embedded()?;
    if let Some(installed) = current_version(&data) {
        if is_newer(&installed, &payload.version) && !args.force {
            let params = [("version", installed.as_str())];
            return Err(Fail::new(OTHER, "setup.newer_installed", &params));
        }
    }
    check_ranges(&args.lan_ranges)?;
    // The room is checked before anything changes, so a wrong file leaves the old
    // installation running.
    let room = args.room.as_deref().map(room::load).transpose()?;
    if let Some(room) = &room {
        room::check_conflict(&data.join(STATE_DIR), room)?;
    }

    // Takes minutes, so the agent still works meanwhile.
    let reboot = ensure_features(&say);

    say("setup.step_stop", &[]);
    let was_installed = stop_service()?;
    let result = install_steps(args, &payload, room.as_ref(), &say);
    if result.is_err() && was_installed {
        // Best effort: the computer should not stay without its agent.
        let _ = service::start();
    }
    result?;

    let data = data_dir();
    let state_dir = data.join(STATE_DIR);
    let deadline = Instant::now() + IDENTITY_WAIT;
    while room::agent_pk(&state_dir).is_none() {
        if Instant::now() >= deadline {
            return Err(Fail::new(OTHER, "setup.agent_silent", &[]));
        }
        std::thread::sleep(Duration::from_millis(200));
    }
    let paired = if args.pair {
        bind_by_code(&data)
    } else {
        Ok(())
    };
    if paired.is_ok() {
        say("setup.done", &[]);
    }
    // The summary is printed with `--quiet` too: nothing else tells about the restart.
    print_agent(&data);
    if reboot {
        println!("{}", text("setup.reboot_needed", &[]));
        if !args.no_reboot && !args.quiet && paired.is_ok() {
            offer_reboot()?;
        }
    }
    paired
}

/// Creates the data directories without trusting anything that appeared after the first
/// check: an ordinary user may create directories in `C:\ProgramData`.
/// Returns the directory of this version.
fn prepare_dirs(parent: &Path, data: &Path, version: &str) -> Result<PathBuf> {
    for dir in [parent, data] {
        if !create_private_dir(dir).or_fail("data directory")? {
            check_dir(dir)?;
        }
    }
    // From here on nobody else can add anything, so the next checks stay true.
    restrict_dir(data).or_fail("data directory")?;
    let bin = data.join(BIN_DIR);
    let own = bin.join(version);
    for dir in [&data.join(STATE_DIR), &bin, &own] {
        check_dir(dir)?;
    }
    ensure_dirs_in(data).or_fail("data directory")?;
    create_inner_dir(&own).or_fail("bin")?;
    Ok(own)
}

type Say<'a> = dyn Fn(&str, &[(&str, &str)]) + 'a;

fn install_steps(
    args: &InstallArgs,
    payload: &payload::Payload,
    room: Option<&RoomFile>,
    say: &Say,
) -> Result<()> {
    say("setup.step_files", &[]);
    let install = install_dir();
    std::fs::create_dir_all(&install).or_fail("install directory")?;
    let launcher = install.join(LAUNCHER_EXE);
    retry(|| std::fs::write(&launcher, &payload.launcher)).or_fail(LAUNCHER_EXE)?;
    let own = std::env::current_exe().or_fail(SETUP_EXE)?;
    let own_copy = install.join(SETUP_EXE);
    let runs_from_target = matches!(
        (own.canonicalize(), own_copy.canonicalize()),
        (Ok(a), Ok(b)) if a == b
    );
    if !runs_from_target {
        retry(|| std::fs::copy(&own, &own_copy)).or_fail(SETUP_EXE)?;
    }

    let data = data_dir();
    let bin = prepare_dirs(Path::new(DATA_PARENT_DIR), &data, &payload.version)?;
    stop_old_programs(&data);
    for (name, bytes) in &payload.programs {
        retry(|| std::fs::write(bin.join(name), bytes)).or_fail(name)?;
    }
    if let Some(old) = current_version(&data).filter(|old| *old != payload.version) {
        atomic_write(&data.join(PREVIOUS_FILE), old.as_bytes()).or_fail(PREVIOUS_FILE)?;
    }
    atomic_write(&data.join(CURRENT_FILE), payload.version.as_bytes()).or_fail(CURRENT_FILE)?;

    for (name, value) in [
        (REG_INSTALL_DIR, install.display().to_string()),
        (REG_DATA_DIR, data.display().to_string()),
        (REG_LAUNCHER_VERSION, payload.version.clone()),
    ] {
        registry::set_string(REG_KEY, name, &value).or_fail(name)?;
    }
    if !args.lan_ranges.is_empty() {
        write_ranges(&args.lan_ranges)?;
    }
    if let Some(room) = room {
        say("setup.step_room", &[("room", &room.room.room_name)]);
        room::install(&data.join(STATE_DIR), room)?;
    }

    say("setup.step_service", &[]);
    run_hidden(&launcher, &["install-service"], Duration::from_secs(60))
        .and_then(|out| out.check(LAUNCHER_EXE))
        .or_fail("service")?;
    firewall::ensure_lan_rules().or_fail("firewall")?;
    let uninstall = format!("\"{}\" uninstall", own_copy.display());
    for (name, value) in [
        ("DisplayName", STUDENT_NAME),
        ("DisplayVersion", &payload.version),
        ("Publisher", PRODUCT),
        ("UninstallString", &uninstall),
    ] {
        registry::set_string(UNINSTALL_KEY, name, value).or_fail(name)?;
    }
    say("setup.step_start", &[]);
    service::start().or_fail("service")
}

/// Programs that outlived their agent would keep the files locked.
fn stop_old_programs(data: &Path) {
    let names = [AGENT_EXE, HELPER_EXE, STUDENT_UI_EXE, NMH_EXE];
    if let Err(e) = stop_programs_in(&data.join(BIN_DIR), &names) {
        warn(&format!("{e}"));
    }
}

fn dism(args: &[&str]) -> Result<linor_win::proc::CmdOutput> {
    let mut all = vec!["/English", "/online"];
    all.extend_from_slice(args);
    run_hidden(&system_exe("dism.exe"), &all, DISM_WAIT).or_fail("dism.exe")
}

fn feature_state(name: &str) -> Result<bool> {
    let feature = format!("/FeatureName:{name}");
    let out = dism(&["/Get-FeatureInfo", &feature])?
        .check("dism.exe")
        .or_fail(name)?;
    Ok(feature_enabled(&out.stdout))
}

/// Returns true when Windows has to restart.
fn ensure_features(say: &Say) -> bool {
    let mut reboot = false;
    for name in FEATURES {
        // Without them only the keys of the lock and the freezing are missing.
        match ensure_feature(name, say) {
            Ok(needed) => reboot |= needed,
            Err(e) => {
                let params = [("name", name), ("error", e.text.as_str())];
                warn(&text("setup.feature_failed", &params));
            }
        }
    }
    reboot
}

fn ensure_feature(name: &str, say: &Say) -> Result<bool> {
    if feature_state(name)? {
        return Ok(false);
    }
    say("setup.step_feature", &[("name", name)]);
    let feature = format!("/FeatureName:{name}");
    // `/All`: the parent feature is off on a usual Windows.
    let out = dism(&["/Enable-Feature", &feature, "/All", "/NoRestart"])?;
    if out.code == REBOOT_REQUIRED {
        return Ok(true);
    }
    out.check("dism.exe").or_fail(name)?;
    Ok(false)
}

fn offer_reboot() -> Result<()> {
    print!("{}", text("setup.reboot_ask", &[]));
    let _ = std::io::stdout().flush();
    let mut answer = String::new();
    std::io::stdin().read_line(&mut answer).or_fail("input")?;
    if answer.trim().to_lowercase().starts_with('h') {
        run_hidden(
            &system_exe("shutdown.exe"),
            &["/r", "/t", "5"],
            Duration::from_secs(30),
        )
        .and_then(|out| out.check("shutdown.exe"))
        .or_fail("shutdown.exe")?;
    }
    Ok(())
}

// ---- other commands ----

fn print_agent(data: &Path) {
    let state_dir = data.join(STATE_DIR);
    let version = current_version(data).unwrap_or_default();
    say("setup.version", &[("version", &version)]);
    let key = match room::agent_state(&state_dir) {
        AgentState::Unpaired => "state.unpaired",
        AgentState::Pending => "state.pending",
        AgentState::Active => "state.active",
    };
    // The English code stays visible for scripts and instructions.
    let code = key.trim_start_matches("state.");
    let state = format!("{code} ({})", text(key, &[]));
    say("setup.agent_state", &[("state", &state)]);
    if let Some(pk) = room::agent_pk(&state_dir) {
        say("setup.pc_code", &[("code", &pk.pc_code())]);
    }
}

fn need_installation(data: &Path) -> Result<()> {
    check_product_dirs(data)?;
    if current_version(data).is_none() {
        return Err(Fail::new(OTHER, "setup.not_installed", &[]));
    }
    Ok(())
}

fn status() -> Result<()> {
    let data = data_dir();
    let state = service::state().or_fail("service")?;
    if state.is_none() {
        need_installation(&data)?;
    }
    print_agent(&data);
    let missing = text("setup.service_missing", &[]);
    say("setup.service", &[("state", state.unwrap_or(&missing))]);
    for name in FEATURES {
        let key = if feature_state(name)? {
            "setup.feature_on"
        } else {
            "setup.feature_off"
        };
        say(
            "setup.feature",
            &[("name", name), ("state", &text(key, &[]))],
        );
    }
    Ok(())
}

/// Works also after a failed installation, so nothing here is required.
fn diag(file: Option<PathBuf>) -> Result<()> {
    let data = data_dir();
    check_product_dirs(&data)?;
    let file = file.unwrap_or_else(|| Path::new(DATA_PARENT_DIR).join(DIAG_FILE));
    let read = |key: &str, name: &str| registry::get_string(key, name).ok().flatten();
    let state_dir = data.join(STATE_DIR);
    let lines = [
        ("setup", Some(env!("CARGO_PKG_VERSION").to_owned())),
        ("installed", current_version(&data)),
        ("launcher", read(REG_KEY, REG_LAUNCHER_VERSION)),
        ("windows", read(WINDOWS_KEY, "EditionID")),
        ("build", read(WINDOWS_KEY, "CurrentBuildNumber")),
        (
            "service",
            service::state().ok().flatten().map(str::to_owned),
        ),
        (
            "agent",
            Some(room::agent_state(&state_dir).as_str().to_owned()),
        ),
        ("code", room::agent_pk(&state_dir).map(|pk| pk.pc_code())),
        ("uwf", uwf::status().ok().map(|s| format!("{s:?}"))),
    ];
    let summary: String = lines
        .iter()
        .map(|(name, value)| format!("{name}: {}\n", value.as_deref().unwrap_or("-")))
        .collect();
    let mut logs = log_files(&data.join(LOGS_DIR));
    logs.push(Path::new(DATA_PARENT_DIR).join(SETUP_LOG_FILE));
    diag::write(&file, &summary, &logs).or_fail("zip")?;
    say("setup.diag_saved", &[("path", &file.display().to_string())]);
    Ok(())
}

/// Stops the service. Returns false when it is not installed.
fn stop_service() -> Result<bool> {
    // Otherwise the task may start the service again in the middle of the work. The agent
    // creates it anew.
    if let Err(e) = tasks::delete(TASK_WATCHDOG) {
        warn(&format!("{TASK_WATCHDOG}: {e}"));
    }
    stop_or_restore(service::stop, service::start).or_fail("service")
}

/// The stop request stays in force after a timeout. The computer must not remain without its
/// agent, so the end is awaited and the service started again before the error is returned.
fn stop_or_restore(
    stop: impl Fn(Duration) -> linor_win::error::Result<bool>,
    start: impl Fn() -> linor_win::error::Result<()>,
) -> linor_win::error::Result<bool> {
    let result = stop(STOP_WAIT);
    if matches!(result, Err(WinError::Timeout(_))) {
        let _ = stop(LATE_STOP_WAIT);
        let _ = start();
    }
    result
}

fn restart_service() -> Result<()> {
    say("setup.step_stop", &[]);
    stop_service()?;
    say("setup.step_start", &[]);
    service::start().or_fail("service")
}

fn import_room(file: &Path) -> Result<()> {
    let data = data_dir();
    need_installation(&data)?;
    let state_dir = data.join(STATE_DIR);
    room::install(&state_dir, &room::load(file)?)?;
    restart_service()?;
    say("setup.done", &[]);
    print_agent(&data);
    Ok(())
}

/// Asks for the code, finds the room and starts the agent with it (8.4.6).
fn bind_by_code(data: &Path) -> Result<()> {
    let state_dir = data.join(STATE_DIR);
    let silent = || Fail::new(OTHER, "setup.agent_silent", &[]);
    let agent_pk = room::agent_pk(&state_dir).ok_or_else(silent)?;
    let code = pair::read_code()?;
    say("setup.pair_search", &[]);
    let mut ips = vec![Ipv4Addr::BROADCAST];
    let list = linor_win::net::ipv4_interfaces().or_fail("network")?;
    ips.extend(list.into_iter().map(|i| i.broadcast));
    let targets: Vec<SocketAddr> = ips
        .into_iter()
        .map(|ip| SocketAddr::from((ip, PORT_DISCOVERY)))
        .collect();
    let room = pair::request(&code, &agent_pk, &targets)?;
    room::install(&state_dir, &room)?;
    say("setup.step_room", &[("room", &room.room.room_name)]);
    restart_service()
}

fn pair_room() -> Result<()> {
    let data = data_dir();
    need_installation(&data)?;
    bind_by_code(&data)?;
    say("setup.done", &[]);
    print_agent(&data);
    Ok(())
}

fn write_ranges(ranges: &[String]) -> Result<()> {
    registry::set_multi_string(REG_KEY, REG_LAN_RANGES, ranges).or_fail(REG_LAN_RANGES)
}

/// The agent renews the firewall rules at its start.
fn set_lan_ranges(ranges: &[String]) -> Result<()> {
    need_installation(&data_dir())?;
    check_ranges(ranges)?;
    write_ranges(ranges)?;
    restart_service()?;
    say("setup.done", &[]);
    Ok(())
}

/// On a frozen computer the change would be undone by the next start of Windows.
fn need_thawed() -> Result<()> {
    if uwf::status().is_ok_and(|s| s.current_enabled || s.next_enabled) {
        return Err(Fail::new(FROZEN, "setup.frozen", &[]));
    }
    Ok(())
}

/// Every computer made from the image creates its own key and waits for approval (8.5.4).
fn prepare_image() -> Result<()> {
    let data = data_dir();
    need_installation(&data)?;
    need_thawed()?;
    say("setup.step_stop", &[]);
    stop_service()?;
    stop_old_programs(&data);
    // Without a policy the new agent does not run the DNS proxy.
    guard_dns_restore(&data).or_fail("DNS")?;
    room::forget_identity(&data)?;
    say("setup.image_ready", &[]);
    Ok(())
}

// ---- uninstall (1.7.6) ----

fn uninstall(keep_data: bool, from_temp: bool) -> Result<()> {
    let own = std::env::current_exe().or_fail(SETUP_EXE)?;
    let install = install_dir();
    if !from_temp && inside(&own, &install) {
        return continue_from_temp(&own, keep_data);
    }

    need_thawed()?;

    // Without its programs an installed service would only fail, so nothing else is removed
    // before the service is gone.
    say("setup.step_stop", &[]);
    let removed = stop_service().and_then(|_| service::remove(STOP_WAIT).or_fail("service"));
    if from_temp {
        if let Err(e) = delete_on_reboot(&own) {
            warn(&format!("temporary copy: {e}"));
        }
    }
    removed?;

    // Read before the registry values are deleted.
    let data = data_dir();
    let mut clean = true;
    let mut step = |name: &str, result: linor_win::error::Result<()>| {
        if let Err(e) = result {
            warn(&format!("{name}: {e}"));
            clean = false;
        }
    };
    stop_old_programs(&data);
    let dns = guard_dns_restore(&data);
    let dns_restored = dns.is_ok();
    step("DNS", dns);
    step(TASK_WATCHDOG, tasks::delete(TASK_WATCHDOG));
    step(TASK_MAINTENANCE, tasks::delete(TASK_MAINTENANCE));
    step("browser policy", browsers::set_policy(None).map(|_| ()));
    step("AppLocker", applocker::clear());
    for key in REG_NATIVE_HOSTS {
        step(key, registry::delete_tree(key));
    }
    let mut rules = vec![FW_LAN, FW_DISCOVERY, FW_NET];
    rules.extend(FW_BLOCK_DOT);
    rules.extend(FW_BLOCK_DNS);
    step("firewall", firewall::remove_rules(&rules));
    step(
        REG_DISABLE_LOCK,
        registry::delete_value(REG_POLICY_SYSTEM, REG_DISABLE_LOCK),
    );
    // The feature may be off (no restart yet): then there is nothing to turn off.
    for keys in [KF_STATIC, KF_FOCUS] {
        if let Err(e) = kf::set_many(keys, false) {
            warn(&format!("Keyboard Filter: {e}"));
        }
    }
    step("registry", registry::delete_tree(REG_KEY));
    if !keep_data {
        // The original servers are needed when the removal is repeated.
        if dns_restored {
            step("files", remove_dir(&data));
        }
    } else if dns_restored {
        // A later installation has to save the setting of that time.
        let _ = std::fs::remove_file(data.join(STATE_DIR).join(UPSTREAM_DNS_FILE));
    }
    // The program and its entry in the Windows settings go last: after a failure the removal
    // can be repeated from there.
    if !clean {
        return Err(Fail::new(OTHER, "setup.removed_partly", &[]));
    }
    remove_dir(&install).or_fail("files")?;
    registry::delete_tree(UNINSTALL_KEY).or_fail("registry")?;
    say("setup.removed", &[]);
    Ok(())
}

fn inside(file: &Path, dir: &Path) -> bool {
    match (file.canonicalize(), dir.canonicalize()) {
        (Ok(file), Ok(dir)) => file.starts_with(dir),
        _ => false,
    }
}

/// A running program cannot delete its own file, so a copy does the work.
fn continue_from_temp(own: &Path, keep_data: bool) -> Result<()> {
    let name = format!("linor-uninstall-{}.exe", uuid::Uuid::new_v4().simple());
    let copy = std::env::temp_dir().join(name);
    std::fs::copy(own, &copy).or_fail("temporary copy")?;
    let mut command = Command::new(&copy);
    command.args(["uninstall", "--from-temp"]);
    if keep_data {
        command.arg("--keep-data");
    }
    command
        .current_dir(std::env::temp_dir())
        .spawn()
        .or_fail("temporary copy")?;
    Ok(())
}

/// Deletes a product directory and its parent `Linor` when that became empty.
fn remove_dir(dir: &Path) -> linor_win::error::Result<()> {
    // The path comes from the registry: never delete a drive or a link.
    match is_plain_dir(dir) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(e) => return Err(e.into()),
        Ok(plain) => {
            if !plain || dir.components().count() < 4 {
                let shown = dir.display();
                let reason = format!("{shown} is not a product directory");
                return Err(linor_win::error::WinError::Other(reason));
            }
        }
    }
    retry(|| match std::fs::remove_dir_all(dir) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        result => result,
    })?;
    if let Some(parent) = dir.parent().filter(|p| p.ends_with(PRODUCT)) {
        let _ = std::fs::remove_dir(parent);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    #[test]
    fn a_late_stop_starts_the_service_again() {
        let calls = RefCell::new(Vec::new());
        let start = || {
            calls.borrow_mut().push("start");
            Ok(())
        };
        let late = |wait| {
            calls.borrow_mut().push("stop");
            if wait == STOP_WAIT {
                Err(WinError::Timeout("x".into()))
            } else {
                Ok(true)
            }
        };
        assert!(stop_or_restore(late, start).is_err());
        assert_eq!(calls.take(), ["stop", "stop", "start"]);
        assert!(stop_or_restore(|_| Ok(true), start).unwrap());
        assert!(!stop_or_restore(|_| Ok(false), start).unwrap());
        assert!(calls.take().is_empty());
    }

    #[test]
    fn foreign_directories_stop_the_installation() {
        if !is_elevated().unwrap() {
            eprintln!("skipped: no administrator rights");
            return;
        }
        let root = std::env::temp_dir().join(format!("linor-dirs-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir(&root).unwrap();
        let (parent, data) = (root.join("Linor"), root.join("Linor").join("Student"));
        let bin = prepare_dirs(&parent, &data, "0.1.0").unwrap();
        if !dir_owner_is_admin(&bin).unwrap() {
            std::fs::remove_dir_all(&root).unwrap();
            assert!(system_exe("wineboot.exe").exists(), "wrong owner");
            eprintln!("skipped: Wine does not store owners");
            return;
        }
        // A repeated installation and an update.
        prepare_dirs(&parent, &data, "0.1.0").unwrap();
        prepare_dirs(&parent, &data, "0.2.0").unwrap();

        let target = root.join("target");
        std::fs::create_dir(&target).unwrap();
        for planted in [
            data.join(BIN_DIR).join("0.3.0"),
            data.join(STATE_DIR),
            data.clone(),
        ] {
            let _ = std::fs::remove_dir_all(&planted);
            let args = [
                "/c",
                "mklink",
                "/J",
                &planted.display().to_string(),
                &target.display().to_string(),
            ];
            run_hidden(&system_exe("cmd.exe"), &args, STOP_WAIT)
                .and_then(|out| out.check("mklink"))
                .unwrap();
            let fail = prepare_dirs(&parent, &data, "0.3.0").unwrap_err();
            assert_eq!(fail.code, FOREIGN_DIR, "{}", planted.display());
            std::fs::remove_dir(&planted).unwrap();
        }
        assert_eq!(std::fs::read_dir(&target).unwrap().count(), 0);
        std::fs::remove_dir_all(&root).unwrap();
    }
}
