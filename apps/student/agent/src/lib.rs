#![forbid(unsafe_code)]
//! Core of the student agent. Everything that needs Windows is behind [`platform::Platform`],
//! so the logic can be tested on any system.

pub mod app;
pub mod commands;
pub mod conn;
pub mod dns;
pub mod lesson;
pub mod ops;
pub mod platform;
pub mod policy;
pub mod run;
pub mod state;
pub mod supervisor;
#[cfg(windows)]
pub mod win;
