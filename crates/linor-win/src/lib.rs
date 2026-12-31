#![cfg(windows)]
//! Safe wrappers around the Windows API. This is the only crate that contains `unsafe` code.

pub mod applocker;
pub mod browsers;
pub mod capture;
pub mod clipboard;
pub mod console;
pub mod dpapi;
pub mod error;
pub mod event;
pub mod firewall;
pub mod fs;
pub mod input;
pub mod job;
pub mod kf;
pub mod lock;
pub mod net;
pub mod netcfg;
pub mod paths;
pub mod pipe;
pub mod proc;
pub mod process;
pub mod registry;
pub mod restrict;
pub mod service;
pub mod session;
pub mod shell;
pub mod soft;
pub mod sound;
pub mod sysinfo;
pub mod tasks;
pub mod updaters;
mod util;
pub mod uwf;
pub mod wallpaper;
pub mod window;

/// Tests that show or read the screen take turns: a lock hides the screen from a capture.
#[cfg(test)]
pub(crate) fn screen_test() -> std::sync::MutexGuard<'static, ()> {
    static SCREEN: std::sync::Mutex<()> = std::sync::Mutex::new(());
    SCREEN
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}
