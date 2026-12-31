#![forbid(unsafe_code)]
//! Shared types of Linor: constants, signed documents, permits, protocol messages.

pub mod applocker;
pub mod consts;
pub mod crypto;
pub mod diag;
pub mod dnscfg;
pub mod doc;
pub mod error;
pub mod files;
pub mod freeze;
pub mod hardening;
pub mod i18n;
pub mod installs;
pub mod keyfile;
pub mod lists;
pub mod lock_screen;
pub mod logging;
pub mod net;
pub mod pair;
pub mod permit;
pub mod policy;
pub mod proto;
pub mod restrict;
pub mod screen;
pub mod soft;
pub mod state;
pub mod time;
pub mod update;
pub mod updaters;
pub mod wallpaper;
