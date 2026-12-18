//! anubis-helper — raw disk access with administrator rights, kept out of
//! the interface.
//!
//! Anubis runs as the user. The first time it needs a raw disk, it starts
//! its own executable again in helper mode, with administrator rights
//! obtained through the system prompt ([`Helper::start`]). The helper
//! connects back over a private channel, proves it is the process Anubis
//! started, then serves [`protocol::Request`]s until Anubis closes the
//! channel. One prompt per session.
//!
//! The helper only reaches whole disks listed by `anubis-disk`, and never
//! writes to a system disk, whatever it is asked.
//!
//! See `docs/privileges.md` for the decision and its trade-offs.

mod client;
mod elevate;
pub mod protocol;
mod serve;
mod transport;

pub use client::Helper;
pub use elevate::LaunchError;
pub use serve::serve_from_args;

/// First argument that starts the executable in helper mode.
pub const HELPER_FLAG: &str = "--anubis-helper";
