#![cfg(windows)]
//! Safe wrappers around the Windows API. This is the only crate that contains `unsafe` code.

pub mod audio;
pub mod browsers;
pub mod capture;
pub mod clipboard;
pub mod dpapi;
pub mod error;
pub mod event;
pub mod firewall;
pub mod fs;
pub mod input;
pub mod kf;
pub mod lock;
pub mod net;
pub mod netcfg;
pub mod paths;
pub mod pipe;
pub mod proc;
pub mod process;
pub mod registry;
pub mod service;
pub mod session;
pub mod shell;
pub mod sysinfo;
pub mod tasks;
pub mod updaters;
mod util;
pub mod uwf;
pub mod window;
