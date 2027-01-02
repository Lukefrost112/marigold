//! Keep Claude Code sessions alive in the background.
//!
//! - [`keeper`]: the daemon that owns every session in a PTY.
//! - [`history`]: past Claude conversations (for resume).
//! - [`client`]: talk to the keeper (used by the command line and the window).
//! - [`proto`]: the wire protocol.
//! - [`live`]: live status from Claude Code hooks (`marigold hook`).
//! - [`status`]: guess idle / working / waiting from the screen text.
//! - [`bridge`]: stdio relays (`marigold bridge`, `marigold pipe`) for a window outside Linux.

pub mod again;
pub mod agent;
pub mod ask;
pub mod before;
#[cfg(unix)]
pub mod bridge;
pub mod chat;
pub mod client;
pub mod codex;
pub mod codex_usage;
pub mod gemini_usage;
pub mod heavy;
pub mod helpers;
pub mod handover;
pub mod history;
pub mod group;
pub mod guard;
#[cfg(unix)]
pub mod hub;
pub mod doing;
#[cfg(unix)]
pub mod keeper;
pub mod jobs;
#[cfg(unix)]
pub mod limits;
pub mod live;
#[cfg(unix)]
pub mod made;
#[cfg(unix)]
pub mod mcp;
pub mod mode;
pub mod paths;
pub mod prefs;
pub mod remote;
pub mod proto;
#[cfg(unix)]
pub mod setup;
pub mod status;
pub mod talks;
pub mod transcript;
pub mod usage;
pub mod workflow;
