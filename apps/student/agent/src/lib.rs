#![forbid(unsafe_code)]
//! Core of the student agent. Everything that needs Windows is behind [`platform::Platform`],
//! so the logic can be tested on any system.

pub mod activity;
pub mod app;
pub mod applocker;
pub mod apps;
pub mod audio;
pub mod commands;
pub mod conn;
pub mod demo;
pub mod desktop;
mod diag;
pub mod dns;
pub mod events;
pub mod files;
pub mod freeze;
mod hand;
pub mod input;
pub mod installs;
pub mod layer;
pub mod lesson;
pub mod lists;
pub mod login;
pub mod net;
pub mod nmh;
pub mod ops;
pub mod pipes;
pub mod platform;
pub mod policy;
pub mod poll;
pub mod problems;
pub mod relay;
pub mod roster;
pub mod run;
pub mod screen;
pub mod soft;
pub mod state;
pub mod supervisor;
pub mod templates;
pub mod tools;
pub mod transfer;
pub mod unpair;
pub mod update;
#[cfg(windows)]
pub mod win;
