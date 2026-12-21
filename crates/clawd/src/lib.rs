//! Clawd: keep Claude Code sessions alive in the background.
//!
//! - [`keeper`]: the daemon that owns every session in a PTY.
//! - [`history`]: past Claude conversations (for resume).
//! - [`client`]: talk to the keeper (used by the `clawd` CLI and Clawd Desk).
//! - [`proto`]: the wire protocol.
//! - [`live`]: live status from Claude Code hooks (`marigold hook`).
//! - [`status`]: guess idle / working / waiting from the screen text.
//! - [`bridge`]: stdio relays (`marigold bridge`, `marigold pipe`) for a window outside Linux.

pub mod agent;
pub mod ask;
#[cfg(unix)]
pub mod bridge;
pub mod chat;
pub mod client;
pub mod gemini_usage;
pub mod helpers;
pub mod history;
#[cfg(unix)]
pub mod hub;
#[cfg(unix)]
pub mod keeper;
pub mod jobs;
pub mod live;
#[cfg(unix)]
pub mod mcp;
pub mod paths;
pub mod prefs;
pub mod proto;
#[cfg(unix)]
pub mod setup;
pub mod status;
pub mod synapse_feed;
pub mod transcript;
pub mod usage;
pub mod workflow;
