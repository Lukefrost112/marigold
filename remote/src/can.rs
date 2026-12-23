//! What a guest can be allowed in a session.
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Can {
    See,
    Write,
    /// Questions and plans.
    Answer,
    /// "Yes" on a permission prompt.
    Approve,
    /// What runs under it, and stopping it.
    Run,
    /// What tools did, changed files, pictures.
    Files,
    Pages,
}
