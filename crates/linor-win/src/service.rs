//! Windows service entry point and management.

use crate::error::{Result, WinError};
use crate::proc::{run_hidden, system_exe};
use linor_core::consts::{SERVICE_DISPLAY_NAME, SERVICE_NAME};
use std::ffi::OsString;
use std::path::Path;
use std::sync::mpsc::{self, Receiver};
use std::sync::OnceLock;
use std::time::{Duration, Instant};
use windows_service::service::{
    ServiceAccess, ServiceControl, ServiceControlAccept, ServiceErrorControl, ServiceExitCode,
    ServiceInfo, ServiceStartType, ServiceState, ServiceStatus, ServiceType,
};
use windows_service::service_control_handler::{self, ServiceControlHandlerResult};
use windows_service::service_manager::{ServiceManager, ServiceManagerAccess};
use windows_service::{define_windows_service, service_dispatcher};

const ERROR_SERVICE_ALREADY_RUNNING: i32 = 1056;
const ERROR_SERVICE_DOES_NOT_EXIST: i32 = 1060;
/// Time promised to the service manager for stopping: 10 s for the agent and a reserve.
const STOP_HINT: Duration = Duration::from_secs(15);

/// Returns false when it failed: the service manager then starts the service again.
type Body = fn(&Receiver<()>) -> bool;
static BODY: OnceLock<Body> = OnceLock::new();

define_windows_service!(ffi_service_main, service_main);

fn service_main(_args: Vec<OsString>) {
    if let Err(e) = service_main_inner() {
        tracing::error!("service: {e}");
    }
}

/// Exit code of a failed service.
const EXIT_FAILED: u32 = 1;

fn status(state: ServiceState) -> ServiceStatus {
    ServiceStatus {
        service_type: ServiceType::OWN_PROCESS,
        current_state: state,
        controls_accepted: if state == ServiceState::Running {
            ServiceControlAccept::STOP | ServiceControlAccept::SHUTDOWN
        } else {
            ServiceControlAccept::empty()
        },
        exit_code: ServiceExitCode::Win32(0),
        checkpoint: u32::from(state == ServiceState::StopPending),
        wait_hint: if state == ServiceState::StopPending {
            STOP_HINT
        } else {
            Duration::ZERO
        },
        process_id: None,
    }
}

fn service_main_inner() -> Result<()> {
    let (tx, rx) = mpsc::channel();
    let handler = move |control| match control {
        ServiceControl::Stop | ServiceControl::Shutdown => {
            let _ = tx.send(());
            ServiceControlHandlerResult::NoError
        }
        ServiceControl::Interrogate => ServiceControlHandlerResult::NoError,
        _ => ServiceControlHandlerResult::NotImplemented,
    };
    let handle = service_control_handler::register(SERVICE_NAME, handler).map_err(svc)?;
    handle
        .set_service_status(status(ServiceState::Running))
        .map_err(svc)?;

    // The body sees the stop request only after the state is already "stop pending".
    let (body_tx, body_rx) = mpsc::channel();
    let forward = std::thread::spawn(move || {
        if rx.recv().is_ok() {
            let _ = handle.set_service_status(status(ServiceState::StopPending));
            let _ = body_tx.send(());
        }
    });
    let ok = BODY.get().is_some_and(|body| body(&body_rx));
    drop(body_rx);
    let mut stopped = status(ServiceState::Stopped);
    if !ok {
        stopped.exit_code = ServiceExitCode::ServiceSpecific(EXIT_FAILED);
    }
    let _ = handle.set_service_status(stopped);
    // The forwarding thread may still wait for a control; it ends with the process.
    drop(forward);
    Ok(())
}

/// Connects to the service manager and runs `body` as the service.
/// `body` returns after it receives from the given channel (stop or shutdown).
pub fn run(body: Body) -> Result<()> {
    let _ = BODY.set(body);
    service_dispatcher::start(SERVICE_NAME, ffi_service_main).map_err(svc)
}

fn svc(e: windows_service::Error) -> WinError {
    let detail = match &e {
        windows_service::Error::Winapi(io) => io.to_string(),
        _ => String::new(),
    };
    WinError::Other(format!("service manager: {e} {detail}"))
}

fn not_found(e: &windows_service::Error) -> bool {
    matches!(e, windows_service::Error::Winapi(io)
        if io.raw_os_error() == Some(ERROR_SERVICE_DOES_NOT_EXIST))
}

fn open(access: ServiceAccess) -> Result<Option<windows_service::service::Service>> {
    let manager =
        ServiceManager::local_computer(None::<&str>, ServiceManagerAccess::CONNECT).map_err(svc)?;
    match manager.open_service(SERVICE_NAME, access) {
        Ok(service) => Ok(Some(service)),
        Err(e) if not_found(&e) => Ok(None),
        Err(e) => Err(svc(e)),
    }
}

/// Creates the service, or updates its settings when it already exists.
pub fn install(exe: &Path) -> Result<()> {
    let info = ServiceInfo {
        name: SERVICE_NAME.into(),
        display_name: SERVICE_DISPLAY_NAME.into(),
        service_type: ServiceType::OWN_PROCESS,
        start_type: ServiceStartType::AutoStart,
        error_control: ServiceErrorControl::Normal,
        executable_path: exe.to_owned(),
        launch_arguments: vec!["service".into()],
        dependencies: vec![],
        account_name: None,
        account_password: None,
    };
    if let Some(service) = open(ServiceAccess::CHANGE_CONFIG)? {
        service.change_config(&info).map_err(svc)?;
    } else {
        let manager = ServiceManager::local_computer(
            None::<&str>,
            ServiceManagerAccess::CONNECT | ServiceManagerAccess::CREATE_SERVICE,
        )
        .map_err(svc)?;
        manager
            .create_service(&info, ServiceAccess::QUERY_STATUS)
            .map_err(svc)?;
    }
    sc(&[
        "failure",
        SERVICE_NAME,
        "reset=",
        "86400",
        "actions=",
        "restart/5000/restart/5000/restart/5000",
    ])?;
    // Without this flag Windows restarts only a crashed service, not one that reports an error.
    sc(&["failureflag", SERVICE_NAME, "1"])
}

fn sc(args: &[&str]) -> Result<()> {
    run_hidden(&system_exe("sc.exe"), args, Duration::from_secs(30))?.check("sc.exe")?;
    Ok(())
}

/// `None` when the service is not installed.
pub fn state() -> Result<Option<&'static str>> {
    let Some(service) = open(ServiceAccess::QUERY_STATUS)? else {
        return Ok(None);
    };
    let state = service.query_status().map_err(svc)?.current_state;
    Ok(Some(match state {
        ServiceState::Stopped => "stopped",
        ServiceState::StartPending => "start_pending",
        ServiceState::StopPending => "stop_pending",
        ServiceState::Running => "running",
        _ => "other",
    }))
}

pub fn start() -> Result<()> {
    let service = open(ServiceAccess::START)?
        .ok_or_else(|| WinError::Other("service is not installed".into()))?;
    match service.start::<&str>(&[]) {
        Err(windows_service::Error::Winapi(io))
            if io.raw_os_error() == Some(ERROR_SERVICE_ALREADY_RUNNING) =>
        {
            Ok(())
        }
        result => result.map_err(svc),
    }
}

/// Stops the service and waits. Returns false when it is not installed.
pub fn stop(timeout: Duration) -> Result<bool> {
    let Some(service) = open(ServiceAccess::STOP | ServiceAccess::QUERY_STATUS)? else {
        return Ok(false);
    };
    let deadline = Instant::now() + timeout;
    loop {
        let current = service.query_status().map_err(svc)?.current_state;
        if current == ServiceState::Stopped {
            return Ok(true);
        }
        if current == ServiceState::Running {
            // A failure here means the state changed meanwhile; the loop looks again.
            let _ = service.stop();
        }
        if Instant::now() >= deadline {
            return Err(WinError::Timeout(SERVICE_NAME.into()));
        }
        std::thread::sleep(Duration::from_millis(200));
    }
}

/// Stops and deletes the service. A missing service is not an error.
pub fn remove(timeout: Duration) -> Result<()> {
    if stop(timeout)? {
        if let Some(service) = open(ServiceAccess::DELETE)? {
            service.delete().map_err(svc)?;
        }
    }
    Ok(())
}
