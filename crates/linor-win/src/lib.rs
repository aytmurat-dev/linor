#![cfg(windows)]
//! Safe wrappers around the Windows API. This is the only crate that contains `unsafe` code.

pub mod error;
pub mod event;
pub mod paths;
pub mod proc;
pub mod registry;
pub mod service;
mod util;
