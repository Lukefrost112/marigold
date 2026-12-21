//! The live Synapse feed: recent messages, their status pipeline, who answered
//! and what the reply was, plus each ClaudeBot session's state. Drawn by
//! Marigold's `synapse_panel` and Marigold's sidebar. Whichever window polls
//! leaves the answer in [`shared_path`], and the other one reads it.
//!
//! It is off unless you have one: a shell command that prints one JSON snapshot, in `~/.config/clawd/feed`
//! (or `CLAWD_SYNAPSE_FEED`). A background thread runs it inside Linux, killed after 12 s: every [`FAST`]
//! while the panel is open, every [`SLOW`] otherwise and after a failure. The UI thread only reads the last
//! result. `CLAWD_SYNAPSE=0` turns it off.

use serde::{Deserialize, Deserializer};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// Poll interval while the section is open or a message is being read.
pub const FAST: Duration = Duration::from_secs(5);
/// Poll interval when folded, and after a failure.
pub const SLOW: Duration = Duration::from_secs(30);
/// Routed or claimed for this long without an answer: about to fall back to the server.
pub const STALE_SECS: f64 = 180.0;

/// `null` reads as the type's default (the script prints nulls for empty columns).
fn nullable<'de, D: Deserializer<'de>, T: Default + Deserialize<'de>>(d: D) -> Result<T, D::Error> {
    Ok(Option::<T>::deserialize(d)?.unwrap_or_default())
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct Snapshot {
    /// Server clock (unix seconds) when the snapshot was taken.
    #[serde(deserialize_with = "nullable")]
    pub now: f64,
    /// The kill switch's value (`synapse pause-session`); null, 0, "0", "" = not paused.
    pub paused: serde_json::Value,
    #[serde(deserialize_with = "nullable")]
    pub agents: Vec<AgentState>,
    /// Newest first.
    #[serde(deserialize_with = "nullable")]
    pub messages: Vec<Message>,
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct AgentState {
    #[serde(deserialize_with = "nullable")]
    pub agent: String,
    /// Seconds since its last heartbeat.
    #[serde(deserialize_with = "nullable")]
    pub age_s: u64,
    #[serde(deserialize_with = "nullable")]
    pub online: bool,
    /// A ClaudeBot session (the fields below are set).
    #[serde(deserialize_with = "nullable")]
    pub session: bool,
    pub connected: Option<bool>,
    pub turns: Option<u64>,
    pub context_tokens: Option<u64>,
    pub last_error: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct Message {
    #[serde(deserialize_with = "nullable")]
    pub id: i64,
    /// whatsapp | discord | handoff
    #[serde(deserialize_with = "nullable")]
    pub source: String,
    #[serde(deserialize_with = "nullable")]
    pub chat: String,
    #[serde(deserialize_with = "nullable")]
    pub who: String,
    #[serde(deserialize_with = "nullable")]
    pub text: String,
    #[serde(deserialize_with = "nullable")]
    pub status: String,
    #[serde(deserialize_with = "nullable")]
    pub target: String,
    #[serde(deserialize_with = "nullable")]
    pub claimed_by: String,
    #[serde(deserialize_with = "nullable")]
    pub answered_by: String,
    #[serde(deserialize_with = "nullable")]
    pub note: String,
    #[serde(deserialize_with = "nullable")]
    pub created: f64,
    #[serde(deserialize_with = "nullable")]
    pub updated: f64,
    #[serde(deserialize_with = "nullable")]
    pub media: bool,
    #[serde(deserialize_with = "nullable")]
    pub replies: Vec<String>,
    #[serde(deserialize_with = "nullable")]
    pub events: Vec<Event>,
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct Event {
    #[serde(deserialize_with = "nullable")]
    pub ts: f64,
    #[serde(deserialize_with = "nullable")]
    pub kind: String,
    #[serde(deserialize_with = "nullable")]
    pub detail: String,
}

/// Parse the script's output.
pub fn parse(text: &str) -> anyhow::Result<Snapshot> {
    Ok(serde_json::from_str(text.trim())?)
}

impl Snapshot {
    pub fn paused(&self) -> bool {
        match &self.paused {
            serde_json::Value::Null => false,
            serde_json::Value::Bool(b) => *b,
            serde_json::Value::Number(n) => n.as_f64().is_some_and(|f| f != 0.0),
            serde_json::Value::String(s) => !matches!(s.trim(), "" | "0" | "false" | "off" | "no"),
            serde_json::Value::Array(a) => !a.is_empty(),
            serde_json::Value::Object(o) => !o.is_empty(),
        }
    }

    /// The ClaudeBot sessions (helper, -team, -public), in that order.
    pub fn bots(&self) -> Vec<&AgentState> {
        let mut v: Vec<&AgentState> = self.agents.iter().filter(|a| a.session || a.agent.starts_with("helper")).collect();
        v.sort_by_key(|a| (bot_rank(&a.agent), a.agent.clone()));
        v
    }
}

fn bot_rank(agent: &str) -> u8 {
    match agent {
        "helper" => 0,
        "helper-team" => 1,
        "helper-public" => 2,
        _ => 3,
    }
}

// ---------------------------------------------------------------------------
// Status pipeline
// ---------------------------------------------------------------------------

/// Where a message is in Synapse: in → routed → claimed → answered, or one of
/// the side exits.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stage {
    In,
    Queued,
    Routed,
    Claimed,
    Answered,
    Skipped,
    Ignored,
    Closed,
    /// A status this build does not know (shown as its own word).
    Other,
}

pub fn stage(status: &str) -> Stage {
    match status.trim().to_ascii_lowercase().as_str() {
        "in" | "new" | "received" => Stage::In,
        "queued" | "waiting" => Stage::Queued,
        "routed" => Stage::Routed,
        "claimed" | "sending" | "checking" | "check" | "prep" => Stage::Claimed,
        "answered" | "sent" | "done" => Stage::Answered,
        "skipped" => Stage::Skipped,
        "ignored" => Stage::Ignored,
        "closed" => Stage::Closed,
        _ => Stage::Other,
    }
}

impl Stage {
    /// The word shown on a row ("answered").
    pub fn word(self) -> &'static str {
        match self {
            Stage::In => "in",
            Stage::Queued => "queued",
            Stage::Routed => "routed",
            Stage::Claimed => "claimed",
            Stage::Answered => "answered",
            Stage::Skipped => "skipped",
            Stage::Ignored => "ignored",
            Stage::Closed => "closed",
            Stage::Other => "",
        }
    }

    /// Still on its way (someone should pick it up / is answering).
    pub fn open(self) -> bool {
        matches!(self, Stage::In | Stage::Queued | Stage::Routed | Stage::Claimed)
    }

    /// Finished without a reply.
    pub fn dropped(self) -> bool {
        matches!(self, Stage::Skipped | Stage::Ignored | Stage::Closed)
    }

    /// Steps of the main pipeline reached (in=1 .. answered=4); side exits 0.
    pub fn step(self) -> u8 {
        match self {
            Stage::In | Stage::Queued => 1,
            Stage::Routed => 2,
            Stage::Claimed => 3,
            Stage::Answered => 4,
            _ => 0,
        }
    }
}

impl Message {
    pub fn stage(&self) -> Stage {
        stage(&self.status)
    }

    /// The status word (the raw status when this build does not know it).
    pub fn status_word(&self) -> String {
        match self.stage() {
            Stage::Other => self.status.clone(),
            s => s.word().to_string(),
        }
    }

    /// Routed or claimed for [`STALE_SECS`] without an answer.
    pub fn stale(&self, now: f64) -> bool {
        matches!(self.stage(), Stage::Routed | Stage::Claimed) && now - self.created >= STALE_SECS
    }

    /// Who answered it, or who has it now (claimed), or where it was sent.
    pub fn responder(&self) -> Option<&str> {
        [&self.answered_by, &self.claimed_by, &self.target].into_iter().map(|s| s.trim()).find(|s| !s.is_empty())
    }

    /// When it reached its current status: the newest event, else `updated`.
    pub fn status_since(&self) -> f64 {
        self.events.iter().map(|e| e.ts).fold(self.updated.max(self.created), f64::max)
    }

    /// "Discord" / "WhatsApp" / "Handoff".
    pub fn source_label(&self) -> &str {
        source_label(&self.source)
    }

    /// The text under the message on a row: the first reply line, or what
    /// happened instead.
    pub fn reply_line(&self) -> String {
        if let Some(r) = self.replies.iter().map(|r| first_line(r)).find(|r| !r.is_empty()) {
            return r;
        }
        match self.stage() {
            Stage::Answered if self.source == "discord" => "reply sent (Discord, text not logged)".into(),
            Stage::Answered if self.source == "handoff" => "done (handoff job)".into(),
            Stage::Answered => "reply sent (text not found)".into(),
            s if s.dropped() => {
                let n = first_line(&self.note);
                if n.is_empty() { s.word().to_string() } else { format!("{} · {n}", s.word()) }
            }
            Stage::Routed | Stage::Queued | Stage::In => "waiting for an answer".into(),
            Stage::Claimed => "answering…".into(),
            _ => first_line(&self.note),
        }
    }
}

pub fn source_label(source: &str) -> &str {
    match source {
        "whatsapp" => "WhatsApp",
        "discord" => "Discord",
        "handoff" => "Handoff",
        other => other,
    }
}

/// Plain words for an agent name: the helper* sessions are "ClaudeBot".
pub fn agent_label(agent: &str) -> String {
    match agent {
        "helper" => "ClaudeBot".into(),
        "server" => "server (fallback)".into(),
        a => match a.strip_prefix("helper-") {
            Some(rest) => format!("ClaudeBot · {rest}"),
            None => a.to_string(),
        },
    }
}

/// The short name inside the header chips: "main", "team", "public".
pub fn bot_short(agent: &str) -> String {
    match agent.strip_prefix("helper") {
        Some("") => "main".into(),
        Some(rest) => rest.trim_start_matches('-').to_string(),
        None => agent.to_string(),
    }
}

/// The first non-empty line, whitespace squeezed.
pub fn first_line(text: &str) -> String {
    text.lines().map(str::trim).find(|l| !l.is_empty()).unwrap_or("").split_whitespace().collect::<Vec<_>>().join(" ")
}

/// "25k", "1.2M", "830".
pub fn tokens_short(n: u64) -> String {
    match n {
        0..1000 => n.to_string(),
        1000..1_000_000 => format!("{}k", (n + 500) / 1000),
        _ => format!("{:.1}M", n as f64 / 1e6),
    }
}

// ---------------------------------------------------------------------------
// The poller
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Default)]
pub struct FeedState {
    /// The newest good snapshot.
    pub snapshot: Option<Snapshot>,
    /// When it arrived (its `now` plus this age = the server's clock now).
    pub got_at: Option<Instant>,
    /// The last poll failed.
    pub failed: bool,
    /// A first poll has finished (good or not).
    pub tried: bool,
    /// Tests: a fixed state whose clock does not move.
    pub frozen: bool,
}

impl FeedState {
    /// The server's clock now.
    pub fn server_now(&self) -> f64 {
        let Some(s) = &self.snapshot else { return 0.0 };
        if self.frozen {
            return s.now;
        }
        s.now + self.got_at.map_or(0.0, |t| t.elapsed().as_secs_f64())
    }

    /// Seconds since the last good snapshot.
    pub fn age_secs(&self) -> Option<u64> {
        if self.frozen {
            return self.snapshot.as_ref().map(|_| 0);
        }
        self.got_at.map(|t| t.elapsed().as_secs())
    }
}

/// Runs the feed script on a thread; `fast` is set by the UI every frame.
pub struct FeedPoller {
    pub shared: Arc<Mutex<FeedState>>,
    fast: Arc<AtomicBool>,
}

impl FeedPoller {
    /// `None` when there is no [`command`], or it is turned off (`CLAWD_SYNAPSE=0`). `wake` runs after every poll (a window redraws).
    pub fn start(wake: impl Fn() + Send + 'static) -> Option<Self> {
        if std::env::var_os("CLAWD_SYNAPSE").is_some_and(|v| v == "0") {
            return None;
        }
        let cmd = command()?;
        let shared = Arc::new(Mutex::new(FeedState::default()));
        let fast = Arc::new(AtomicBool::new(false));
        let (s2, f2) = (shared.clone(), fast.clone());
        std::thread::Builder::new()
            .name("synapse-feed".into())
            .spawn(move || poll_loop(cmd, s2, f2, wake))
            .ok()?;
        Some(FeedPoller { shared, fast })
    }

    /// A fixed snapshot (tests and screenshots): never polls.
    pub fn fixed(snapshot: Option<Snapshot>, failed: bool) -> Self {
        let state = FeedState { got_at: snapshot.as_ref().map(|_| Instant::now()), snapshot, failed, tried: true, frozen: true };
        FeedPoller { shared: Arc::new(Mutex::new(state)), fast: Arc::new(AtomicBool::new(false)) }
    }

    pub fn set_fast(&self, on: bool) {
        self.fast.store(on, Ordering::Relaxed);
    }

    pub fn get(&self) -> FeedState {
        self.shared.lock().unwrap().clone()
    }
}

/// How long to wait before the next poll.
pub fn next_interval(fast: bool, failed: bool) -> Duration {
    if fast && !failed { FAST } else { SLOW }
}

fn poll_loop(cmd: String, shared: Arc<Mutex<FeedState>>, fast: Arc<AtomicBool>, wake: impl Fn()) {
    let mut last: Option<Instant> = None;
    loop {
        let failed = shared.lock().unwrap().failed;
        let due = last.is_none_or(|t| t.elapsed() >= next_interval(fast.load(Ordering::Relaxed), failed));
        if !due {
            // Short naps, so opening the section polls within a moment.
            std::thread::sleep(Duration::from_millis(250));
            continue;
        }
        last = Some(Instant::now());
        // Another window polled a moment ago: take its answer (one poller, not two).
        let out = shared_fresh(next_interval(fast.load(Ordering::Relaxed), failed)).or_else(|| {
            let out = run_feed(&cmd, Duration::from_secs(12));
            if let Some(text) = &out {
                share(text);
            }
            out
        });
        let parsed = out.as_deref().and_then(|t| parse(t).ok());
        {
            let mut st = shared.lock().unwrap();
            st.tried = true;
            match parsed {
                Some(snap) => {
                    st.snapshot = Some(snap);
                    st.got_at = Some(Instant::now());
                    st.failed = false;
                }
                None => st.failed = true,
            }
        }
        wake();
    }
}

/// Where a window leaves the last feed for the other one: `<runtime dir>/synapse-feed.json`.
pub fn shared_path() -> std::path::PathBuf {
    crate::paths::runtime_dir().join("synapse-feed.json")
}

/// The other window's feed, when it is younger than `within`.
fn shared_fresh(within: Duration) -> Option<String> {
    let p = shared_path();
    let age = std::fs::metadata(&p).and_then(|m| m.modified()).ok()?.elapsed().ok()?;
    (age < within).then(|| std::fs::read_to_string(&p).ok()).flatten().filter(|t| parse(t).is_ok())
}

fn share(text: &str) {
    let p = shared_path();
    let tmp = p.with_extension(format!("json.{}", std::process::id()));
    if std::fs::write(&tmp, text).is_ok() && std::fs::rename(&tmp, &p).is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
}

/// The owner's command, if there is one.
pub fn command() -> Option<String> {
    let file = std::env::var_os("XDG_CONFIG_HOME").map(std::path::PathBuf::from).unwrap_or_else(|| crate::paths::home().join(".config")).join("clawd/feed");
    std::env::var("CLAWD_SYNAPSE_FEED").ok().or_else(|| std::fs::read_to_string(file).ok()).map(|c| c.trim().to_string()).filter(|c| !c.is_empty())
}

/// Run the feed command, killed after `timeout`; `None` on any failure. The
/// output is read on a helper thread (a big snapshot cannot fill the pipe).
fn run_feed(cmd: &str, timeout: Duration) -> Option<String> {
    use std::io::Read;
    use std::process::Stdio;
    let mut command = crate::paths::linux_command("sh");
    command.args(["-c", cmd]);
    // A group of its own: what the command started has to end with it.
    #[cfg(unix)]
    std::os::unix::process::CommandExt::process_group(&mut command, 0);
    let mut child = command.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().ok()?;
    let mut out = child.stdout.take()?;
    let reader = std::thread::spawn(move || {
        let mut s = String::new();
        let _ = out.read_to_string(&mut s);
        s
    });
    let start = Instant::now();
    let ok = loop {
        match child.try_wait() {
            Ok(Some(st)) => break st.success(),
            Ok(None) if start.elapsed() > timeout => {
                #[cfg(unix)]
                let _ = nix::sys::signal::killpg(nix::unistd::Pid::from_raw(child.id() as i32), nix::sys::signal::Signal::SIGKILL);
                let _ = child.kill();
                let _ = child.wait();
                return None;
            }
            Ok(None) => std::thread::sleep(Duration::from_millis(25)),
            Err(_) => break false,
        }
    };
    let text = reader.join().ok()?;
    ok.then_some(text)
}

#[cfg(test)]
mod tests {
    use super::*;

    // Synthetic: made-up names and text, the shape of feed.py's output.
    const SAMPLE: &str = r##"{"now": 1000.5, "paused": null,
      "agents": [
        {"agent": "helper-team", "age_s": 4, "online": true, "session": true, "connected": true, "turns": 3, "context_tokens": 41200, "last_error": null},
        {"agent": "helper", "age_s": 4, "online": false, "session": true, "connected": false, "turns": 0, "context_tokens": 0, "last_error": "auth expired"},
        {"agent": "laptop", "age_s": 2, "online": true},
        {"agent": "shopfront", "age_s": 90000, "online": false}],
      "messages": [
        {"id": 9, "source": "discord", "chat": "#general", "who": "Pat", "text": "is the lab moved?", "status": "answered",
         "target": "helper-public", "claimed_by": "helper-public", "answered_by": "helper-public", "note": null,
         "created": 900, "updated": 930, "media": false, "replies": [], "events": [{"ts": 900, "kind": "in", "detail": ""}, {"ts": 931, "kind": "answered", "detail": "ok"}]},
        {"id": 8, "source": "whatsapp", "chat": "Study group", "who": "Sam", "text": "\n  hello   there \nsecond line", "status": "routed",
         "target": "laptop", "claimed_by": "", "answered_by": "", "note": "", "created": 700, "updated": 701, "media": true,
         "replies": null, "events": []},
        {"id": 7, "source": "whatsapp", "chat": "Class", "who": "Lee", "text": "x", "status": "skipped",
         "target": "server", "claimed_by": "server", "answered_by": "", "note": "group daily max", "created": 600, "updated": 601,
         "media": false, "replies": [], "events": []}]}"##;

    #[test]
    fn parses_the_feed_with_nulls_and_missing_fields() {
        let s = parse(SAMPLE).unwrap();
        assert_eq!(s.now, 1000.5);
        assert!(!s.paused());
        assert_eq!(s.agents.len(), 4);
        assert_eq!(s.agents[2].turns, None, "laptop is not a session");
        assert_eq!(s.messages.len(), 3);
        assert_eq!(s.messages[0].note, "", "null note");
        assert!(s.messages[1].replies.is_empty(), "null replies");
        assert!(s.messages[1].media);
        let bots: Vec<&str> = s.bots().iter().map(|a| a.agent.as_str()).collect();
        assert_eq!(bots, ["helper", "helper-team"], "main first, laptop/shopfront left out");
        assert_eq!(s.bots()[0].last_error.as_deref(), Some("auth expired"));
        // Unknown extra fields and a bare object still parse.
        assert!(parse(r#"{"now": 1, "extra": [1,2]}"#).unwrap().messages.is_empty());
        assert!(parse("not json").is_err());
    }

    #[test]
    fn paused_reads_the_kill_switch_value() {
        let p = |v: &str| parse(&format!(r#"{{"now":1,"paused":{v}}}"#)).unwrap().paused();
        assert!(!p("null") && !p("0") && !p("\"0\"") && !p("\"\"") && !p("false"));
        assert!(p("1") && p("\"1\"") && p("true") && p("\"helper-team\""));
    }

    #[test]
    fn status_maps_to_the_pipeline() {
        assert_eq!(stage("in"), Stage::In);
        assert_eq!(stage("routed"), Stage::Routed);
        assert_eq!(stage("claimed"), Stage::Claimed);
        assert_eq!(stage("answered"), Stage::Answered);
        assert_eq!(stage("Skipped"), Stage::Skipped);
        assert_eq!(stage("ignored"), Stage::Ignored);
        assert_eq!(stage("closed"), Stage::Closed);
        assert_eq!(stage("queued"), Stage::Queued);
        assert_eq!(stage("sending"), Stage::Claimed, "event-ish words map to their step");
        assert_eq!(stage("weird"), Stage::Other);
        assert_eq!([Stage::In, Stage::Routed, Stage::Claimed, Stage::Answered].map(Stage::step), [1, 2, 3, 4]);
        assert!(Stage::Routed.open() && !Stage::Answered.open() && Stage::Ignored.dropped());
        let m = Message { status: "weird".into(), ..Default::default() };
        assert_eq!(m.status_word(), "weird", "unknown statuses keep their own word");
    }

    #[test]
    fn rows_say_who_answered_and_what_the_reply_was() {
        let s = parse(SAMPLE).unwrap();
        let [discord, routed, skipped] = [&s.messages[0], &s.messages[1], &s.messages[2]];
        assert_eq!(discord.reply_line(), "reply sent (Discord, text not logged)");
        assert_eq!(discord.responder(), Some("helper-public"));
        assert_eq!(routed.responder(), Some("laptop"), "not answered yet: where it was sent");
        assert_eq!(routed.reply_line(), "waiting for an answer");
        assert_eq!(first_line(&routed.text), "hello there");
        assert_eq!(skipped.reply_line(), "skipped · group daily max");
        let answered = Message { status: "answered".into(), source: "whatsapp".into(), replies: vec!["".into(), "  On it.\nmore".into()], ..Default::default() };
        assert_eq!(answered.reply_line(), "On it.");
        assert_eq!(discord.status_since(), 931.0, "newest event");
        assert_eq!(agent_label("helper"), "ClaudeBot");
        assert_eq!(agent_label("helper-team"), "ClaudeBot · team");
        assert_eq!(agent_label("server"), "server (fallback)");
        assert_eq!(agent_label("laptop"), "laptop");
        assert_eq!(bot_short("helper"), "main");
        assert_eq!(bot_short("helper-public"), "public");
        assert_eq!(tokens_short(41200), "41k");
        assert_eq!(tokens_short(830), "830");
        assert_eq!(tokens_short(1_250_000), "1.2M");
    }

    #[test]
    fn routed_or_claimed_for_three_minutes_is_stale() {
        let m = |status: &str| Message { status: status.into(), created: 1000.0, ..Default::default() };
        assert!(!m("routed").stale(1000.0 + 179.0));
        assert!(m("routed").stale(1000.0 + 180.0));
        assert!(m("claimed").stale(1300.0));
        assert!(!m("answered").stale(5000.0), "answered is never stale");
        assert!(!m("in").stale(5000.0));
    }

    #[test]
    fn polls_fast_only_while_open_and_backs_off_after_failure() {
        assert_eq!(next_interval(true, false), FAST);
        assert_eq!(next_interval(false, false), SLOW);
        assert_eq!(next_interval(true, true), SLOW);
    }

    #[test]
    fn the_command_can_be_replaced_and_times_out() {
        assert_eq!(run_feed("printf '{\"now\": 5}'", Duration::from_secs(5)).as_deref(), Some("{\"now\": 5}"));
        assert_eq!(run_feed("exit 3", Duration::from_secs(5)), None);
        let t = Instant::now();
        assert_eq!(run_feed("sleep 5; true", Duration::from_millis(200)), None, "also what the shell started");
        assert!(t.elapsed() < Duration::from_secs(3), "killed at the timeout");
    }

    /// A real snapshot from `CLAWD_FEED_SAMPLE` (never committed: it holds private chats).
    #[test]
    #[ignore = "reads a real feed.py snapshot from CLAWD_FEED_SAMPLE"]
    fn parses_a_real_snapshot() {
        let Ok(path) = std::env::var("CLAWD_FEED_SAMPLE") else { return };
        let s = parse(&std::fs::read_to_string(path).unwrap()).unwrap();
        assert!(!s.messages.is_empty());
        assert!(s.messages.iter().all(|m| m.stage() != Stage::Other), "every status is known");
        eprintln!("{} agents, {} bots, {} messages", s.agents.len(), s.bots().len(), s.messages.len());
    }
}
