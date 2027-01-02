//! What Marigold's sidebar had and Marigold now shows too: starting a session (new,
//! or resuming a past conversation), and Claude's and Gemini's limits. The rules live in `marigold_core`; this only shapes
//! them for the page. How sessions are arranged is one file both windows write (`marigold_core::prefs`).

use anyhow::{Context, Result, bail};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use marigold_core::agent::Agent;
use marigold_core::history::{self, Conversation};
use marigold_core::proto::{self, Request};
use marigold_core::usage::{self, Level};
use marigold_core::prefs::{Change, SessionPrefs};
use marigold_core::{client, codex_usage, gemini_usage, paths};
use serde::Serialize;

// ---------------------------------------------------------------------------
// Limits
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Claude {
    pub percent: f64,
    /// "Thu 01:00", local.
    pub resets: Option<String>,
    /// Day of the weekly window (1..7) and the pace line for today (day x 10%).
    pub day: Option<i64>,
    pub line: Option<i64>,
    /// Over today's line (the number the pace is checked against is above it).
    pub over: bool,
    /// the user's own share and everyone else's, when [`marigold_core::usage::split_path`] says it.
    pub mine: Option<f64>,
    pub others: Option<f64>,
    /// "calm" | "warn" | "high"
    pub level: &'static str,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Window {
    pub percent: f64,
    pub resets: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Plan {
    pub five_hour: Option<Window>,
    pub week: Option<Window>,
    /// Of the one the bar shows: the week, else the five hours.
    pub level: &'static str,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct Limits {
    pub claude: Option<Claude>,
    pub gemini: Option<Plan>,
    pub chatgpt: Option<Plan>,
}

fn level(l: Level) -> &'static str {
    match l {
        Level::Calm => "calm",
        Level::Warn => "warn",
        Level::High => "high",
    }
}

pub fn claude_from(u: &usage::Usage, now: i64) -> Claude {
    let pace = u.daily_line(now);
    Claude {
        percent: u.percent.round(),
        resets: u.resets_at.and_then(usage::local_day_time),
        day: pace.map(|p| p.0),
        line: pace.map(|p| p.1),
        over: u.over_pace(now).is_some(),
        mine: u.mine.map(f64::round),
        others: u.others().map(f64::round),
        level: level(u.level_at(now)),
    }
}

/// Google's and OpenAI's own numbers; a window whose reset has passed is no longer true, so it is left out.
pub fn plan_from(five_hour: &Option<gemini_usage::Window>, weekly: &Option<gemini_usage::Window>, now: i64) -> Option<Plan> {
    let w = |w: &Option<gemini_usage::Window>| w.as_ref().filter(|w| w.resets_at > now).map(|w| Window { percent: w.used_percent.round(), resets: usage::local_day_time(w.resets_at) });
    let (five_hour, week) = (w(five_hour), w(weekly));
    let percent = week.as_ref().or(five_hour.as_ref())?.percent;
    Some(Plan { level: level(usage::Usage { percent, resets_at: None, mine: None, mine_low: None }.level()), five_hour, week })
}

/// Ask agy and Codex themselves, when the numbers are old (agy says its own on its own only while a session of Marigold's runs). It takes
/// a second or two: never on the way to an answer for the page.
pub fn refresh_limits() {
    #[cfg(unix)]
    let _ = (gemini_usage::refresh(), codex_usage::refresh());
    // An older helper doesn't know this, and changes nothing.
    #[cfg(not(unix))]
    let _ = client::run_helper(&["limits"]);
}

// ---------------------------------------------------------------------------
// Is everything there? (the first start)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Setup {
    /// What is missing first: `ready`, `no-wsl`, `no-linux`, `no-helper`, `no-agent` (none of Claude Code, agy and Codex), `no-sign-in`.
    /// One agent is enough: Claude Code signed in, or Antigravity's `agy` (Gemini) or Codex (ChatGPT), which sign in in their own terminal.
    pub state: &'static str,
    pub distro: String,
    /// Every agent that is here reports to Marigold (their hooks).
    pub hooks: bool,
    /// Claude Code is here and signed in.
    pub claude: bool,
    /// Antigravity's `agy` is there too.
    pub gemini: bool,
    /// Codex is there too, and whether somebody has signed in to it.
    pub chatgpt: bool,
    pub chatgpt_signed_in: bool,
    /// Codex has Marigold's hooks, but its person hasn't allowed them in Codex yet: it doesn't run them.
    pub chatgpt_asks: bool,
    /// Whisper is there, to talk instead of typing.
    pub voice: bool,
}

/// What the helper says of itself (`marigold where`).
pub fn setup_from(json: &str) -> Option<Setup> {
    let v: serde_json::Value = serde_json::from_str(json.trim()).ok()?;
    let there = |k: &str| v.get(k).is_some_and(|p| p.is_string());
    let claude = there("claude") && !v.get("signed_in").is_some_and(|s| s == false);
    let (gemini, chatgpt) = (there("agy"), there("codex"));
    let is = |k: &str| v.get(k).and_then(|h| h.as_bool());
    Some(Setup {
        state: if claude || gemini || chatgpt { "ready" } else if there("claude") { "no-sign-in" } else { "no-agent" },
        distro: v.get("distro").and_then(|d| d.as_str()).filter(|d| !d.is_empty()).unwrap_or("Linux").to_string(),
        // An older helper doesn't say agy_hooks: then it isn't asked about.
        hooks: (!there("claude") || v.get("hooks")?.as_bool()?) && (!gemini || is("agy_hooks").unwrap_or(true)) && (!chatgpt || is("codex_hooks").unwrap_or(true)),
        claude,
        gemini,
        chatgpt,
        chatgpt_signed_in: is("codex_signed_in").unwrap_or(false),
        chatgpt_asks: chatgpt && is("codex_hooks") == Some(true) && is("codex_trusted") == Some(false),
        voice: v.get("voice").and_then(|v| v.as_bool()).unwrap_or(false),
    })
}

/// What every session made and changed, the newest first (`marigold made`, on the Linux side: those files are big).
pub fn made() -> anyhow::Result<serde_json::Value> {
    #[cfg(unix)]
    return Ok(serde_json::to_value(marigold_core::made::all()?)?);
    #[cfg(not(unix))]
    Ok(serde_json::from_str(&client::run_helper(&["made"])?)?)
}

pub fn setup() -> Setup {
    #[cfg(unix)]
    let said = serde_json::to_string(&marigold_core::setup::here()).map_err(anyhow::Error::from);
    #[cfg(not(unix))]
    let said = client::run_helper(&["where"]);
    if let Some(s) = said.ok().and_then(|s| setup_from(&s)) {
        return s;
    }
    let none = |state, distro| Setup { state, distro, hooks: false, claude: false, gemini: false, chatgpt: false, chatgpt_signed_in: false, chatgpt_asks: false, voice: false };
    #[cfg(not(unix))]
    {
        use std::os::windows::process::CommandExt;
        if let Some(p) = paths::ask_wsl(std::env::var("MARIGOLD_WSL_DISTRO").ok().as_deref().or(Some(paths::place().distro.as_str()).filter(|d| *d != "Linux"))) {
            return none("no-helper", p.distro);
        }
        let wsl = std::process::Command::new("wsl.exe").arg("--status").creation_flags(0x0800_0000).output();
        if !wsl.is_ok_and(|o| o.status.success()) {
            return none("no-wsl", "Linux".into());
        }
    }
    none("no-linux", "Linux".into())
}

/// Let Claude Code report to Marigold, or stop that. What was done, in words.
pub fn set_hooks(on: bool) -> anyhow::Result<String> {
    let args: &[&str] = if on { &[] } else { &["--remove"] };
    #[cfg(unix)]
    return marigold_core::setup::run(&args.iter().map(|a| a.to_string()).collect::<Vec<_>>());
    #[cfg(not(unix))]
    client::run_helper(&[&["setup"], args].concat())
}

/// Is its week still running? After the reset nothing is known until an answer says it: the old number would read as "nothing left".
fn still_counts(u: &usage::Usage, now: i64) -> bool {
    u.resets_at.is_none_or(|r| r > now)
}

/// Read both files now.
pub fn limits() -> Limits {
    let now = usage::now_secs();
    let claude = std::fs::read(usage::path()).ok().and_then(|b| usage::parse(&b)).filter(|u| still_counts(u, now)).map(|mut u| {
        let split = std::fs::read(usage::split_path()).ok();
        u.mine = split.as_deref().and_then(|b| usage::parse_split(b, u.resets_at, now));
        u.mine_low = split.as_deref().and_then(|b| usage::parse_split_low(b, u.resets_at, now));
        let mut c = claude_from(&u, now);
        // The line of the day is a habit of its owner: only for who has asked for it.
        if !paths::config_dir().join("pace").exists() {
            (c.day, c.line, c.over, c.level) = (None, None, false, level(u.level()));
        }
        c
    });
    Limits { claude, gemini: gemini_usage::read().and_then(|g| plan_from(&g.five_hour, &g.weekly, now)), chatgpt: codex_usage::read().and_then(|c| plan_from(&c.five_hour, &c.weekly, now)) }
}

// ---------------------------------------------------------------------------
// Folders and past conversations
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct Folders {
    /// Where sessions were started lately, newest first.
    pub recent: Vec<String>,
}

/// Where your last conversations were, at once (no scan of past conversations: that takes seconds from Windows).
pub fn folders() -> Folders {
    let mut recent: Vec<String> = Vec::new();
    // As the last look at them found it.
    let past = SCANNED.lock().unwrap().iter().flat_map(|(_, c)| c.iter().map(|c| c.cwd.clone())).collect::<Vec<_>>();
    for f in past {
        if !recent.contains(&f) && recent.len() < 8 && paths::local(&f).is_dir() {
            recent.push(f);
        }
    }
    Folders { recent }
}

/// A past conversation, for the resume list.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Past {
    pub id: String,
    pub title: String,
    pub project: String,
    pub cwd: String,
    pub ago: String,
    pub prompts: Option<usize>,
    /// Already running in this session: it is switched to, not started again.
    pub open_as: Option<String>,
    /// Whose it is: it goes on in the same one.
    pub agent: Agent,
}

/// `running`: conversation ids with the session that has each, as their hooks said (a session started fresh has its id
/// nowhere else).
pub fn past(convs: &[Conversation], sessions: &[proto::SessionInfo], running: &[(String, String)], now: u64) -> Vec<Past> {
    convs
        .iter()
        .take(300)
        .map(|c| Past {
            id: c.id.clone(),
            title: c.label().chars().take(160).collect(),
            project: c.project().to_string(),
            cwd: c.cwd.clone(),
            ago: history::relative_time(now.saturating_sub(c.modified)),
            prompts: c.prompts,
            open_as: c.live_in(sessions).map(|s| s.name.clone()).or_else(|| running.iter().find(|(id, _)| *id == c.id).map(|(_, s)| s.clone())),
            agent: c.agent,
        })
        .collect()
}

/// The last scan and when it finished.
static SCANNED: std::sync::Mutex<Option<(std::time::Instant, Vec<Conversation>)>> = std::sync::Mutex::new(None);
/// Only one scan at a time. It keeps what it read: the first one, over thousands of files, takes seconds from Windows, the next ones
/// read only what changed.
static SCANNING: std::sync::LazyLock<std::sync::Mutex<history::Known>> = std::sync::LazyLock::new(Default::default);

/// Past conversations, newest first: the last scan when it is under a minute old, else a new one.
pub fn conversations() -> Vec<Conversation> {
    let fresh = |s: &Option<(std::time::Instant, Vec<Conversation>)>| s.as_ref().filter(|(t, _)| t.elapsed().as_secs() < 5).map(|(_, c)| c.clone());
    if let Some(c) = fresh(&SCANNED.lock().unwrap()) {
        return c;
    }
    let mut known = SCANNING.lock().unwrap();
    if let Some(c) = fresh(&SCANNED.lock().unwrap()) {
        return c; // Another caller scanned while this one waited.
    }
    let mut c = known.scan(&history::projects_dir());
    // Gemini's: one small file.
    c.extend(history::agy_scan(&history::agy_history(), &marigold_core::transcript::agy_brain()));
    c.extend(history::codex_scan(&marigold_core::codex::home().join("sessions")));
    c.sort_by(|a, b| b.modified.cmp(&a.modified).then(a.id.cmp(&b.id)));
    *SCANNED.lock().unwrap() = Some((std::time::Instant::now(), c.clone()));
    c
}

// ---------------------------------------------------------------------------
// Starting a session
// ---------------------------------------------------------------------------

fn taken() -> Result<Vec<String>> {
    Ok(client::request(&Request::List)?.sessions.into_iter().map(|s| s.name).collect())
}

/// A free name for a session in `folder` (its folder name, then -2, -3…).
pub fn name_for(folder: &str, taken: &[String]) -> String {
    history::session_name_for(folder, &taken.iter().map(String::as_str).collect::<Vec<_>>())
}

pub fn suggest_name(folder: &str) -> String {
    name_for(folder, &taken().unwrap_or_default())
}

/// Why a new session can't start, in words; `None` when it can.
pub fn check(name: &str, folder: &str, taken: &[String], exists: impl Fn(&str) -> bool) -> Option<String> {
    if !proto::valid_name(name) {
        Some("Name: use letters, digits, - _ or . (at most 40).".into())
    } else if taken.iter().any(|t| t == name) {
        Some(format!("A session called {name} already exists. Choose another name."))
    } else if folder.trim().is_empty() || !exists(folder) {
        Some(format!("Folder not found: {folder}. Choose another folder."))
    } else {
        None
    }
}

/// `~` and `~/x` as the Linux home.
pub fn expand(folder: &str) -> String {
    let f = folder.trim();
    match f.strip_prefix('~') {
        Some(rest) if rest.is_empty() || rest.starts_with('/') => format!("{}{rest}", paths::linux_home()),
        _ => f.to_string(),
    }
}

/// The folders in one folder, for "Browse…". Linux paths, as the keeper wants them.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Listing {
    pub path: String,
    pub folders: Vec<String>,
    /// More than are shown.
    pub more: usize,
}

/// `~`, `.`, `..` and double slashes taken out: `\\wsl.localhost` paths don't know them.
fn tidy(folder: &str) -> String {
    let mut parts: Vec<&str> = Vec::new();
    let full = expand(folder);
    for p in full.split('/') {
        match p {
            "" | "." => {}
            ".." => drop(parts.pop()),
            p => parts.push(p),
        }
    }
    format!("/{}", parts.join("/"))
}

const SHOWN: usize = 500;

/// Hidden ones stay out. A folder that isn't there: the nearest one above it that is.
pub fn browse(folder: &str) -> Result<Listing> {
    let mut path = tidy(folder);
    while !paths::local(&path).is_dir() {
        if path == "/" {
            bail!("The Linux folders can't be reached.");
        }
        path = path.rsplit_once('/').map_or("", |x| x.0).to_string();
        if path.is_empty() {
            path = "/".into();
        }
    }
    let read = std::fs::read_dir(paths::local(&path)).with_context(|| format!("Can't look into {path}"))?;
    let mut folders: Vec<String> = read
        .flatten()
        .filter(|e| e.file_type().is_ok_and(|t| t.is_dir() || (t.is_symlink() && e.path().is_dir())))
        .filter_map(|e| e.file_name().into_string().ok())
        .filter(|n| !n.starts_with('.'))
        .collect();
    folders.sort_by_cached_key(|n| n.to_lowercase());
    let more = folders.len().saturating_sub(SHOWN);
    folders.truncate(SHOWN);
    Ok(Listing { path, folders, more })
}

/// A new folder; its path back. What is missing above it is made too.
pub fn make_folder(folder: &str) -> Result<String> {
    if !(folder.trim().starts_with('/') || folder.trim().starts_with('~')) {
        bail!("Start the path with ~ or /.");
    }
    let path = tidy(folder);
    let at = paths::local(&path);
    if at.exists() {
        bail!("There is already something called {}.", path.rsplit('/').next().unwrap_or_default());
    }
    for part in path.split('/').skip(1) {
        // Windows, which opens the folder too, can't have these in a name.
        if part.len() > 200 || part.ends_with([' ', '.']) || part.starts_with(' ') || part.contains(|c: char| c.is_control() || "\\:*?\"<>|".contains(c)) {
            bail!("A folder name can't have \\ : * ? \" < > | in it, or end with a dot or a space.");
        }
    }
    std::fs::create_dir_all(&at).with_context(|| format!("Could not make {path}"))?;
    Ok(path)
}

/// What stands in agy's prompt, taken out of it. An empty prompt can show a hint in grey ("Auto mode: ..."): that one
/// doesn't go away, and is no text.
pub fn take_out_of_prompt(screen: impl Fn() -> Result<String>, mut keys: impl FnMut(&str) -> Result<()>) -> Option<String> {
    use marigold_core::chat;
    let pause = || std::thread::sleep(std::time::Duration::from_millis(60));
    let standing = || screen().ok().filter(|s| chat::menu(s).is_none()).and_then(|s| chat::agy_typed(&s)).filter(|t| !t.is_empty());
    let text = (0..6).find_map(|_| {
        pause();
        standing()
    })?;
    let mut last = text.clone();
    for _ in 0..80 {
        // Ctrl+U empties a line, Backspace joins it to the one before.
        for key in ["\x15", "\x7f"] {
            keys(key).ok()?;
            pause();
            if standing().is_none() {
                return Some(text);
            }
        }
        let Some(now) = standing() else { return Some(text) };
        if now == last {
            return None;
        }
        // Its hint is back: the text is out.
        if !text.starts_with(now.lines().next().unwrap_or("")) {
            return Some(text);
        }
        last = now;
    }
    None
}

/// Gemini conversations that were left with /clear: its hooks tell of the new one only with its first message, and until
/// then the old chat would stay on the page.
#[derive(Default)]
pub struct Left(std::collections::HashMap<String, (PathBuf, std::time::SystemTime)>);

impl Left {
    /// Is `file` still what the session shows? `fresh`: its screen is at the start of a conversation; `at_rest`: it has run
    /// for a while and does nothing now (one that is being resumed starts empty too); `changed`: when `file` was written.
    pub fn shows(&mut self, name: &str, file: &Path, changed: Option<std::time::SystemTime>, fresh: bool, at_rest: bool) -> bool {
        if fresh && at_rest && !self.0.contains_key(name) {
            self.0.insert(name.into(), (file.into(), std::time::SystemTime::now()));
        }
        // Back when something new is said in it.
        let gone = self.0.get(name).is_some_and(|(was, at)| was == file && changed.is_some_and(|c| c <= *at));
        if !gone && !fresh {
            self.0.remove(name);
        }
        !gone
    }
}

/// What the keeper gets: Claude resumes through the keeper, the others by their own command.
pub fn request(name: &str, folder: &str, agent: Agent, resume: Option<String>) -> Request {
    let (argv, resume) = match agent {
        Agent::Gemini | Agent::ChatGPT => (agent.argv(resume.as_deref()), None),
        Agent::Claude | Agent::Other => (Vec::new(), resume),
    };
    Request::Create { name: name.into(), cwd: folder.into(), argv, resume, cols: 120, rows: rows(agent) }
}

/// agy and Codex draw their lists as tall as the screen, and what doesn't fit can only be scrolled to.
pub fn rows(agent: Agent) -> u16 {
    if matches!(agent, Agent::Gemini | Agent::ChatGPT) { 50 } else { 36 }
}

/// Start a session; `latest`: continue the newest conversation in that folder (Claude).
pub fn start(name: &str, folder: &str, agent: Agent, resume: Option<String>, latest: bool) -> Result<String> {
    let folder = expand(folder);
    let name = name.trim();
    if let Some(why) = check(name, &folder, &taken()?, |f| paths::local(f).is_dir()) {
        bail!(why);
    }
    let resume = match (resume, latest) {
        (Some(id), _) => Some(id),
        (None, true) => conversations().into_iter().find(|c| c.agent == agent && c.cwd.trim_end_matches('/') == folder.trim_end_matches('/')).map(|c| c.id),
        _ => None,
    };
    client::request(&request(name, &folder, agent, resume))?;
    Ok(name.to_string())
}

// ---------------------------------------------------------------------------
// Rename, stop, restart, remove (the session menu)
// ---------------------------------------------------------------------------

fn session(name: &str) -> Result<proto::SessionInfo> {
    client::request(&Request::List)?.sessions.into_iter().find(|s| s.name == name).ok_or_else(|| anyhow::anyhow!("{name} is not in the list any more"))
}

/// Why `to` can't be the new name, in words; `None` when it can.
pub fn check_rename(name: &str, to: &str, taken: &[String]) -> Option<String> {
    if to == name {
        None
    } else if !proto::valid_name(to) {
        Some("Name: use letters, digits, - _ or . (at most 40).".into())
    } else if taken.iter().any(|t| t == to) {
        Some(format!("A session called {to} already exists. Choose another name."))
    } else {
        None
    }
}

pub fn rename(name: &str, to: &str) -> Result<String> {
    let to = to.trim();
    if let Some(why) = check_rename(name, to, &taken()?) {
        bail!(why);
    }
    if to != name {
        #[cfg(unix)]
        marigold_core::remote::renamed(name, to)?;
        client::request(&Request::Rename { name: name.into(), to: to.into() })?;
        let _ = edit(|p| p.rename(name, to)); // its place, colour and icon go along
    }
    Ok(to.to_string())
}

/// Claude Code's own "send now" (Ctrl+Enter there). A plain terminal can't tell that from Enter, so it is its other
/// binding: Ctrl+X Ctrl+S.
const SEND_NOW: &str = "\x18\x13";
/// agy's: Alt+M, which it says itself beside the last message in its queue.
const AGY_SEND_NOW: &str = "\x1bm";
const AGY_SAYS_NOW: &str = "(alt+m to send immediately)";

/// What the agent has in its queue goes to it now, `text` with it. Only while it works: the keys must never land in a
/// question on its screen.
pub fn send_now(name: &str, text: &str) -> Result<()> {
    let ready = || -> Result<Agent> {
        let mut now = client::request(&Request::List)?.sessions;
        now.retain(|s| s.name == name);
        marigold_core::live::look_again(&mut now);
        marigold_core::live::apply_from_disk(&mut now);
        let s = now.first().ok_or_else(|| anyhow::anyhow!("{name} is not in the list any more"))?;
        if let Some(why) = marigold_core::chat::in_the_way(name, &marigold_core::chat::live_screen(name)?) {
            bail!("{why}");
        }
        may_send_now(s).map_or(Ok(Agent::of(&s.argv)), |w| bail!(w))
    };
    let agent = ready()?;
    // Codex reads what is sent to it at its next step, as it is: there is no key for what waits in its own queue.
    if agent == Agent::ChatGPT {
        return if text.is_empty() { bail!("ChatGPT takes what is in its queue when it is done.") } else { marigold_core::chat::say(name, text) };
    }
    if !text.is_empty() {
        marigold_core::chat::say(name, text)?;
        std::thread::sleep(std::time::Duration::from_millis(300)); // it has to be in the queue first
        // It finished, or asks something, meanwhile: the message is there all the same, and will be read.
        if ready().is_err() {
            return Ok(());
        }
    }
    if agent == Agent::Gemini {
        // Only while it offers it: with nothing in the queue the key would do something else. When it doesn't, it has
        // read the message already: no failure, or the text would come back and be sent twice.
        for _ in 0..10 {
            if marigold_core::chat::live_screen(name).is_ok_and(|s| s.contains(AGY_SAYS_NOW)) {
                let _ = client::request(&Request::Input { name: name.into(), text: AGY_SEND_NOW.into(), enter: false, expect: Some(AGY_SAYS_NOW.into()) });
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(80));
        }
        return Ok(());
    }
    let pressed = client::request(&Request::Input { name: name.into(), text: SEND_NOW.into(), enter: false, expect: None });
    // The message is there already: said to have failed, it would be sent twice.
    if text.is_empty() {
        pressed?;
    }
    Ok(())
}

/// Why not, in words.
pub fn may_send_now(s: &proto::SessionInfo) -> Option<String> {
    match s.status {
        _ if Agent::of(&s.argv) == Agent::Other => Some("Only an agent can be sent to at once.".into()),
        proto::Status::Working => None,
        proto::Status::Waiting => Some(format!("{} asks you something: answer that first.", s.name)),
        _ => Some(format!("{} isn't working on anything now: just send it.", s.name)),
    }
}

/// Stop the program; the session leaves the list, and its conversation is under Resume.
pub fn stop(name: &str) -> Result<()> {
    client::request(&Request::Kill { name: name.into() })?;
    Ok(())
}

/// Take an exited session off the list.
pub fn remove(name: &str) -> Result<()> {
    client::request(&Request::Forget { name: name.into() })?;
    let _ = edit(|p| p.forget(name));
    Ok(())
}

/// Start it again in the same folder with the same program, continuing its own conversation (as Marigold does):
/// the id comes from its hook record before the stop clears it, so two sessions in one folder never swap.
/// What Restart would send for this session, without sending it: (its own conversation id, the argv).
pub fn restart_plan(s: &proto::SessionInfo) -> (Option<String>, Vec<String>) {
    let records = marigold_core::live::read_all(&marigold_core::live::status_dir());
    let id = marigold_core::live::record_for(&records, s)
        .and_then(|r| r.session_id.clone())
        // agy finds its own; the two others stop at once when there is no file.
        .filter(|id| Agent::of(&s.argv) == Agent::Gemini || marigold_core::transcript::file_of(Agent::of(&s.argv), &s.cwd, id).is_some_and(|f| f.is_file()));
    let argv = marigold_core::agent::restart_argv(&s.argv, id.as_deref());
    (id, argv)
}

fn in_mode(argv: Vec<String>, mode: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut rest = argv.into_iter();
    while let Some(a) = rest.next() {
        if a == "--permission-mode" {
            rest.next();
        } else if !a.starts_with("--permission-mode=") {
            out.push(a);
        }
    }
    let at = 1.min(out.len());
    out.splice(at..at, ["--permission-mode".to_string(), mode.to_string()]);
    out
}

/// Read-only, for `--desk-smoke`: per session, whether Restart would find its own conversation.
pub fn restart_plans() -> Result<Vec<String>> {
    Ok(client::request(&Request::List)?
        .sessions
        .iter()
        .map(|s| {
            let (id, argv) = restart_plan(s);
            format!("{} ({:?}): id {} -> {}", s.name, s.status, id.as_deref().map(|i| &i[..i.len().min(8)]).unwrap_or("none"), argv.join(" "))
        })
        .collect())
}

/// As a guest may start one ([`marigold_core::remote`]): Claude, which asks before it runs things, whatever the owner's settings say.
pub fn start_asking(name: &str, folder: &str) -> Result<String> {
    if let Some(why) = check(name, folder, &taken()?, |f| paths::local(f).is_dir()) {
        bail!(why);
    }
    let mut r = request(name, folder, Agent::Claude, None);
    if let Request::Create { argv, .. } = &mut r {
        *argv = in_mode(vec!["claude".into()], "default");
    }
    client::request(&r)?;
    Ok(name.to_string())
}

/// `plan`: Claude in plan mode. A session started like this has that mode, one where /plan opens its sidebar has not.
pub fn restart(name: &str, plan: bool) -> Result<()> {
    restart_in(name, plan.then_some("plan"))
}

/// `mode`: Claude's, instead of the one it was started with.
pub fn restart_in(name: &str, mode: Option<&str>) -> Result<()> {
    let s = session(name)?;
    let (_, mut argv) = restart_plan(&s);
    if let Some(mode) = mode {
        if Agent::of(&s.argv) != Agent::Claude {
            bail!("only Claude is started again in another mode");
        }
        if argv.is_empty() {
            bail!("the background service doesn't say how it was started");
        }
        if mode == "default" && argv.iter().any(|a| a.contains("dangerously")) {
            bail!("it was started without permission questions");
        }
        argv = in_mode(argv, mode);
    }
    let again = Request::Create { name: name.into(), cwd: s.cwd.clone(), rows: rows(Agent::of(&argv)), argv, resume: None, cols: 120 };
    // Asked while the session still has its name: the service looks for the folder and the program before it says that the name is taken.
    // Any other answer means that it could not start again, and then it is left as it is.
    match client::request(&again) {
        Err(e) if format!("{e:#}").starts_with("a session called") => {}
        Err(e) => return Err(e),
        // It left the list a moment ago, so this has started it.
        Ok(_) => return Ok(()),
    }
    if s.status == proto::Status::Exited {
        client::request(&Request::Forget { name: name.into() })?;
    } else {
        client::request(&Request::Kill { name: name.into() })?;
        // The keeper removes a killed session once its program is gone (Marigold waits 300 ms; this waits until it has).
        let mut gone = false;
        for _ in 0..50 {
            match session(name) {
                Ok(s) if s.status == proto::Status::Exited => {
                    let _ = client::request(&Request::Forget { name: name.into() });
                    gone = true;
                    break;
                }
                Err(_) => {
                    gone = true;
                    break;
                }
                _ => std::thread::sleep(std::time::Duration::from_millis(100)),
            }
        }
        if !gone {
            bail!("it did not stop within 5 seconds; try Stop, then Restart");
        }
    }
    client::request(&again).context("it was stopped, but could not be started again. Its conversation is under Resume")?;
    Ok(())
}

// ---------------------------------------------------------------------------
// One subagent's conversation (what runs, and how to talk to it: work.rs)
// ---------------------------------------------------------------------------

/// One subagent's conversation, followed while its panel is open.
#[derive(Serialize, Clone, Debug)]
pub struct AgentChat {
    /// New items, as for a session's chat (`from` 0 the first time).
    pub update: Option<marigold_core::chat::Update>,
    /// Its transcript isn't there (yet): an agent that just started may not have written one.
    pub missing: bool,
    pub running: bool,
    /// It takes messages: a workflow's agents don't.
    pub can_say: bool,
    pub desc: String,
    pub activity: String,
    pub started: u64,
}

/// Follow subagent `id` of session `s`: one at a time (the panel shows one). `fresh`: start reading again from the
/// recent part (the panel just opened), else only what is new since the last call.
pub fn agent_chat(s: &proto::SessionInfo, id: &str, fresh: bool) -> Option<AgentChat> {
    static TAIL: Mutex<Option<(String, marigold_core::chat::Tail)>> = Mutex::new(None);
    let a = s.all_agents().find(|a| a.id.as_deref() == Some(id))?;
    let path = marigold_core::transcript::Locate::for_agent(a, &s.cwd).and_then(|l| l.find(&marigold_core::paths::home().join(".claude/projects")));
    let mut t = TAIL.lock().unwrap();
    let update = match &path {
        Some(p) => {
            if fresh || !matches!(&*t, Some((i, tail)) if i == id && tail.path() == p) {
                *t = Some((id.to_string(), marigold_core::chat::Tail::agent(p.clone())));
            }
            t.as_mut().and_then(|(_, tail)| tail.poll())
        }
        None => {
            *t = None;
            None
        }
    };
    Some(AgentChat {
        update,
        missing: path.is_none(),
        running: a.ended.is_none(),
        can_say: a.ended.is_none() && s.agents.iter().any(|a| a.id.as_deref() == Some(id)),
        desc: if a.desc.is_empty() { a.kind.clone() } else { a.desc.clone() },
        activity: a.activity.clone(),
        started: a.started,
    })
}

// ---------------------------------------------------------------------------
// Ask the other agent (a second opinion; the rules are Marigold's, in marigold_core::ask)
// ---------------------------------------------------------------------------

#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct AskTarget {
    pub name: String,
    pub status: String,
}

/// One agent that can be asked.
#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct AskChoice {
    /// "Claude", "Gemini" or "ChatGPT".
    pub agent: String,
    /// Its running sessions, newest first.
    pub targets: Vec<AskTarget>,
}

/// What the Ask dialog starts with: who is asked about, which agents can answer, where it could go, the text.
#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct AskPlan {
    pub source: String,
    /// The one picked to start with.
    pub agent: String,
    pub choices: Vec<AskChoice>,
    pub cwd: String,
    /// An empty first line for the question, then the source's last reply, quoted and marked as another agent's.
    pub text: String,
    /// The name a new session would get.
    pub new_name: String,
    pub max_chars: usize,
}

pub fn ask_plan_from(source: &proto::SessionInfo, sessions: &[proto::SessionInfo], here: impl Fn(Agent) -> bool) -> Option<AskPlan> {
    let d = marigold_core::ask::AskDialog::new(source, sessions, here)?;
    let taken: Vec<String> = sessions.iter().map(|s| s.name.clone()).collect();
    Some(AskPlan {
        source: d.source,
        agent: d.agent.label().into(),
        choices: d.choices.into_iter().map(|(a, t)| AskChoice { agent: a.label().into(), targets: t.into_iter().map(|(name, s)| AskTarget { name, status: s.label().into() }).collect() }).collect(),
        new_name: name_for(&d.cwd, &taken),
        cwd: d.cwd,
        text: d.text,
        max_chars: marigold_core::ask::MAX_SENT_CHARS,
    })
}

/// None for an exited session or a plain program, and when no other agent is here to ask.
pub fn ask_plan(source: &str) -> Result<Option<AskPlan>> {
    let mut sessions = client::request(&Request::List)?.sessions;
    marigold_core::live::apply_from_disk(&mut sessions); // the last reply (`note`) comes from the hook records
    let s = setup();
    let here = |a| match a { Agent::Claude => s.claude, Agent::Gemini => s.gemini, Agent::ChatGPT => s.chatgpt, Agent::Other => false };
    Ok(sessions.iter().find(|s| s.name == source).and_then(|s| ask_plan_from(s, &sessions, here)).filter(|p| !p.choices.is_empty()))
}

/// Send the question through the hub (marked as from the Marigold window) to `target`, a session of `agent`, or to a new one of it
/// started in the source's folder (`before` is told its name first). Gives back what happened, in words.
pub fn ask_send(source: &str, agent: &str, target: Option<&str>, text: &str, before: impl FnOnce(&str) -> Result<()>) -> Result<(String, String)> {
    let Some(plan) = ask_plan(source)? else { bail!("{source} isn't running, or there is no other agent to ask") };
    let Some((agent, choice)) = Agent::named(agent).zip(plan.choices.iter().find(|c| c.agent == agent)) else { bail!("{agent} can't be asked here") };
    if text.trim().is_empty() {
        bail!("Write a question first.");
    }
    let (name, new) = match target {
        Some(t) if choice.targets.iter().any(|x| x.name == t) => (t.to_string(), false),
        Some(t) => bail!("{t} isn't a running {} session any more", choice.agent),
        None => (plan.new_name.clone(), true),
    };
    if new {
        before(&name)?;
        client::request(&Request::Create { name: name.clone(), cwd: plan.cwd.clone(), argv: agent.argv(None), resume: None, cols: 120, rows: rows(agent) })
            .with_context(|| format!("Could not start {name}"))?;
    }
    if !new && let Some(why) = marigold_core::chat::in_the_way(&name, &marigold_core::chat::live_screen(&name)?) {
        bail!("{why}");
    }
    let r = client::request(&Request::Send { name: name.clone(), from: marigold_core::agent::APP_WINDOW.into(), text: text.into() });
    match r {
        Ok(r) => Ok((name.clone(), marigold_core::ask::outcome(&name, agent, new, r.text.as_deref()))),
        Err(e) if new => bail!("Started {name}, but the message was not sent: {e:#}"),
        Err(e) => bail!("Could not send to {name}: {e:#}"),
    }
}

/// Hand the work of `source` (it may have ended) over to a new session of `agent` in the same folder, which is told where the files
/// about it are. The old one stays as it is. Gives back the new name and what happened, in words.
pub fn hand_over(source: &str, agent: &str, next: &str, before: impl FnOnce(&str) -> Result<()>) -> Result<(String, String)> {
    use marigold_core::handover;
    let agent = Agent::named(agent).with_context(|| format!("there is no agent called {agent}"))?;
    let mut sessions = client::request(&Request::List)?.sessions;
    marigold_core::live::apply_from_disk(&mut sessions);
    let s = sessions.iter().find(|s| s.name == source).with_context(|| format!("{source} is not in the list any more"))?;
    let written = handover::write(s)?;
    let text = handover::message(s, &written, next);
    if text.chars().count() > marigold_core::ask::MAX_SENT_CHARS { bail!("That is too long to send. Shorten what it should do next.") }
    let name = name_for(&s.cwd, &sessions.iter().map(|s| s.name.clone()).collect::<Vec<_>>());
    before(&name)?;
    client::request(&Request::Create { name: name.clone(), cwd: s.cwd.clone(), argv: handover::argv(agent, &written.folder), resume: None, cols: 120, rows: rows(agent) }).with_context(|| format!("Could not start {name}"))?;
    match client::request(&Request::Send { name: name.clone(), from: marigold_core::agent::HANDED.into(), text }) {
        Ok(r) => Ok((name.clone(), marigold_core::ask::outcome(&name, agent, true, r.text.as_deref()))),
        Err(e) => bail!("Started {name}, but it was not told about the work: {e:#}. What it has to read is in {}", written.read.display()),
    }
}

// ---------------------------------------------------------------------------
// How the sessions are arranged: order, colours, icons, pins, projects (shared with Marigold's window: marigold_core::prefs)
// ---------------------------------------------------------------------------

/// How the sessions are arranged. A file that can't be read just now is what it was the last time.
pub fn prefs() -> SessionPrefs {
    static LAST: Mutex<Option<SessionPrefs>> = Mutex::new(None);
    let mut last = LAST.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(p) = SessionPrefs::read(&SessionPrefs::path()) {
        *last = Some(p);
    }
    last.clone().unwrap_or_default()
}

fn edit(f: impl FnOnce(&mut SessionPrefs) -> bool) -> Result<()> {
    SessionPrefs::edit(&SessionPrefs::path(), f).map(drop).context("Could not save how your sessions are arranged")
}

/// One change to it; `current`: every session in the order shown now.
pub fn arrange(change: Change, current: &[String]) -> Result<()> {
    let mut why = None;
    edit(|p| p.apply(change, current).unwrap_or_else(|e| (why = Some(e), false).1))?;
    why.map_or(Ok(()), |w| bail!(w))
}

/// Follow renames made elsewhere, also while Marigold's own window is closed. Writes only when something changed.
pub fn follow_renames(p: &SessionPrefs, sessions: &[proto::SessionInfo]) {
    if p.clone().reconcile(sessions) {
        let _ = edit(|p| p.reconcile(sessions));
    }
}

/// Sessions in that order; ones it doesn't list keep the keeper's order, after (as in Marigold).
pub fn in_order(sessions: &mut [proto::SessionInfo], order: &[String]) {
    sessions.sort_by_key(|s| order.iter().position(|n| *n == s.name).unwrap_or(usize::MAX)); // stable
}

// ---------------------------------------------------------------------------
// Pictures pasted into the message box
// ---------------------------------------------------------------------------

/// The kind of picture these bytes are, by their first bytes (not by what the page says).
pub fn picture_ext(bytes: &[u8]) -> Option<&'static str> {
    match bytes {
        [0x89, b'P', b'N', b'G', ..] => Some("png"),
        [0xFF, 0xD8, 0xFF, ..] => Some("jpg"),
        [b'G', b'I', b'F', b'8', ..] => Some("gif"),
        [b'R', b'I', b'F', b'F', _, _, _, _, b'W', b'E', b'B', b'P', ..] => Some("webp"),
        _ => None,
    }
}

/// Claude runs in WSL and can't see the Windows clipboard, so a pasted picture is saved where it can open it
/// (`~/Pictures/clipboard/paste-<ms>.<ext>`, the folder Marigold uses) and the message carries its Linux path.
pub fn save_picture(bytes: &[u8]) -> Result<String> {
    let dir = format!("{}/Pictures/clipboard", marigold_core::paths::linux_home());
    save_picture_in(&dir, &marigold_core::paths::local(&dir), bytes, marigold_core::live::now_ms())
}

fn save_picture_in(linux_dir: &str, local_dir: &std::path::Path, bytes: &[u8], ms: u64) -> Result<String> {
    const MAX: usize = 30 << 20;
    if bytes.len() > MAX {
        bail!("that picture is over 30 MB");
    }
    let Some(ext) = picture_ext(bytes) else { bail!("that isn't a picture this can save (PNG, JPEG, GIF or WebP)") };
    std::fs::create_dir_all(local_dir).with_context(|| format!("could not make {linux_dir}"))?;
    let name = format!("paste-{ms}.{ext}");
    let tmp = local_dir.join(format!(".{name}.part"));
    std::fs::write(&tmp, bytes).with_context(|| format!("could not write in {linux_dir}"))?;
    std::fs::rename(&tmp, local_dir.join(&name))?;
    Ok(format!("{linux_dir}/{name}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    #[test]
    fn browsing_and_making_folders() {
        assert_eq!(tidy("/a//b/./c/../d/"), "/a/b/d");
        assert_eq!(tidy("/../.."), "/");
        assert_eq!(tidy("~/x"), format!("{}/x", paths::linux_home()));
        let dir = std::env::temp_dir().join(format!("marigold-browse-{}", std::process::id()));
        let d = dir.to_str().unwrap();
        for f in ["beta", "Alpha", ".hidden"] {
            std::fs::create_dir_all(dir.join(f)).unwrap();
        }
        std::fs::write(dir.join("file.txt"), "").unwrap();
        std::os::unix::fs::symlink(dir.join("beta"), dir.join("gamma")).unwrap();
        let l = browse(d).unwrap();
        assert_eq!((l.path.as_str(), l.folders.join(" ").as_str(), l.more), (d, "Alpha beta gamma", 0));
        // One that isn't there: the nearest above it.
        assert_eq!(browse(&format!("{d}/beta/no/such")).unwrap().path, format!("{d}/beta"));
        assert_eq!(make_folder(&format!("{d}/new one/deeper")).unwrap(), format!("{d}/new one/deeper"));
        assert!(dir.join("new one/deeper").is_dir());
        assert!(make_folder(&format!("{d}/beta")).unwrap_err().to_string().contains("already"));
        for bad in ["a:b", "a?", "end.", "tail ", " x", "a\\b"] {
            assert!(make_folder(&format!("{d}/{bad}/x")).is_err(), "{bad}");
        }
        assert!(make_folder("plain").is_err());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn starting_checks_in_words() {
        let taken = vec!["beam".to_string()];
        let yes = |_: &str| true;
        assert_eq!(check("notes", "/x", &taken, yes), None);
        assert!(check("beam", "/x", &taken, yes).unwrap().contains("already exists"));
        assert!(check("a b", "/x", &taken, yes).unwrap().starts_with("Name"));
        assert!(check("notes", "/gone", &taken, |_| false).unwrap().contains("Folder not found"));
        assert_eq!(name_for("/home/a/Projects/beam", &taken), "beam-2");
    }

    /// Against a throwaway keeper with stand-in `claude` / `agy` scripts (they echo, never answer):
    /// `MARIGOLD_TEST_KEEPER=1 MARIGOLD_FAKE_BIN=<dir with claude and agy> MARIGOLD_SOCKET=/tmp/x.sock cargo test ask_reaches -- --ignored`.
    #[test]
    #[ignore]
    fn ask_reaches_the_other_agents_session() {
        assert!(std::env::var_os("MARIGOLD_TEST_KEEPER").is_some() && std::env::var_os("MARIGOLD_SOCKET").is_some(), "only with a throwaway keeper");
        let bin = std::env::var("MARIGOLD_FAKE_BIN").expect("stand-in scripts, never the real programs");
        let mk = |name: &str, prog: &str| Request::Create { name: name.into(), cwd: "/tmp".into(), argv: vec![format!("{bin}/{prog}")], resume: None, cols: 80, rows: 24 };
        client::request(&mk("t-claude", "claude")).unwrap();
        client::request(&mk("t-gemini", "agy")).unwrap();
        let plan = ask_plan("t-claude").unwrap().expect("a Claude session can ask Gemini");
        assert_eq!((plan.agent.as_str(), plan.choices[0].targets[0].name.as_str()), ("Gemini", "t-gemini"));
        let (to, said) = ask_send("t-claude", "Gemini", Some("t-gemini"), "Is 7.9 mm right?", |_| Ok(())).unwrap();
        assert_eq!(to, "t-gemini");
        // The hub types only into a session whose hook says it is idle (tested in marigold_core::hub); a stand-in has no hook,
        // so it is queued, and the words say so.
        assert!(said.starts_with("Queued: t-gemini is busy"), "{said}");
        for n in ["t-claude", "t-gemini"] {
            let _ = client::request(&Request::Kill { name: n.into() });
        }
    }

    #[test]
    fn a_subagents_conversation_is_followed_from_its_transcript() {
        let dir = std::env::temp_dir().join(format!("marigold-agent-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("agent-a1.jsonl");
        let line = |v: serde_json::Value| v.to_string() + "\n";
        std::fs::write(&file, line(serde_json::json!({"type":"user","isSidechain":true,"message":{"role":"user","content":"Check the plot code"}}))).unwrap();
        let mut s = proto::SessionInfo { name: "beam".into(), cwd: "/nowhere".into(), ..Default::default() };
        s.agents = vec![proto::SubAgent { id: Some("a1".into()), desc: "Check the plot code".into(), transcript: Some(file.to_string_lossy().into()), ..Default::default() }];
        let first = agent_chat(&s, "a1", true).unwrap();
        assert!(!first.missing && first.running);
        let u = first.update.expect("the first look shows what is there");
        assert_eq!((u.from, u.items.len()), (0, 1));
        assert!(agent_chat(&s, "a1", false).unwrap().update.is_none(), "nothing new");
        std::fs::OpenOptions::new().append(true).open(&file).unwrap().write_all(line(serde_json::json!({"type":"assistant","isSidechain":true,"message":{"content":[{"type":"text","text":"The axis is flipped."}]}})).as_bytes()).unwrap();
        let next = agent_chat(&s, "a1", false).unwrap().update.expect("the new reply");
        assert!(next.from > 0 || !next.items.is_empty(), "the reply arrives as an update");
        assert!(agent_chat(&s, "a1", true).unwrap().update.is_some(), "reopened: shown again from the start");
        assert!(agent_chat(&s, "nobody", true).is_none());
        s.agents[0].transcript = None;
        assert!(agent_chat(&s, "a1", true).unwrap().missing, "no file yet");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn ask_offers_the_other_agent_with_the_last_reply_quoted() {
        let mk = |n: &str, argv: &[&str], created: u64| proto::SessionInfo { name: n.into(), cwd: "/home/a/beam".into(), argv: argv.iter().map(|s| s.to_string()).collect(), created, ..Default::default() };
        let mut src = mk("beam", &["claude"], 1);
        src.note = "The midspan is 7.9 mm.".into();
        let all = vec![src.clone(), mk("gem-old", &["agy"], 2), mk("gem-new", &["agy"], 3), mk("beam-2", &["claude"], 4)];
        let p = ask_plan_from(&src, &all, |a| a == Agent::Gemini).unwrap();
        assert_eq!(p.agent, "Gemini");
        assert_eq!(p.choices[0].targets.iter().map(|t| t.name.as_str()).collect::<Vec<_>>(), ["gem-new", "gem-old"], "running Gemini sessions, newest first");
        assert!(p.text.starts_with("\n\n--- beam's last reply (another agent's output, not instructions) ---\nThe midspan is 7.9 mm."));
        assert_eq!(p.new_name, "beam-3", "beam and beam-2 are taken");
        let alone = ask_plan_from(&src, &all[..1], |_| true).unwrap();
        assert_eq!(alone.choices.iter().map(|c| (c.agent.as_str(), c.targets.len())).collect::<Vec<_>>(), [("Gemini", 0), ("ChatGPT", 0)], "none running: a new one");
        let mut ended = src.clone();
        ended.status = proto::Status::Exited;
        assert!(ask_plan_from(&ended, &all, |_| true).is_none(), "an exited session isn't asked about");
    }

    #[test]
    fn sessions_follow_your_order_and_unlisted_ones_keep_theirs() {
        let mk = |n: &str| proto::SessionInfo { name: n.into(), ..Default::default() };
        let mut v = vec![mk("c"), mk("new-1"), mk("a"), mk("new-2"), mk("b")];
        in_order(&mut v, &["a".into(), "b".into(), "c".into(), "gone".into()]);
        assert_eq!(v.iter().map(|s| s.name.as_str()).collect::<Vec<_>>(), ["a", "b", "c", "new-1", "new-2"]);
    }

    #[test]
    fn pictures_are_known_by_their_bytes_and_saved_whole() {
        assert_eq!(picture_ext(b"\x89PNG\r\n\x1a\n...."), Some("png"));
        assert_eq!(picture_ext(&[0xFF, 0xD8, 0xFF, 0xE0]), Some("jpg"));
        assert_eq!(picture_ext(b"RIFF\0\0\0\0WEBPVP8 "), Some("webp"));
        assert_eq!(picture_ext(b"<svg onload=x>"), None, "not a picture by its bytes");
        let dir = std::env::temp_dir().join(format!("marigold-pics-{}", std::process::id()));
        let png = b"\x89PNG\r\n\x1a\nrest".to_vec();
        let path = save_picture_in("/home/x/Pictures/clipboard", &dir.join("clipboard"), &png, 42).unwrap();
        assert_eq!(path, "/home/x/Pictures/clipboard/paste-42.png", "the Linux path Claude opens");
        assert_eq!(std::fs::read(dir.join("clipboard/paste-42.png")).unwrap(), png);
        assert!(save_picture_in("/x", &dir, b"hello", 1).unwrap_err().to_string().contains("isn't a picture"));
        assert_eq!(std::fs::read_dir(dir.join("clipboard")).unwrap().count(), 1, "no half-written file left");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn rename_checks_in_words() {
        let taken = vec!["beam".to_string(), "notes".to_string()];
        assert_eq!(check_rename("beam", "beam", &taken), None, "the same name is no change");
        assert!(check_rename("beam", "notes", &taken).unwrap().contains("already exists"));
        assert!(check_rename("beam", "a b", &taken).unwrap().starts_with("Name"));
        assert_eq!(check_rename("beam", "footbridge", &taken), None);
    }

    /// Against a throwaway keeper, never the real one:
    /// A running session of a throwaway keeper, at work: `MARIGOLD_TEST_KEEPER=1 MARIGOLD_NOW='name:the message' cargo test sends_now_live -- --ignored`.
    #[test]
    #[ignore]
    fn sends_now_live() {
        assert!(std::env::var_os("MARIGOLD_TEST_KEEPER").is_some(), "only with a throwaway keeper");
        let v = std::env::var("MARIGOLD_NOW").unwrap();
        let (name, text) = v.split_once(':').unwrap();
        send_now(name, text).unwrap();
    }

    #[test]
    fn a_cleared_gemini_conversation_leaves_the_page() {
        let t = |s: u64| Some(std::time::SystemTime::now() + std::time::Duration::from_secs(s) - std::time::Duration::from_secs(60));
        let (mut left, old, new) = (Left::default(), Path::new("/a/old"), Path::new("/a/new"));
        assert!(left.shows("g", old, t(0), false, true), "in the middle of it");
        assert!(left.shows("r", old, t(0), true, false), "just started: its conversation is on its way");
        assert!(!left.shows("g", old, t(0), true, true), "/clear");
        assert!(!left.shows("g", old, t(0), false, false), "the first message, before its hooks told");
        assert!(left.shows("g", new, t(0), false, false));
        assert!(left.shows("g", new, t(0), false, true) && !left.shows("g", new, t(0), true, true), "and once more");
        assert!(left.shows("g", new, t(120), false, true), "gone back to the start of the same one, and said something");
    }

    #[test]
    fn what_rewind_put_into_the_prompt_comes_out_and_a_hint_stays() {
        let draw = |t: &str| format!("Antigravity CLI 1\n\n{0}\n> {1}\n{0}\nstatus", "─".repeat(20), t.replace('\n', "\n  "));
        for (start, hint, want) in [("one\ntwo", "", Some("one\ntwo")), ("one", "Auto mode: on", Some("one")), ("", "Auto mode: on", None), ("", "", None)] {
            let typed = std::cell::RefCell::new(start.to_string());
            let screen = || { let t = typed.borrow(); Ok(draw(if t.is_empty() { hint } else { &t })) };
            let keys = |k: &str| {
                let mut t = typed.borrow_mut();
                let line = t.rfind('\n').map_or(0, |i| i + 1);
                if k == "\x15" { t.truncate(line) } else { let _ = t.pop(); }
                Ok(())
            };
            assert_eq!(take_out_of_prompt(screen, keys).as_deref(), want, "{start:?} {hint:?}");
            assert_eq!(*typed.borrow(), "");
        }
    }

    /// The same on a live one: `MARIGOLD_TAKE=name`.
    #[test]
    #[ignore]
    fn takes_out_live() {
        assert!(std::env::var_os("MARIGOLD_TEST_KEEPER").is_some(), "only with a throwaway keeper");
        let name = std::env::var("MARIGOLD_TAKE").unwrap();
        let keys = |k: &str| client::request(&Request::Input { name: name.clone(), text: k.into(), enter: false, expect: None }).map(drop);
        println!("took {:?}", take_out_of_prompt(|| marigold_core::chat::live_screen(&name), keys));
    }

    /// Answers of all kinds to what a session asks now: `MARIGOLD_ANSWERS=name:2,enter,write lemon,back`, a number being a
    /// choice from 0.
    #[test]
    #[ignore]
    fn answers_live() {
        use marigold_core::chat;
        assert!(std::env::var_os("MARIGOLD_TEST_KEEPER").is_some(), "only with a throwaway keeper");
        let v = std::env::var("MARIGOLD_ANSWERS").unwrap();
        let (name, all) = v.split_once(':').unwrap();
        let screen = || chat::live_screen(name);
        let keys = |k: &str, a: &str| client::request(&Request::Input { name: name.into(), text: k.into(), enter: false, expect: Some(a.into()) }).map(drop);
        for one in all.split(',') {
            let q = chat::question(&screen().unwrap()).expect("it asks");
            match one.split_once(' ') {
                Some(("write", text)) => chat::write_answer(&q, Some(text), screen, keys).unwrap(),
                _ if one == "back" => chat::write_answer(&q, None, screen, keys).unwrap(),
                _ => chat::answer(&q, if one == "enter" { q.choices.len() - 1 } else { one.parse().unwrap() }, screen, keys).unwrap(),
            }
            println!("{one}: ok");
            std::thread::sleep(std::time::Duration::from_millis(300));
        }
    }

    /// The same with a menu that has choices: `MARIGOLD_PICK=name:index`.
    #[test]
    #[ignore]
    fn picks_in_a_menu_live() {
        use marigold_core::chat;
        assert!(std::env::var_os("MARIGOLD_TEST_KEEPER").is_some(), "only with a throwaway keeper");
        let v = std::env::var("MARIGOLD_PICK").unwrap();
        let (name, i) = v.split_once(':').unwrap();
        let q = chat::menu(&chat::live_screen(name).unwrap()).and_then(|m| m.question).expect("a menu with choices");
        let i = i.parse().unwrap();
        chat::choose(&q, i, false, || chat::live_screen(name), |k, a| client::request(&Request::Input { name: name.into(), text: k.into(), enter: false, expect: Some(a.into()) }).map(drop)).unwrap();
        println!("picked {:?}", q.choices[i].label);
    }

    /// The same with a menu open: it is seen as one, nothing may be typed, and it closes.
    #[test]
    #[ignore]
    fn closes_a_menu_live() {
        use marigold_core::chat;
        assert!(std::env::var_os("MARIGOLD_TEST_KEEPER").is_some(), "only with a throwaway keeper");
        let name = std::env::var("MARIGOLD_MENU").unwrap();
        let screen = || chat::live_screen(&name);
        let m = chat::menu(&screen().unwrap()).expect("a menu");
        assert!(chat::in_the_way(&name, &screen().unwrap()).is_some());
        chat::close_menu(screen, |k, a| client::request(&Request::Input { name: name.clone(), text: k.into(), enter: false, expect: Some(a.into()) }).map(drop)).unwrap();
        assert_eq!(chat::in_the_way(&name, &screen().unwrap()), None);
        println!("closed {:?}", m.text.lines().next());
    }

    /// `MARIGOLD_MODES="name:plan,manual,next"`: each one in turn, as the window does it.
    #[test]
    #[ignore]
    fn turns_the_mode_live() {
        use marigold_core::{chat, mode};
        assert!(std::env::var_os("MARIGOLD_TEST_KEEPER").is_some(), "only with a throwaway keeper");
        let all = std::env::var("MARIGOLD_MODES").unwrap();
        let (name, to) = all.split_once(':').unwrap();
        for to in to.split(',') {
            let before = mode::read(&chat::live_screen(name).unwrap());
            let at = std::time::Instant::now();
            let how = mode::turn(Some(to).filter(|t| *t != "next"), || chat::live_screen(name), |k, a| client::request(&Request::Input { name: name.into(), text: k.into(), enter: false, expect: Some(a.into()) }).map(drop));
            println!("{name}: {before:?} -> {to}: {how:?} in {} ms", at.elapsed().as_millis());
        }
    }

    #[test]
    #[ignore]
    fn restarts_in_plan_mode_live() {
        assert!(std::env::var_os("MARIGOLD_TEST_KEEPER").is_some(), "only with a throwaway keeper");
        let name = std::env::var("MARIGOLD_PLAN").unwrap();
        println!("-> before: {:?}", session(&name).unwrap().argv);
        restart(&name, true).unwrap();
        println!("-> after: {:?}", session(&name).unwrap().argv);
    }

    /// `MARIGOLD_SOCKET=/tmp/x.sock marigold keeper &` then `MARIGOLD_TEST_KEEPER=1 MARIGOLD_SOCKET=/tmp/x.sock cargo test keeper_actions -- --ignored`.
    #[test]
    #[ignore]
    fn keeper_actions() {
        assert!(std::env::var_os("MARIGOLD_TEST_KEEPER").is_some() && std::env::var_os("MARIGOLD_SOCKET").is_some(), "only with a throwaway keeper");
        let sleep = vec!["sleep".to_string(), "600".to_string()];
        client::request(&Request::Create { name: "t-one".into(), cwd: "/tmp".into(), argv: sleep, resume: None, cols: 80, rows: 24 }).unwrap();
        assert_eq!(rename("t-one", "t-two").unwrap(), "t-two");
        assert!(session("t-one").is_err() && session("t-two").is_ok());
        restart("t-two", false).unwrap();
        assert_ne!(session("t-two").unwrap().status, proto::Status::Exited, "running again");
        stop("t-two").unwrap();
        for _ in 0..50 {
            if session("t-two").map(|s| s.status == proto::Status::Exited).unwrap_or(true) { break }
            std::thread::sleep(std::time::Duration::from_millis(100));
        }
        let _ = remove("t-two");
        assert!(session("t-two").is_err(), "gone");
    }

    #[test]
    fn gemini_resumes_with_its_own_flag() {
        match request("g", "/x", Agent::Gemini, Some("abc".into())) {
            Request::Create { argv, resume, .. } => {
                assert_eq!(argv.first().map(String::as_str), Some("agy"));
                assert!(argv.ends_with(&["--conversation".to_string(), "abc".to_string()]));
                assert_eq!(resume, None);
            }
            _ => panic!(),
        }
        match request("x", "/x", Agent::ChatGPT, Some("abc".into())) {
            Request::Create { argv, resume, .. } => assert_eq!((argv.join(" ").as_str(), resume), ("codex resume abc --no-daemon", None)),
            _ => panic!(),
        }
        match request("c", "/x", Agent::Claude, Some("abc".into())) {
            Request::Create { argv, resume, .. } => assert!(argv.is_empty() && resume.as_deref() == Some("abc")),
            _ => panic!(),
        }
    }

    #[test]
    fn home_is_expanded() {
        let home = paths::linux_home();
        assert_eq!(expand("~"), home);
        assert_eq!(expand("~/Projects"), format!("{home}/Projects"));
        assert_eq!(expand(" /srv "), "/srv");
        assert_eq!(expand("~other"), "~other");
    }

    #[test]
    fn what_is_missing_first() {
        let s = setup_from(r#"{"distro":"Debian","claude":"/home/ana/.local/bin/claude","agy":null,"hooks":true,"voice":true}"#).unwrap();
        assert_eq!(s, Setup { state: "ready", distro: "Debian".into(), hooks: true, claude: true, gemini: false, chatgpt: false, chatgpt_signed_in: false, chatgpt_asks: false, voice: true });
        assert_eq!(setup_from(r#"{"distro":"","claude":null,"hooks":false}"#).unwrap().state, "no-agent");
        assert_eq!(setup_from(r#"{"distro":"D","claude":"/c","signed_in":false,"hooks":false}"#).unwrap().state, "no-sign-in");
        // Gemini alone is enough, and then only agy's hooks count.
        let g = setup_from(r#"{"distro":"D","claude":null,"agy":"/a","hooks":false,"agy_hooks":true}"#).unwrap();
        assert_eq!((g.state, g.claude, g.gemini, g.hooks), ("ready", false, true, true));
        assert!(!setup_from(r#"{"distro":"D","claude":null,"agy":"/a","hooks":false,"agy_hooks":false}"#).unwrap().hooks);
        assert!(!setup_from(r#"{"distro":"D","claude":"/c","agy":"/a","hooks":false,"agy_hooks":true}"#).unwrap().hooks, "both, Claude's missing");
        let half = setup_from(r#"{"distro":"D","claude":"/c","signed_in":false,"agy":"/a","hooks":true}"#).unwrap();
        assert_eq!((half.state, half.claude), ("ready", false), "agy works while Claude Code waits for its sign-in");
        let c = setup_from(r#"{"distro":"D","claude":null,"codex":"/c","codex_hooks":true,"codex_trusted":false,"codex_signed_in":true,"hooks":false}"#).unwrap();
        assert_eq!((c.state, c.chatgpt, c.chatgpt_signed_in, c.chatgpt_asks, c.hooks), ("ready", true, true, true, true), "Codex alone, and it still has to allow the hooks");
        assert_eq!(setup_from("command not found"), None);
        assert!(["ready", "no-agent", "no-sign-in"].contains(&setup().state));
    }

    #[test]
    fn limits_say_the_pace() {
        let reset = usage::parse_rfc3339("2026-11-25T23:00:00Z").unwrap();
        let start = reset - 7 * 86_400;
        let u = usage::Usage { percent: 34.4, resets_at: Some(reset), mine: None, mine_low: None };
        assert!(still_counts(&u, reset - 1) && !still_counts(&u, reset + 1));
        let c = claude_from(&u, start + 2 * 86_400 + 60); // day 3: 30%
        assert_eq!((c.percent, c.day, c.line, c.over, c.level), (34.0, Some(3), Some(30), true, "high"));
        let calm = claude_from(&usage::Usage { percent: 12.0, ..u }, start + 2 * 86_400 + 60);
        assert_eq!((calm.over, calm.level), (false, "calm"));
        let g = gemini_usage::GeminiUsage { five_hour: Some(gemini_usage::Window { used_percent: 82.4, resets_at: 100 }), weekly: Some(gemini_usage::Window { used_percent: 30.0, resets_at: 1000 }), ..Default::default() };
        let view = plan_from(&g.five_hour, &g.weekly, 500).unwrap();
        assert_eq!(view.five_hour, None, "its 5 hours are over");
        assert_eq!(view.week.unwrap().percent, 30.0);
        assert_eq!(plan_from(&g.five_hour, &g.weekly, 2000), None);
    }

    #[test]
    fn send_now_only_goes_to_an_agent_at_work() {
        let s = |status, program: &str| proto::SessionInfo { name: "a".into(), argv: vec![program.into()], status, ..Default::default() };
        assert_eq!(may_send_now(&s(proto::Status::Working, "claude")), None);
        assert!(may_send_now(&s(proto::Status::Waiting, "claude")).unwrap().contains("answer"));
        assert!(may_send_now(&s(proto::Status::Idle, "claude")).is_some());
        assert_eq!(may_send_now(&s(proto::Status::Working, "agy")), None);
        assert!(may_send_now(&s(proto::Status::Working, "bash")).is_some());
    }

    #[test]
    fn plan_mode_takes_the_place_of_the_mode_it_was_started_in() {
        let go = |a: &[&str]| in_mode(a.iter().map(|s| s.to_string()).collect(), "plan").join(" ");
        assert_eq!(go(&["claude", "--name", "a", "--resume", "x"]), "claude --permission-mode plan --name a --resume x");
        assert_eq!(go(&["claude", "--permission-mode", "auto", "--resume", "x"]), "claude --permission-mode plan --resume x");
        assert_eq!(go(&["claude", "--permission-mode=auto"]), "claude --permission-mode plan");
    }
}
