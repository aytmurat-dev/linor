#![forbid(unsafe_code)]
//! iroh endpoints, framing, RPC and LAN discovery (section E of the plan).

pub mod discovery;
pub mod endpoint;
pub mod frame;
pub mod rpc;

pub use iroh;
