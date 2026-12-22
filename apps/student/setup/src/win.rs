//! The commands. Every step prints one line unless `--quiet` is given.

use crate::check::{edition_ok, feature_enabled, is_newer, windows_ok};
use crate::fail::{text, Fail, OrFail, Result, BAD_WINDOWS, FOREIGN_DIR, NEED_ADMIN, OTHER};
use crate::room::{self, RoomFile};
use crate::{payload, Cmd, InstallArgs};
use linor_core::consts::{
    AGENT_EXE, BIN_DIR, CURRENT_FILE, DATA_PARENT_DIR, FW_BLOCK_DNS, FW_BLOCK_DOT, FW_DISCOVERY,
    FW_LAN, FW_NET, HELPER_EXE, KF_FOCUS, KF_STATIC, LAUNCHER_EXE, NMH_EXE, PREVIOUS_FILE, PRODUCT,
    REG_DATA_DIR, REG_DISABLE_LOCK, REG_INSTALL_DIR, REG_KEY, REG_LAN_RANGES, REG_LAUNCHER_VERSION,
    REG_POLICY_SYSTEM, SETUP_EXE, STATE_DIR, STUDENT_NAME, STUDENT_UI_EXE,
};
use linor_core::net::valid_cidr;
use linor_core::proto::AgentState;
use linor_core::state::atomic_write;
use linor_win::fs::{delete_on_reboot, dir_owner_is_admin, is_plain_dir};
use linor_win::paths::{data_dir, ensure_data_dirs, install_dir, set_admin_owner};
use linor_win::proc::{run_hidden, system_exe};
use linor_win::process::{is_elevated, stop_programs_in};
use linor_win::{firewall, kf, registry, service};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

const WINDOWS_KEY: &str = r"SOFTWARE\Microsoft\Windows NT\CurrentVersion";
const ENVIRONMENT_KEY: &str = r"SYSTEM\CurrentControlSet\Control\Session Manager\Environment";
const UNINSTALL_KEY: &str = r"SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\Linor Student";
const FEATURES: [&str; 2] = ["Client-KeyboardFilter", "Client-UnifiedWriteFilter"];
const REBOOT_REQUIRED: i32 = 3010;
const STOP_WAIT: Duration = Duration::from_secs(15);
const IDENTITY_WAIT: Duration = Duration::from_secs(10);
/// A program file stays locked for a moment after its process ends.
const FILE_WAIT: Duration = Duration::from_secs(10);
const DISM_WAIT: Duration = Duration::from_secs(30 * 60);
const ROOM_EXTENSION: &str = "lnrroom";

pub fn run(cmd: Option<Cmd>) -> Result<()> {
    if !is_elevated().or_fail("token")? {
        return Err(Fail::new(NEED_ADMIN, "setup.need_admin", &[]));
    }
    match cmd {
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
        Some(Cmd::SetLanRanges { ranges }) => set_lan_ranges(&ranges),
    }
}

fn say(key: &str, params: &[(&str, &str)]) {
    println!("{}", text(key, params));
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

fn check_ranges(ranges: &[String]) -> Result<()> {
    match ranges.iter().find(|r| !valid_cidr(r)) {
        Some(bad) => Err(Fail::new(OTHER, "setup.bad_range", &[("range", bad)])),
        None => Ok(()),
    }
}

// ---- install (1.7.5) ----

fn install(args: &InstallArgs) -> Result<()> {
    let say = |key: &str, params: &[(&str, &str)]| {
        if !args.quiet {
            say(key, params);
        }
    };
    let data = data_dir();
    check_windows()?;
    check_dir(Path::new(DATA_PARENT_DIR))?;
    check_dir(&data)?;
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

    say("setup.step_stop", &[]);
    let was_installed = service::stop(STOP_WAIT).or_fail("service")?;
    let result = install_steps(args, &payload, room.as_ref(), &say);
    if result.is_err() && was_installed {
        // Best effort: the computer should not stay without its agent.
        let _ = service::start();
    }
    let reboot = result?;

    let data = data_dir();
    let state_dir = data.join(STATE_DIR);
    let deadline = Instant::now() + IDENTITY_WAIT;
    while room::agent_pk(&state_dir).is_none() {
        if Instant::now() >= deadline {
            return Err(Fail::new(OTHER, "setup.agent_silent", &[]));
        }
        std::thread::sleep(Duration::from_millis(200));
    }
    say("setup.done", &[]);
    if args.quiet {
        return Ok(());
    }
    print_agent(&data);
    if reboot {
        say("setup.reboot_needed", &[]);
        if !args.no_reboot {
            offer_reboot()?;
        }
    }
    Ok(())
}

type Say<'a> = dyn Fn(&str, &[(&str, &str)]) + 'a;

/// Returns true when Windows has to restart.
fn install_steps(
    args: &InstallArgs,
    payload: &payload::Payload,
    room: Option<&RoomFile>,
    say: &Say,
) -> Result<bool> {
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

    let data = ensure_data_dirs().or_fail("data directory")?;
    // A later run of this installer accepts only directories owned by administrators.
    for dir in [Path::new(DATA_PARENT_DIR), &data] {
        if dir.exists() {
            set_admin_owner(dir).or_fail("owner")?;
        }
    }
    stop_old_programs(&data);
    let bin = data.join(BIN_DIR).join(&payload.version);
    std::fs::create_dir_all(&bin).or_fail("bin")?;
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

    let mut reboot = false;
    for feature in FEATURES {
        if !feature_state(feature)? {
            say("setup.step_feature", &[("name", feature)]);
            reboot |= enable_feature(feature)?;
        }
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
    service::start().or_fail("service")?;
    Ok(reboot)
}

/// Programs that outlived their agent would keep the files locked.
fn stop_old_programs(data: &Path) {
    let names = [AGENT_EXE, HELPER_EXE, STUDENT_UI_EXE, NMH_EXE];
    if let Err(e) = stop_programs_in(&data.join(BIN_DIR), &names) {
        eprintln!("{e}");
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

fn enable_feature(name: &str) -> Result<bool> {
    let feature = format!("/FeatureName:{name}");
    let out = dism(&["/Enable-Feature", &feature, "/NoRestart"])?;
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

fn restart_service() -> Result<()> {
    say("setup.step_stop", &[]);
    service::stop(STOP_WAIT).or_fail("service")?;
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

// ---- uninstall (1.7.6) ----

fn uninstall(keep_data: bool, from_temp: bool) -> Result<()> {
    let own = std::env::current_exe().or_fail(SETUP_EXE)?;
    let install = install_dir();
    if !from_temp && inside(&own, &install) {
        return continue_from_temp(&own, keep_data);
    }

    // Read before the registry values are deleted.
    let data = data_dir();
    let mut clean = true;
    let mut step = |name: &str, result: linor_win::error::Result<()>| {
        if let Err(e) = result {
            eprintln!("{name}: {e}");
            clean = false;
        }
    };
    say("setup.step_stop", &[]);
    step("service", service::remove(STOP_WAIT));
    stop_old_programs(&data);
    let rules = [FW_LAN, FW_DISCOVERY, FW_NET, FW_BLOCK_DOT, FW_BLOCK_DNS];
    step("firewall", firewall::remove_rules(&rules));
    step(
        REG_DISABLE_LOCK,
        registry::delete_value(REG_POLICY_SYSTEM, REG_DISABLE_LOCK),
    );
    // The feature may be off (no restart yet): then there is nothing to turn off.
    for keys in [KF_STATIC, KF_FOCUS] {
        if let Err(e) = kf::set_many(keys, false) {
            eprintln!("Keyboard Filter: {e}");
        }
    }
    step("registry", registry::delete_tree(UNINSTALL_KEY));
    step("registry", registry::delete_tree(REG_KEY));
    step("files", remove_dir(&install));
    if !keep_data {
        step("files", remove_dir(&data));
    }
    if from_temp {
        step("temporary copy", delete_on_reboot(&own));
    }
    if !clean {
        return Err(Fail::new(OTHER, "setup.removed_partly", &[]));
    }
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
