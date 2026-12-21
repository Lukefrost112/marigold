//! Wire protocol between `marigold-keeper` and its clients (`marigold`, the window).
//!
//! Every connection starts with ONE request line: a JSON object followed by `\n`.
//! The keeper answers with ONE JSON response line.
//!
//! For `attach`, after the `{"ok":true,...}` response the connection switches to
//! binary frames in both directions:
//!
//! ```text
//! [kind: u8][len: u32 big-endian][payload: len bytes]
//! ```
//!
//! Client -> keeper: `INPUT` (bytes for the program), `RESIZE` (cols u16, rows u16), `DETACH`.
//! Keeper -> client: `OUTPUT` (bytes from the program), `EXIT` (exit code as i32 BE).
//!
//! You can poke the keeper by hand with socat:
//! `echo '{"cmd":"list"}' | socat - UNIX-CONNECT:$XDG_RUNTIME_DIR/marigold/keeper.sock`

use serde::{Deserialize, Serialize};
use std::io::{self, Read, Write};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(tag = "cmd", rename_all = "snake_case")]
pub enum Request {
    /// List all sessions.
    List,
    /// Start a new session. `argv` is the full program + args; when empty the keeper
    /// runs `claude --name <name>` (plus `--resume <id>` if `resume` is set).
    Create {
        name: String,
        cwd: String,
        #[serde(default)]
        argv: Vec<String>,
        #[serde(default)]
        resume: Option<String>,
        #[serde(default = "default_cols")]
        cols: u16,
        #[serde(default = "default_rows")]
        rows: u16,
    },
    /// Attach to a session: stream output, send input, resize.
    Attach { name: String, cols: u16, rows: u16 },
    /// Kill a session (SIGHUP to the program's process group, then SIGKILL).
    Kill { name: String },
    /// Remove a session that has already exited.
    Forget { name: String },
    /// Give a session a new name (running or exited).
    Rename { name: String, to: String },
    /// Status of one session.
    Status { name: String },
    /// Plain text of what is on the session's screen right now (for scripts / debugging).
    Peek { name: String },
    /// Marigold hub: type `text` into session `name` as a message from session `from`
    /// (see [`crate::hub`]). Answers `text: "delivered"` or `"queued"`, or an error.
    Send { name: String, from: String, text: String },
    /// A person typing from a window that shows no terminal (the chat window).
    /// Unlike an attach it never resizes the session. `enter`: `text` is a message,
    /// pasted and sent with Enter; refused while the session waits on a question
    /// (Enter would answer it) or a draft is in its prompt. Otherwise `text` is
    /// raw keys. `expect`: refuse unless this is on the screen right now, so an
    /// answer never lands on another question than the one the person saw.
    Input {
        name: String,
        text: String,
        #[serde(default)]
        enter: bool,
        #[serde(default)]
        expect: Option<String>,
    },
    /// Marigold hub: hand over, and remove from the queue, the messages waiting for
    /// session `name` because it was busy. Called by that session's own Claude
    /// Code hook (`marigold hook`) to deliver them mid-turn (see [`crate::hub`]).
    /// Answers `text` = the messages, blank-line separated (none = no `text`).
    TakeMail { name: String },
    /// Open again what ran when the last keeper ended ([`crate::again`]). Answers `text`: what could not be, and why.
    Restore,
    /// Don't offer that any more. The conversations stay.
    LetGo,
    /// Stop the keeper (closes every session; the next keeper has them in `left`).
    Shutdown,
}

fn default_cols() -> u16 {
    120
}
fn default_rows() -> u16 {
    36
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Hash, Default)]
#[serde(rename_all = "snake_case")]
pub enum Status {
    /// Program is at its input prompt.
    #[default]
    Idle,
    /// Program is busy (Claude shows "esc to interrupt").
    Working,
    /// Program asks the user something (a permission prompt).
    Waiting,
    /// Program has exited; the session stays listed until forgotten.
    Exited,
}

impl Status {
    pub fn label(self) -> &'static str {
        match self {
            Status::Idle => "idle",
            Status::Working => "working",
            Status::Waiting => "needs you",
            Status::Exited => "exited",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
pub struct SessionInfo {
    pub name: String,
    pub cwd: String,
    pub argv: Vec<String>,
    pub pid: Option<u32>,
    pub status: Status,
    /// One line describing what the program is doing now (best effort).
    pub activity: String,
    /// Unix seconds when the session was created.
    pub created: u64,
    /// Seconds since the program last printed anything.
    pub quiet_secs: u64,
    pub exit_code: Option<i32>,
    pub attached: usize,
    /// Filled in by the clients from the hook status files ([`crate::live`]),
    /// never by the keeper (so an older keeper keeps working).
    /// Extra detail, e.g. the first line of Claude's last reply.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub note: String,
    /// What it is doing, in its own words ([`crate::doing`]; client-filled).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub doing: Option<String>,
    /// Unix ms when the current state began, when known.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub since_ms: Option<u64>,
    /// True when the status came from Claude Code hooks, false = screen guess.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub live: bool,
    /// The tool Claude is running right now (`Bash`, `Edit`, `mcp__x__y`), from
    /// the hooks; `None` while thinking, waiting or idle. Filled in by the clients.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tool: Option<String>,
    /// Subagents this session started, newest last (from the hooks; client-filled).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub agents: Vec<SubAgent>,
    /// Workflow runs (Claude Code's Workflow tool) this session started, newest
    /// last, each with its own agents (from the hooks and the run's files;
    /// client-filled). Their agents are not in `agents`; see [`SessionInfo::all_agents`].
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub workflows: Vec<Workflow>,
    /// Commands it left running in the background ([`crate::jobs`]), oldest first (client-filled).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub jobs: Vec<Job>,
}

/// A command running in the background of a session.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
pub struct Job {
    /// Claude Code's task id.
    pub id: String,
    /// The description Claude gave it, else the start of the command.
    pub what: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub command: String,
    /// Unix ms.
    pub started: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ended: Option<u64>,
    /// The file its output goes to.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub output: Option<String>,
    /// The subagent that started it, if one did.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub by: Option<String>,
    /// The process that writes the output, once it was seen.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pid: Option<u32>,
}

impl Job {
    pub fn end(&mut self, now: u64) {
        self.ended.get_or_insert(now);
    }
}

impl SessionInfo {
    /// Every subagent: the session's own first, then each workflow's.
    pub fn all_agents(&self) -> impl Iterator<Item = &SubAgent> {
        self.agents.iter().chain(self.workflows.iter().flat_map(|w| w.agents.iter()))
    }
}

/// A workflow run (the Workflow tool): a script that runs many agents in
/// phases. Hooks give its launch and its agents; the run's own files
/// (`journal.jsonl` while it runs, `<run>.json` at the end) give the agents'
/// labels and phases and the final state, see [`crate::workflow`].
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
pub struct Workflow {
    /// The run id (`wf_996cedd9-c5e`); `pending-<ms>` between the Workflow
    /// call and its answer, which carries the real one.
    pub id: String,
    /// `workflowName` from the tool's answer ("Workflow" until then).
    pub name: String,
    /// One-line description the script gave (`summary`).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub summary: String,
    /// Unix ms the call was seen.
    pub started: u64,
    /// Unix ms it finished (from the run file, or the tool's own answer).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ended: Option<u64>,
    /// The run file's `status` once finished: `completed`, `killed`, `failed`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub outcome: Option<String>,
    /// Phase titles in order, when known (the run file, else the script's `meta`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub phases: Vec<String>,
    /// `transcriptDir`: `<session>/subagents/workflows/<run>` (journal and agent files).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dir: Option<String>,
    /// `scriptPath` of the saved script.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub script: Option<String>,
    /// Unix ms of its last event.
    pub ts: u64,
    /// Its agents, in start order. Each has `workflow`-style context in `phase`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub agents: Vec<SubAgent>,
}

/// A subagent (Claude Code's Agent tool) that a session started, as the hooks
/// saw it: `SubagentStart`/`SubagentStop` plus the tool events that carry its
/// `agent_id`.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
pub struct SubAgent {
    /// Claude Code's `agent_id`; `None` until SubagentStart links it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    /// `agent_type` / `subagent_type` ("general-purpose", "Explore", ...).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub kind: String,
    /// The Agent tool's `description` ("Builder – list reorder"), else the type.
    pub desc: String,
    /// Unix ms it started.
    pub started: u64,
    /// Unix ms it finished (SubagentStop).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ended: Option<u64>,
    /// The tool it is running now.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tool: Option<String>,
    /// "Editing app.rs", "Thinking…", "Done".
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub activity: String,
    /// Unix ms of its last event.
    pub ts: u64,
    /// Its transcript file, when a hook said where it is (`SubagentStop`'s
    /// `agent_transcript_path`, or derived from the session's `transcript_path`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub transcript: Option<String>,
    /// The Claude conversation id of the session that started it (client-filled
    /// from the hook record; used to find the transcript when `transcript` is unset).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub session_id: Option<String>,
    /// The workflow phase it belongs to (its title), for workflow agents.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub phase: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
pub struct Response {
    pub ok: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub sessions: Vec<SessionInfo>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub session: Option<SessionInfo>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    /// To a list: what ran when the last keeper ended and wasn't opened again.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub left: Vec<crate::again::Left>,
}

impl Response {
    pub fn ok() -> Self {
        Response { ok: true, ..Default::default() }
    }
    pub fn err(msg: impl Into<String>) -> Self {
        Response { ok: false, error: Some(msg.into()), ..Default::default() }
    }
}

pub const INPUT: u8 = 1;
pub const RESIZE: u8 = 2;
pub const DETACH: u8 = 3;
pub const OUTPUT: u8 = 10;
pub const EXIT: u8 = 11;

/// Largest frame we accept, so a broken peer cannot make us allocate gigabytes.
pub const MAX_FRAME: usize = 8 * 1024 * 1024;

pub fn write_frame(w: &mut impl Write, kind: u8, payload: &[u8]) -> io::Result<()> {
    let mut buf = Vec::with_capacity(5 + payload.len());
    buf.push(kind);
    buf.extend_from_slice(&(payload.len() as u32).to_be_bytes());
    buf.extend_from_slice(payload);
    w.write_all(&buf)?;
    w.flush()
}

pub fn read_frame(r: &mut impl Read) -> io::Result<(u8, Vec<u8>)> {
    let mut head = [0u8; 5];
    r.read_exact(&mut head)?;
    let len = u32::from_be_bytes([head[1], head[2], head[3], head[4]]) as usize;
    if len > MAX_FRAME {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "frame too large"));
    }
    let mut payload = vec![0u8; len];
    r.read_exact(&mut payload)?;
    Ok((head[0], payload))
}

pub fn resize_payload(cols: u16, rows: u16) -> [u8; 4] {
    let c = cols.to_be_bytes();
    let r = rows.to_be_bytes();
    [c[0], c[1], r[0], r[1]]
}

pub fn parse_resize(p: &[u8]) -> Option<(u16, u16)> {
    if p.len() != 4 {
        return None;
    }
    Some((u16::from_be_bytes([p[0], p[1]]), u16::from_be_bytes([p[2], p[3]])))
}

/// Session names become kitty tab titles, socket keys and CLI args: keep them simple.
pub fn valid_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 40
        && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_' || c == '.')
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn request_json_shape() {
        let r: Request = serde_json::from_str(r#"{"cmd":"create","name":"a","cwd":"/tmp"}"#).unwrap();
        assert_eq!(
            r,
            Request::Create { name: "a".into(), cwd: "/tmp".into(), argv: vec![], resume: None, cols: 120, rows: 36 }
        );
        assert_eq!(serde_json::to_string(&Request::List).unwrap(), r#"{"cmd":"list"}"#);
    }

    #[test]
    fn frames_round_trip() {
        let mut buf = Vec::new();
        write_frame(&mut buf, INPUT, b"hello").unwrap();
        write_frame(&mut buf, RESIZE, &resize_payload(80, 24)).unwrap();
        let mut r = &buf[..];
        assert_eq!(read_frame(&mut r).unwrap(), (INPUT, b"hello".to_vec()));
        let (k, p) = read_frame(&mut r).unwrap();
        assert_eq!(k, RESIZE);
        assert_eq!(parse_resize(&p), Some((80, 24)));
    }

    #[test]
    fn names() {
        assert!(valid_name("footbridge_2"));
        assert!(!valid_name("has space"));
        assert!(!valid_name(""));
        assert!(!valid_name("../x"));
    }
}
