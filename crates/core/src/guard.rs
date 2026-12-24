//! What a session doesn't do in a turn that a guest began (`remote/`): the known commands for the house network, keys, publishing, and
//! everything outside its folder. The session's hook says no, in every mode. A good net and no wall: a program it runs can do all of this.
use crate::agent::Agent;
use crate::proto::{Request, SessionInfo, Status};
use serde_json::{Value, json};
use std::cell::RefCell;
use std::collections::BTreeSet;
use std::net::Ipv4Addr;
use std::path::{Component, Path, PathBuf};

/// Beside what the hooks write, which is emptied when Linux stops; with the time the program began, because a number is used again.
fn mark_path(pid: u32) -> Option<PathBuf> {
    let stat = std::fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
    let began = stat.rsplit_once(')')?.1.split_whitespace().nth(19)?;
    Some(crate::live::status_dir().join("turn").join(format!("{pid}-{began}")))
}

/// A guest wrote to the session whose program is `pid`. An error: then what they wrote must not go in.
pub fn mark(pid: u32) -> std::io::Result<()> {
    let p = mark_path(pid).ok_or(std::io::ErrorKind::NotFound)?;
    std::fs::create_dir_all(p.parent().unwrap_or(Path::new("/")))?;
    // Theirs already: which turn it is about stays there ([`turn`]).
    if guests(pid) { return Ok(()) }
    std::fs::write(p, b"guest")
}

/// Is this a turn that a guest began?
pub fn guests(pid: u32) -> bool {
    mark_path(pid).and_then(|p| std::fs::read(p).ok()).is_some_and(|b| b != b"owner")
}

/// While the owner trusts the guest like themselves, everything goes through but what is the owner's own ([`personal`]): looked up anew
/// each time ([`crate::remote::trusted`]).
#[derive(Default)]
struct More {
    /// The projects: those of the window, and where sessions run. Never a home folder, and never a private session's.
    folders: Vec<PathBuf>,
    /// Where the private ones run, wherever that is.
    hidden: Vec<PathBuf>,
    /// Where projects are kept: a new one can be made there.
    near: Vec<PathBuf>,
    /// Which sessions this is about ([`may_reach`]).
    sends: RefCell<Vec<String>>,
    /// One of them gets a message ([`may_send`]).
    writes: std::cell::Cell<bool>,
}

impl More {
    fn read(private: &BTreeSet<String>) -> Self {
        let all = crate::client::request_existing(&Request::List).map(|r| r.sessions);
        let hidden = all.as_ref().map(|all| hidden(all, private, &crate::paths::home())).unwrap_or_default();
        let folders = all.map(|all| projects(&all, crate::prefs::SessionPrefs::read(&crate::prefs::SessionPrefs::path()).unwrap_or_default().projects.into_iter().filter_map(|p| p.folder).chain(near(&crate::paths::home()).iter().flat_map(|d| below(d))), private, &crate::paths::home())).unwrap_or_default();
        More { folders, hidden, near: near(&crate::paths::home()), ..Default::default() }
    }
}

/// Where people keep their projects.
fn near(home: &Path) -> Vec<PathBuf> {
    ["Projects", "projects", "code", "dev", "repos", "src", "workspace"].iter().map(|n| home.join(n)).filter(|d| d.is_dir()).collect()
}

impl More {
    /// Is this where projects are kept, or a new one there? With a pattern in it, it is about everything from there on.
    fn new_there(&self, full: &Path) -> bool {
        let from: PathBuf = full.components().take_while(|c| !c.as_os_str().to_string_lossy().contains(['*', '?', '[', '$', '{'])).collect();
        let all = from != full;
        if self.hidden.iter().any(|h| h.starts_with(&from) || from.starts_with(h)) { return false }
        self.near.iter().any(|d| {
            let Ok(rest) = from.strip_prefix(d) else { return false };
            let Some(first) = rest.components().next() else { return true };
            !first.as_os_str().to_string_lossy().starts_with('.') && (std::fs::symlink_metadata(d.join(first)).is_err() || all && self.folders.iter().any(|f| from.starts_with(f)))
        })
    }
}

/// The folders in it. Not a link: it can lead anywhere.
fn below(d: &Path) -> Vec<String> {
    std::fs::read_dir(d).into_iter().flatten().flatten().filter(|e| e.file_type().is_ok_and(|t| t.is_dir())).filter_map(|e| e.path().into_os_string().into_string().ok()).collect()
}

fn hidden(all: &[SessionInfo], private: &BTreeSet<String>, home: &Path) -> Vec<PathBuf> {
    all.iter().filter(|s| private.contains(&s.name)).map(|s| plain(Path::new(&s.cwd))).filter(|d| !a_home(d, home)).collect()
}

fn projects(all: &[SessionInfo], named: impl Iterator<Item = String>, private: &BTreeSet<String>, home: &Path) -> Vec<PathBuf> {
    let hidden = hidden(all, private, home);
    named.chain(all.iter().filter(|s| s.status != Status::Exited && !private.contains(&s.name)).map(|s| s.cwd.clone())).map(|d| plain(Path::new(&d)))
        .filter(|d| !a_home(d, home) && !d.strip_prefix(home).unwrap_or(d).components().any(|c| c.as_os_str().to_string_lossy().starts_with('.')))
        .filter(|d| !hidden.iter().any(|h| h.starts_with(d) || d.starts_with(h))).collect()
}

/// Somebody's home folder, on either side, or something above one: no project, whatever runs there.
pub fn a_home(d: &Path, home: &Path) -> bool {
    d.components().count() < 4 || home.starts_with(d) || d.parent().and_then(|p| p.file_name()).is_some_and(|n| n == "home" || n.eq_ignore_ascii_case("users") && d.starts_with("/mnt"))
}

/// The first words of a message that a guest's turn sends to another session. They are put there by the program that sends it and go with it,
/// so there is nothing to keep, to forget or to mix up, and it is never cut off: a long message loses its end.
pub const PASSED_ON: &str = "[Sent in a guest's turn there: it is the guest's here too.]";

/// Shown when the hub's own tool is used: a session that began before an update still has the tool from before, which adds no such words.
const BY_COMMAND: &str = "Marigold: in a guest's turn, other sessions are reached by command, with Bash: marigold ls, marigold peek NAME, marigold send NAME 'the text'";

/// One that goes out later, or on its own, can no longer be told from the owner's.
const AT_ONCE: &str = "Marigold: in a guest's turn, `marigold send` is run by itself and at once: no `&`, nohup, setsid or background command. Send it again that way, one after the other.";

/// Does something in this command go on by itself? What is quoted is text, and `&&`, `2>&1` and `&>` are something else.
fn goes_on(text: &str) -> bool {
    let (mut bare, mut quote, mut escaped) = (String::new(), None, false);
    for c in text.chars() {
        if escaped { escaped = false; continue }
        match (quote, c) {
            (None | Some('"'), '\\') => escaped = true,
            (None, '\'' | '"') => quote = Some(c),
            (Some(q), c) if q == c => quote = None,
            (None, c) => bare.push(c),
            _ => {}
        }
    }
    // What a shell is given to run is a command too, quoted as it is.
    if text.split_whitespace().any(|w| ["-c", "-lc", "eval"].contains(&w)) { bare = text.into() }
    let bare = bare.replace("&&", ";").replace(">&", ">").replace("<&", "<").replace("&>", ">");
    bare.contains('&') || bare.contains("screen -") || bare.split(|c: char| !c.is_alphanumeric()).any(|w| ["nohup", "setsid", "disown", "coproc", "tmux", "batch"].contains(&w))
}

const NO: &str = "a message to that session";

/// May a guest's turn write to that session?
/// The same words for one that is private and one that isn't there.
fn goes_to(to: &str, private: &BTreeSet<String>) -> Result<(), &'static str> {
    let all = crate::client::request_existing(&Request::List).map_err(|_| NO)?.sessions;
    let s = all.iter().find(|s| s.name == to && s.status != Status::Exited && !private.contains(to)).ok_or(NO)?;
    let records = crate::live::read_all(&crate::live::status_dir());
    // Without Claude's hooks nothing would stop it there.
    let rec = crate::live::record_for(&records, s).filter(|_| Agent::of(&s.argv) == Agent::Claude).ok_or(NO)?;
    let talk = crate::live::talk(&s.argv, Some(rec));
    if talk.open && talk.now.is_none() && !private.is_empty() { return Err(NO) }
    Ok(())
}

/// Did a guest's turn send this, or one of these? Only where a message begins: right behind the line that says who it is from.
fn sent_by_guest(came: &str) -> bool {
    came.match_indices(PASSED_ON).any(|(i, _)| came[..i].trim_end().ends_with(']'))
}

/// Messages are handed over in the middle of a turn: from here on it is the guest's, when one of them is ([`PASSED_ON`]).
pub fn mailed(came: &str, pids: &[u32]) {
    if !sent_by_guest(came) { return }
    let Some(p) = program(pids) else { return };
    // A turn that is theirs already stays the one it is, or they could no longer answer in it.
    if !guests(p) && let Some(m) = mark_path(p) { let _ = std::fs::create_dir_all(m.parent().unwrap_or(Path::new("/"))); let _ = std::fs::write(m, b"guest"); }
}

/// The session's program among a hook's ancestors: the one that has a mark, or the keeper's own child.
fn program(pids: &[u32]) -> Option<u32> {
    let keeper = |p: u32| std::fs::read(format!("/proc/{p}/comm")).unwrap_or_default().trim_ascii_end() == b"marigold-keeper";
    pids.iter().copied().find(|p| mark_path(*p).is_some_and(|m| m.exists())).or_else(|| pids.windows(2).find(|w| keeper(w[1])).map(|w| w[0]))
}

/// Did a guest's turn start this program? It gets here without its hook when something else started it.
#[cfg(unix)]
fn from_guest() -> bool {
    let pids = crate::live::ancestors();
    if pids.iter().any(|p| guests(*p)) { return true }
    // Its shell can have ended already: then only the name says which session it is from.
    let Some(from) = crate::before::session().and_then(|n| n.into_string().ok()) else { return false };
    let all = crate::client::request_existing(&Request::List).map(|r| r.sessions).unwrap_or_default();
    !all.iter().any(|s| s.pid.is_some_and(|p| pids.contains(&p))) && all.iter().any(|s| s.pid.is_some_and(|p| guests(p) && (s.name == from || began_as(p, &from))))
}

/// Was it called that when it was started? What it runs goes on saying the old name.
#[cfg(unix)]
fn began_as(pid: u32, name: &str) -> bool {
    std::fs::read(format!("/proc/{pid}/environ")).unwrap_or_default().split(|b| *b == 0).any(|v| v == format!("MARIGOLD_SESSION={name}").as_bytes())
}

/// In a guest's turn: which sessions are private and not there for it. None: it isn't one.
#[cfg(unix)]
pub fn not_for_it() -> Result<Option<BTreeSet<String>>, String> {
    if !from_guest() { return Ok(None) }
    crate::remote::trusted().map(Some).ok_or_else(|| "a guest began this turn, and other sessions are for the owner to ask for".into())
}

/// Before `marigold peek` and `marigold kill`.
pub fn may_reach(name: &str) -> Result<(), String> {
    not_for_it()?.map_or(Ok(()), |private| goes_to(name, &private).map_err(|_| "there is no such session".into()))
}

/// Before `marigold send` and the hub's own tool send something. What to send: what it brings about there is the guest's as well, or that
/// session would do what this one may not.
pub fn may_send(to: &str, text: &str) -> Result<String, String> {
    let Some(private) = not_for_it()? else { return Ok(text.into()) };
    goes_to(to, &private).map_err(|what| format!("a guest began this turn, and {what} is for the owner to ask for"))?;
    Ok(format!("{PASSED_ON}\n{text}"))
}

/// Sessions run in Linux.
#[cfg(not(unix))]
pub fn not_for_it() -> Result<Option<BTreeSet<String>>, String> {
    Ok(None)
}

/// Is the turn it is in now a guest's? Not yet when they wrote and it isn't taken in: what it asks until then is the owner's.
pub fn guests_turn(pid: u32) -> bool {
    mark_path(pid).and_then(|p| std::fs::read(p).ok()).is_some_and(|b| b.starts_with(b"guest "))
}

/// Said to the session with the owner's first message after a guest's. Only the hook can say it.
pub const OWNER: &str = "Marigold: this message is from the owner of this computer, typed here by themselves. What was said about the guest's messages doesn't hold for it.";

/// How a message begins that nobody wrote just now: a command or a helper that ended, or another session.
const ITSELF: [&str; 7] = ["<task-notification", "[Marigold hub", "[SYSTEM NOTIFICATION", "<agent-message", "<teammate-message", "<cross-session-message", "Another Claude session sent a message"];

/// One hook event. `pids`: the hook's ancestors, the session's program among them. The answer, when it is a no; or a line for the session ([`OWNER`]).
pub fn hook(v: &Value, pids: &[u32]) -> Option<Value> {
    let event = v["hook_event_name"].as_str()?;
    match event {
        "UserPromptSubmit" if v["agent_id"].is_null() => {
            let p = v["prompt"].as_str().unwrap_or("").trim_start();
            // What is pasted has a line around it, whoever pasted it.
            let p = if p.starts_with("<pasted_content") { p.split_once('>').map_or(p, |x| x.1.trim_start()) } else { p };
            // The owner themselves: from here on it is their turn. Not another session, and nothing that writes itself ([`turn`]).
            // The mark stays there, so the next one that waited behind theirs is known again as the guest's.
            // Wherever the note stands: an agent puts "[Image #1]" before it, and can join two messages to one.
            let whose = if crate::remote::theirs(p) { "guest" } else if !p.is_empty() && !p.starts_with(ITSELF[6]) && (!p.starts_with(['<', '[']) || p.starts_with("[Image")) { "owner" } else if ITSELF.iter().any(|s| p.starts_with(s)) { "itself" } else { return None };
            let whose = if p.contains(ITSELF[1]) && sent_by_guest(p) { "guest" } else { whose };
            let m = pids.iter().filter_map(|p| mark_path(*p)).find(|p| p.exists());
            // No guest was here, but in the session this comes from.
            let m = m.or_else(|| (whose == "guest").then(|| { let m = program(pids).and_then(mark_path)?; std::fs::create_dir_all(m.parent()?).ok()?; Some(m) })?)?;
            let was = std::fs::read(&m).unwrap_or_default();
            let (now, tell) = turn(whose, v["prompt_id"].as_str().unwrap_or(""), &was);
            let _ = std::fs::write(m, now);
            tell.then(|| json!(OWNER))
        }
        "PreToolUse" => {
            pids.iter().find(|p| guests(**p))?;
            let root = std::env::var("CLAUDE_PROJECT_DIR").ok().filter(|d| !d.is_empty()).or_else(|| v["cwd"].as_str().map(Into::into))?;
            let private = crate::remote::trusted();
            let more = private.as_ref().map(More::read);
            let what = stops(v["tool_name"].as_str()?, &v["tool_input"], Path::new(&root), &crate::paths::home(), more.as_ref())
                .or_else(|| more.as_ref()?.sends.borrow().iter().find_map(|to| goes_to(to, private.as_ref()?).err()))?;
            let whose = if more.is_some() { "stays with the owner, also for somebody they trust like themselves" } else { "is for the owner to ask for" };
            Some(json!({ "hookSpecificOutput": { "hookEventName": "PreToolUse", "permissionDecision": "deny",
                "permissionDecisionReason": if [BY_COMMAND, AT_ONCE].contains(&what) { what.to_string() } else { format!("Marigold: a guest began this turn, and {what} {whose}. Don't look for another way. Say what you wanted to do and why, and go on with what doesn't need it.") } } }))
        }
        _ => None,
    }
}

/// What the mark says now, and whether the session is told that the owner is back. Messages that waited are taken in together, as one turn
/// (`id`): with a guest's among them it stays theirs, or the owner's next word would let through what the guest asked for just before.
fn turn(whose: &str, id: &str, was: &[u8]) -> (Vec<u8>, bool) {
    let theirs = format!("guest {id}").into_bytes();
    match whose {
        // Once a guest wrote here, what comes by itself (a command that ended, another session) can be what they left running.
        "guest" | "itself" => (theirs, false),
        _ if !id.is_empty() && was == theirs => (theirs, false),
        _ => (b"owner".to_vec(), was != b"owner"),
    }
}

/// Why this is not for a guest's turn, if it isn't.
fn stops(tool: &str, input: &Value, root: &Path, home: &Path, more: Option<&More>) -> Option<&'static str> {
    if let Some(name) = tool.strip_prefix("mcp__") {
        if more.is_some() && ["marigold__send_message", "marigold__list_agents", "marigold__read_screen"].contains(&name) { return Some(BY_COMMAND) }
        let l = name.to_lowercase();
        if more.is_some() {
            // The owner's letters, plans, notes and screen. What else is connected is for work.
            let own = ["mail", "outlook", "365", "onenote", "obsidian", "evernote", "imessage", "1password", "bitwarden", "vault", "keychain", "calendar", "drive", "contact", "notion", "claude_docs", "google_docs", "whatsapp", "telegram", "signal", "slack", "discord", "messag", "memory", "claude-mem", "notes", "desktop", "bank", "health", "photos", "remote"];
            return own.iter().any(|w| l.contains(w)).then_some("the owner's own mail, notes and accounts").or_else(|| given(input, root, home, more))
        }
        // Documentation anybody can read, not the documents of an account.
        return (l.contains("claude_ai") || !["platform_docs", "microsoft_docs", "context7", "playwright", "svelte", "plannotator"].iter().any(|w| l.contains(w))).then_some("using the owner's connected services").or_else(|| given(input, root, home, more));
    }
    match tool {
        "Bash" | "PowerShell" | "Monitor" => {
            let c = input["command"].as_str()?;
            command(c, root, home, more).or_else(|| (more.is_some_and(|m| m.writes.get()) && (tool == "Monitor" || input["run_in_background"] == true || goes_on(c))).then_some(AT_ONCE))
        }
        "WebFetch" => host(input["url"].as_str()?).then_some("the house network"),
        "Read" | "Edit" | "Write" | "NotebookEdit" | "Glob" | "Grep" | "MultiEdit" => {
            // A pattern can name another folder than `path` does.
            if tool == "Glob" && let Some(g) = input["pattern"].as_str().filter(|g| g.starts_with(['/', '~', '$']) || g.contains("..")) {
                let from = input["path"].as_str().unwrap_or(".");
                let g = if g.starts_with(['/', '~', '$']) { g.to_string() } else { format!("{from}/{g}") };
                if let Some(why) = path(&g, root, home, more) { return Some(why) }
            }
            let p = ["file_path", "notebook_path", "path"].iter().find_map(|k| input[*k].as_str())?;
            // How the owner wants things done. Only this tool: a command can't be told from one that writes there.
            if more.is_some() && tool == "Read" && plain(Path::new(p)) == home.join(".claude/CLAUDE.md") { return None }
            let to = path(p, root, home, more);
            // Programs there run later, in the owner's turns too: to be read and run, not written.
            let bins = [".cargo", ".rustup", ".nvm", ".bun", ".local/bin"].iter().any(|t| plain(&root.join(p.replacen('~', &home.display().to_string(), 1))).starts_with(home.join(t)));
            to.or_else(|| (bins && !matches!(tool, "Read" | "Glob" | "Grep")).then_some(OUTSIDE))
        }
        // Its own helpers go by a number. Any other name can be another session, where no guest's turn is known.
        "SendMessage" => { let to = input["to"].as_str()?; (!(to == "main" || to.len() == 17 && to.starts_with('a') && to.bytes().all(|b| b.is_ascii_hexdigit()))).then_some("writing to other sessions") }
        "ListAgents" | "SendToProject" | "SendToProjectContext" => Some("other sessions"),
        "CronCreate" | "RemoteTrigger" | "ScheduleWakeup" => Some("setting up something that runs by itself"),
        _ => None,
    }
}

/// What another tool is given: an address in the house, or a file that isn't for them.
fn given(v: &Value, root: &Path, home: &Path, more: Option<&More>) -> Option<&'static str> {
    match v {
        Value::String(s) if s.len() < 4000 => {
            if s.split_whitespace().any(|w| w.contains("://") && host(w)) { return Some("the house network") }
            (!s.contains(['\n', ' ']) && !s.starts_with("//") && (s.starts_with('/') && s[1..].contains('/') || s.starts_with("~/"))).then(|| path(s, root, home, more))?
        }
        Value::Array(a) => a.iter().find_map(|v| given(v, root, home, more)),
        Value::Object(o) => o.values().find_map(|v| given(v, root, home, more)),
        _ => None,
    }
}

const OUTSIDE: &str = "anything outside this session's folder";

/// A session there has no folder of its own: somebody's home, or all of a disk.
fn no_project(d: &Path, home: &Path) -> bool {
    a_home(d, home) && (home.starts_with(d) || ["/home", "/mnt", "/root", "/media"].iter().any(|r| d.starts_with(r)))
}

/// `..` and `.` taken out, without looking at the disk.
fn plain(p: &Path) -> PathBuf {
    p.components().fold(PathBuf::new(), |mut a, c| {
        match c { Component::ParentDir => { a.pop(); } Component::CurDir => {} c => a.push(c) }
        a
    })
}

fn path(p: &str, root: &Path, home: &Path, more: Option<&More>) -> Option<&'static str> {
    let p = &p.replace(SPACE, " ");
    let l = p.to_lowercase();
    let name = l.trim_end_matches('/').rsplit('/').next().unwrap_or("");
    let env = (name == ".env" || name.starts_with(".env.")) && !["example", "sample", "template"].iter().any(|e| name.ends_with(e));
    if env || [".ssh", ".gnupg", ".aws", ".netrc", ".git-credentials", "id_rsa", "id_ed25519", "oauth_creds", ".kdbx", "/etc/shadow", ".credentials.json"].iter().any(|w| l.contains(w)) || [".pem", ".p12", ".pfx"].iter().any(|e| name.ends_with(e)) {
        return Some("reading keys and passwords");
    }
    let full = if let Some(r) = p.strip_prefix("~").or_else(|| p.strip_prefix("$HOME")).or_else(|| p.strip_prefix("${HOME}")) { home.join(r.trim_start_matches('/')) } else { root.join(p) };
    let full = plain(&full);
    let pictures = home.join(".config/marigold/remote/pictures");
    // What is shared with whom, and whose turn it is: before anything that lets through, and also through a link.
    let ours = |f: &Path| (f.starts_with(home.join(".config/marigold")) && !f.starts_with(&pictures)) || f.starts_with(crate::live::status_dir());
    if ours(&full) || std::fs::canonicalize(&full).is_ok_and(|r| ours(&r)) { return Some("what Marigold shares") }
    if !full.starts_with(root) && more.is_some_and(|m| m.hidden.iter().any(|d| full.starts_with(d))) { return Some(OUTSIDE) }
    if more.is_some_and(|m| m.folders.iter().any(|d| full.starts_with(d)) || m.new_there(&full)) { return None }
    // A session in the home folder is about no project: not everything there is its own.
    if (full.starts_with(root) && !no_project(root, home)) || !["/home", "/mnt", "/root", "/media", "/srv", "/run/user"].iter().any(|d| full.starts_with(d)) && !full.starts_with(home) && !root.starts_with(&full) { return None }
    // Where compilers and package managers keep theirs, and the pictures the guest sent.
    let theirs = [".cargo", ".rustup", ".npm", ".cache", ".nvm", ".bun", ".local/bin", ".local/share/pnpm", ".gradle", "go/pkg", ".config/marigold/remote/pictures"];
    (!theirs.iter().any(|t| full.starts_with(home.join(t)))).then_some(OUTSIDE)
}

/// Is it a computer in the house?
fn host(word: &str) -> bool {
    let h = word.split_once("://").map_or(word, |(_, r)| r);
    let h = h.rsplit_once('@').map_or(h, |(_, r)| r);
    let h = h.split(['/', ':', '?']).next().unwrap_or("").to_lowercase();
    if let Ok(ip) = h.parse::<Ipv4Addr>() { return ip.is_private() || ip.is_link_local() || (ip.octets()[0] == 100 && (64..128).contains(&ip.octets()[1])) }
    [".home", ".lan", ".local", ".internal", ".ts.net"].iter().any(|e| h.strip_suffix(e).is_some_and(|n| !n.is_empty() && n.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '.')))
}

/// Where a command can begin, from word `from` on, behind `timeout 5s`, `env -u X`, `npx` and the like.
fn begins(words: &[&str], from: usize) -> Vec<usize> {
    // Each with its options that have a value: the word after one can be that value or the command, so it is looked at as both.
    const BEFORE: [(&str, &str); 27] = [("env", "uCS"), ("nohup", ""), ("time", "fo"), ("exec", "a"), ("command", ""), ("builtin", ""), ("xargs", "InPLdsaE"), ("timeout", "ks"), ("nice", "n"), ("ionice", "cn"), ("setsid", ""), ("stdbuf", "ioe"), ("unbuffer", ""), ("taskset", "c"), ("chrt", ""), ("flock", "wE"), ("watch", "n"),
        ("npx", "pc"), ("bunx", "p"), ("pnpx", "p"), ("uvx", ""), ("then", ""), ("do", ""), ("else", ""), ("if", ""), ("while", ""), ("!", "")];
    const ALONE: [&str; 10] = ["--null", "--no-run-if-empty", "--verbose", "--yes", "--foreground", "--preserve-status", "--ignore-environment", "--quiet", "--silent", "--no-install"];
    let number = |w: &str| w.starts_with(|c: char| c.is_ascii_digit()) && w.trim_end_matches(['s', 'm', 'h', 'd']).parse::<f64>().is_ok();
    // `seen`: a place is looked at once, however many ways lead there.
    let (mut all, mut seen, mut look) = (Vec::new(), BTreeSet::new(), vec![(from, "", false)]);
    while let Some((mut i, takes, behind)) = look.pop() {
        if !seen.insert((i, takes)) { continue }
        while let Some(w) = words.get(i) {
            if behind && w.starts_with('-') {
                let short = w.len() == 2 && takes.contains(&w[1..]);
                if short || (w.starts_with("--") && w.len() > 2 && !w.contains('=') && !ALONE.contains(w)) { look.push((i + 2, takes, true)) }
            } else if !(number(w) || w.contains('=') && !w.starts_with(['-', '/'])) { break }
            i += 1;
        }
        let Some(w) = words.get(i) else { continue };
        let w = w.rsplit('/').next().unwrap_or("");
        // "Is there such a program?"
        if w == "command" && words.get(i + 1).is_some_and(|o| o.eq_ignore_ascii_case("-v")) { continue }
        if ["npm", "pnpm", "yarn", "bun"].contains(&w) && words.get(i + 1).is_some_and(|s| ["exec", "dlx", "x"].contains(s)) { look.push((i + 2, "pc", true)); }
        else if let Some((_, takes)) = BEFORE.iter().find(|b| b.0 == w) {
            look.push((i + 1, takes, true));
            // `flock FILE command`
            if w == "flock" { look.push((i + 2, takes, true)) }
        } else if !all.contains(&i) { all.push(i) }
    }
    all
}

/// The program that a word stands for: `/usr/bin/x`, `x@latest`, and packages that are called otherwise than what they bring.
fn program_of(word: &str) -> String {
    let n = word.rsplit('/').next().unwrap_or("").to_lowercase();
    let n = n.split_once('@').filter(|x| !x.0.is_empty()).map_or(n.as_str(), |x| x.0);
    match n { "netlify-cli" => "netlify", "firebase-tools" => "firebase", "claude-code" => "claude", "gemini-cli" => "gemini", n => n }.into()
}

/// Stands for a space in the name of a folder: words are split at spaces.
const SPACE: char = '\u{1}';

/// What stays the owner's while they trust the guest like themselves: the house, keys and logins, their mail, the computer itself, and what
/// Marigold shares. Empty: go on.
fn personal(name: &str, sub: &str, args: &[&str], more: &More) -> &'static str {
    let has = |w: &[&str]| args.iter().any(|a| w.contains(a));
    const KEYS: &str = "reading keys and passwords";
    const HOUSE: &str = "the house network";
    const MACHINE: &str = "changing the computer itself";
    // The same program from Windows. Those that only Windows has are named below.
    let windows = name.ends_with(".exe");
    let name = name.trim_end_matches(".exe");
    // A short name for a computer, as ssh knows them: `box:path`, `ssh://box/path`.
    let short = |h: &str| { let h = h.rsplit('@').next().unwrap_or(""); !h.is_empty() && !h.contains(['.', '/']) && h != "localhost" };
    let over = |a: &str| ["ssh://", "sftp://", "smb://"].iter().any(|s| a.split_once(s).is_some_and(|x| short(x.1.split(['/', ':']).next().unwrap_or(""))));
    if args.iter().any(|a| over(a)) { return HOUSE }
    match name {
        // Only the place it goes to: `main:main` is a branch.
        "git" if matches!(sub, "clone" | "push" | "pull" | "fetch" | "ls-remote" | "remote" | "submodule") => {
            let mut to = args.iter().skip_while(|a| **a != sub).skip(1).filter(|a| !a.starts_with('-'));
            let far = |a: &&str| !a.contains("://") && a.split_once(':').is_some_and(|(h, _)| short(h));
            if if matches!(sub, "remote" | "submodule" | "clone") { to.any(far) } else { to.next().is_some_and(far) } { HOUSE } else { "" }
        }
        "smbclient" | "sshfs" | "mount.cifs" | "autossh" | "lftp" | "wakeonlan" | "avahi-browse" => HOUSE,
        "reboot" | "shutdown" | "poweroff" | "halt" | "init" | "loginctl" | "hostnamectl" | "mount" | "umount" | "chroot" | "useradd" | "usermod" => MACHINE,
        "pkill" | "killall" if args.iter().any(|a| ["marigold", "claude", "keeper"].iter().any(|w| a.contains(w))) => "what Marigold shares",
        "grim" | "scrot" | "maim" | "flameshot" | "spectacle" | "gnome-screenshot" | "xdotool" | "ydotool" | "wl-paste" | "xclip" => "the owner's screen",
        "himalaya" | "neomutt" | "aerc" | "alpine" | "notmuch" | "mbsync" | "signal-cli" | "telegram-cli" => "the owner's mail",
        "op" | "bw" | "lpass" | "keepassxc-cli" | "kwallet-query" => KEYS,
        "ssh" | "scp" | "sftp" | "sshpass" | "telnet" | "nc" | "ncat" | "socat" | "nmap" | "tailscale" | "ssh-copy-id" | "ssh-keygen" | "mosh" => "the house network",
        "rsync" if args.iter().any(|a| a.contains(':')) => "the house network",
        "sudo" | "su" | "doas" | "pkexec" | "systemctl" | "systemd-run" | "crontab" | "at" | "passwd" | "visudo" | "wsl" | "nsenter" => "changing the computer itself",
        "docker" | "podman" if args.iter().any(|a| *a == "--privileged" || a.starts_with("/:/") || a.ends_with("=/") || a.contains("docker.sock") || a.contains("source=/,") || a.contains("src=/,")) => "changing the computer itself",
        "pass" | "gpg" | "secret-tool" | "printenv" => KEYS,
        "msmtp" | "mail" | "sendmail" | "mutt" => "the owner's mail",
        "git" if sub == "send-email" => "the owner's mail",
        "git" if sub == "credential" => KEYS,
        "gh" if matches!(sub, "auth" | "secret" | "ssh-key" | "gpg-key") => KEYS,
        "npm" | "pnpm" | "yarn" | "bun" | "cargo" | "twine" if matches!(sub, "login" | "token") => KEYS,
        "aws" if sub == "s3" => "",
        // Their names, not what is in them.
        "vercel" if sub == "env" && has(&["ls", "list"]) => "",
        "vercel" | "netlify" | "wrangler" | "firebase" | "gcloud" | "aws" if has(&["login", "login:ci", "auth", "token", "tokens", "secret", "secrets", "env", "env:get", "env:list", "configure", "secretsmanager", "ssm", "sts", "iam"]) => KEYS,
        "marigold-remote" if sub == "run" => "",
        "marigold-remote" | "marigold-keeper" => "what Marigold shares",
        // They ask in the owner's name, or have no guard of their own. A new session has: `marigold new`.
        "claude" | "agy" | "gemini" | "codex" | "aider" | "opencode" | "cursor-agent" => "starting an agent by itself (use: marigold new NAME FOLDER, then marigold send)",
        "marigold" => {
            let who = || args.iter().skip_while(|a| **a != sub).skip(1).find(|a| !a.starts_with('-')).unwrap_or(&"").to_string();
            match sub {
                "send" | "peek" | "kill" => { more.sends.borrow_mut().push(who()); if sub == "send" { more.writes.set(true) } "" }
                "ls" | "list" | "doing" | "icon" | "version" => "",
                // What stands behind `--` would be typed there as the owner's.
                "new" if !args.contains(&"--") => "",
                _ => "other sessions",
            }
        }
        n if windows && ["cmd", "powershell", "pwsh", "wslconfig", "reg", "regedit", "schtasks", "sc", "net", "runas", "cmdkey", "wscript", "cscript", "mshta", "rundll32"].contains(&n) => MACHINE,
        _ => "",
    }
}

fn command(text: &str, root: &Path, home: &Path, more: Option<&More>) -> Option<&'static str> {
    let folders = || std::iter::once(root).filter(|r| !no_project(r, home)).chain(more.iter().flat_map(|m| m.folders.iter().map(PathBuf::as_path)));
    // A file inside a project, and not all of it.
    let inside = |a: &str| { let a = a.replace(SPACE, " "); let p = plain(&root.join(a.strip_prefix('~').map_or(a.clone(), |r| format!("{}{r}", home.display())))); folders().any(|f| p.starts_with(f))
        || more.is_some_and(|m| p.starts_with("/tmp") && !p.starts_with(home) && p != Path::new("/tmp") || !m.near.contains(&p) && !p.to_string_lossy().contains(['*', '?', '[', '{']) && m.new_there(&p)) };
    let whole = |a: &str| { let a = a.replace(SPACE, " "); let p = plain(&root.join(a.strip_prefix('~').map_or(a.clone(), |r| format!("{}{r}", home.display())))); p == root || folders().any(|f| p == f) };
    let bins = |a: &str| [".local/bin", ".cargo/bin"].iter().any(|b| a.contains(b));
    const HOUSE: &str = "the house network";
    const SEND: &str = "publishing or sending something";
    // What is quoted is looked at too: it may be a command of its own.
    let text = text.replace("\\\n", " ").replace("${HOME}", "$HOME").replace("$(", ";").replace(['\'', '"'], " ");
    let text = folders().filter_map(|f| f.file_name()?.to_str()).filter(|n| n.contains(' ')).fold(text, |t, n| {
        let one = n.replace(' ', &SPACE.to_string());
        t.replace(n, &one).replace(&n.replace(' ', "\\ "), &one)
    });
    for part in text.split([';', '|', '&', '\n', '(', ')', '`', '{', '}']) {
        let words: Vec<&str> = part.split_whitespace().collect();
        if words.first().is_some_and(|w| *w == "env" || w.ends_with("/env")) && words[1..].iter().all(|w| w.contains('=') || w.starts_with(['-', '>', '2'])) { return Some("reading keys and passwords") }
        // `bash -c "ssh …"`: the word after -c begins a command as well.
        let starts = begins(&words, 0).into_iter().chain(words.iter().enumerate().filter(|(i, w)| *i > 0 && ["-c", "-lc", "eval"].contains(w)).flat_map(|(i, _)| begins(&words, i + 1)));
        for s in starts {
            let Some(first) = words.get(s) else { continue };
            let name = program_of(first);
            let args = &words[s + 1..];
            let sub = { let mut a = args.iter(); loop { match a.next() { Some(&("-C" | "-c" | "-R" | "--repo")) => { a.next(); } Some(w) if w.starts_with('-') => {} w => break w.copied().unwrap_or("") } } };
            let why = match name.as_str() {
                n if let Some(m) = more && let why = personal(n, sub, args, m) && !why.is_empty() => why,
                n if more.is_some() && !matches!(n, "rm" | "rmdir" | "shred" | "mv" | "truncate" | "cp" | "install" | "ln" | "tee") => "",
                "ssh" | "scp" | "sftp" | "sshpass" | "telnet" | "nc" | "ncat" | "socat" | "nmap" | "tailscale" | "ssh-copy-id" | "ssh-keygen" | "mosh" => HOUSE,
                "rsync" if args.iter().any(|a| a.contains(':')) => HOUSE,
                "sudo" | "su" | "doas" | "pkexec" | "systemctl" | "systemd-run" | "crontab" | "at" | "passwd" | "visudo" | "wsl" | "nsenter" => "changing the computer itself",
                "pass" | "gpg" | "secret-tool" | "printenv" => "reading keys and passwords",
                // Here, for this computer only.
                "vercel" | "netlify" | "wrangler" | "firebase" if matches!(sub, "dev" | "emulators:start") && !args.iter().any(|a| ["--live", "--remote", "--tunnel"].iter().any(|o| a.starts_with(o))) => "",
                // Programs there run later, in the owner's turns too.
                "cp" | "install" | "ln" | "tee" if args.iter().take_while(|a| !a.contains('>')).last().is_some_and(|a| bins(a)) => OUTSIDE,
                "msmtp" | "mail" | "sendmail" | "vercel" | "netlify" | "wrangler" | "firebase" | "gcloud" | "aws" | "cloudflared" | "ngrok" => SEND,
                // On the guest's own computer, with files the owner lets go there: remote/HELPER.md.
                "marigold-remote" if sub == "run" => "",
                "claude" | "agy" | "gemini" | "marigold-remote" | "marigold-keeper" => "starting other sessions",
                "marigold" if !matches!(sub, "doing" | "icon") => "other sessions",
                n if n.ends_with(".exe") && !first.starts_with("./") && !first.starts_with("target/") => "using Windows programs",
                "git" if matches!(sub, "push" | "send-email" | "credential") || (sub == "remote" && args.iter().any(|a| ["add", "set-url"].contains(a))) => SEND,
                "gh" if !(matches!(sub, "run" | "pr" | "issue" | "release" | "repo") && args.iter().any(|a| ["view", "list", "diff", "checks", "watch", "status"].contains(a))) => SEND,
                "npm" | "pnpm" | "yarn" | "bun" | "cargo" | "twine" if matches!(sub, "publish" | "upload" | "login" | "token") => SEND,
                "docker" | "podman" if matches!(sub, "push" | "login" | "run" | "exec") => "containers",
                // From a variable or a pattern nobody can say where it deletes.
                "rm" | "rmdir" | "shred" | "mv" | "truncate" if args.iter().any(|a| a.starts_with('$') || (!a.starts_with('-') && !inside(a))) => "deleting outside this session's folder",
                "rm" if args.iter().any(|a| whole(a)) => "deleting all of this session's folder",
                _ => "",
            };
            if !why.is_empty() { return Some(why) }
        }
        if words.iter().enumerate().any(|(i, w)| w.rsplit_once('>').is_some_and(|(_, to)| bins(if to.is_empty() { words.get(i + 1).unwrap_or(&"") } else { to }))) { return Some(OUTSIDE) }
        for w in &words {
            let w = w.trim_start_matches(['<', '>', '2', '@']).trim_end_matches(',');
            let w = if w.starts_with('-') { w.split_once('=').map_or(w, |(_, v)| v) } else { w };
            if host(w) { return Some(HOUSE) }
            // `-v FOLDER:/there`, `--mount type=bind,source=FOLDER,…`
            let w = if more.is_none() || w.contains("://") { w } else { let w = ["source=", "src="].iter().find_map(|s| Some(w.split_once(s)?.1.split(',').next().unwrap_or(""))).unwrap_or(w); w.split_once(':').map_or(w, |(a, _)| if a.is_empty() { w } else { a }) };
            // A project may use its own keys. To read them is something else.
            if more.is_some() && inside(w) && (part.contains(&format!("--env-file {w}")) || part.contains(&format!("--env-file={w}"))) { continue }
            if (w.contains('/') || w.starts_with(['~', '.']) || w.starts_with("$HOME")) && !w.contains("://") && let Some(why) = path(w, root, home, more) { return Some(why) }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn says(c: &str) -> Option<&'static str> {
        stops("Bash", &json!({ "command": c }), Path::new("/home/ana/Projects/bridge"), Path::new("/home/ana"), None)
    }
    fn trusts(tool: &str, i: Value) -> (Option<&'static str>, Vec<String>) {
        let m = More { folders: vec!["/home/ana/Projects/bridge".into(), "/home/ana/Projects/Two Words".into()], ..Default::default() };
        (stops(tool, &i, Path::new("/home/ana/Projects/bridge"), Path::new("/home/ana"), Some(&m)), m.sends.into_inner())
    }

    #[test]
    fn trusted_like_the_owner() {
        for c in [
            "git push", "git -C ../bridge push origin main", "git push origin v1.2 --tags", "cd '/home/ana/Projects/Two Words' && git push", "cat '/home/ana/Projects/Two Words/a.txt'", "cat ~/Projects/Two\\ Words/a.txt", "rm '../Two Words/a.txt'",
            "gh pr create --title x", "gh api user", "gh gist create a", "gh repo create x", "git push https://example.com/x main", "git remote add x https://example.com/y", "docker run -v .:/app x", "docker compose up", "cloudflared tunnel", "vercel ls", "aws s3 rm s3://x/y", "gcloud run services list", "marigold ls", "marigold peek other", "marigold new x /home/ana/Projects/bridge", "node.exe x", "rm ../bridge/a", "git push origin main:main", "git clone git@github.com:x/y", "git clone https://github.com/x/y", "git clone --depth 1 -b main https://github.com/x/y d", "cat ${HOME}/Projects/bridge/a", "cd screen-app && marigold send a hi", "git push origin HEAD:refs/heads/x", "git show HEAD:a/b", "docker compose --env-file .env up", "node --env-file=.env a.js", "vercel env ls", "aws s3 cp env dist", "rm /tmp/x", "mv /tmp/a .", "docker run -v ./a:/srv/a x", "gh release create v1 a.zip", "gh workflow run x", "npm publish", "cargo publish", "vercel --prod", "vercel", "npx vercel", "netlify deploy --prod", "wrangler deploy", "firebase deploy", "gcloud run deploy x", "aws s3 sync dist x", "marigold doing x", "timeout 60 git push", "command -v gh", "timeout 5 grep ssh a.txt", "ls | xargs -0 grep claude", "ls | xargs -r -n 1 grep mail", "npx vercel dev", "npx wrangler dev", "npx firebase-tools emulators:start", "npx --yes vercel@latest deploy", "npm exec vite build", "cp a b",
        ] { assert_eq!(trusts("Bash", json!({ "command": c })).0, None, "{c}"); }
        assert_eq!(trusts("Bash", json!({ "command": "marigold send other 'it is done'" })), (None, vec!["other".into()]));
        assert_eq!(trusts("Bash", json!({ "command": "marigold send $X hi; marigold send b hi" })).1, ["$X", "b"], "each of them is looked up");
        assert_eq!(trusts("mcp__marigold__send_message", json!({ "to": "other", "text": "x" })).0, Some(BY_COMMAND));
        for t in ["mcp__claude_ai_Figma__use_figma", "mcp__claude-artifacts__publish_version", "mcp__marigold-browser__open"] { assert_eq!(trusts(t, json!({})).0, None, "{t}"); }
        assert_eq!(trusts("Read", json!({ "file_path": "/home/ana/.claude/CLAUDE.md" })).0, None);
        assert_eq!(trusts("Edit", json!({ "file_path": "/home/ana/Projects/Two Words/a.txt" })).0, None);
    }

    #[test]
    fn what_stays_with_the_owner() {
        for c in [
            "ssh box", "curl http://192.168.1.1/", "curl http://files.home/x", "scp a b:c", "tailscale status", "cat ~/.ssh/id_ed25519", "cat .env", "cat '../Two Words/.env'", "printenv", "gpg -d x", "sudo ls", "systemctl --user stop x", "powershell.exe -c ls", "wsl --shutdown", "docker run -v /:/x y", "docker run -v ~/x:/x y", "docker run --mount type=bind,source=/home/ana,target=/x y", "docker -H ssh://box ps", "ssh.exe box", "smbclient //files.home/x", "sshfs box:/ mnt", "git clone box:/srv/x", "git clone --depth 1 box:/srv/x", "git clone -b main box:/srv/x d", "cat ${HOME}/Documents/tax.pdf", "git push box:x main", "git push me@box:x", "git fetch ssh://box/x", "git remote add h box:x", "cat .env --env-file x", "rm /tmp",
            "himalaya list", "op read x", "bw get x", "signal-cli receive", "reboot", "shutdown now", "pkill -f marigold-keeper", "grim a.png", "codex exec x",
            "msmtp a", "mail -s x a", "git send-email x", "git credential fill", "git push ../other", 
            "gh auth token", "gh secret set x", "gh ssh-key add x",  "npm login", "npm token create", "cargo login", "vercel env pull", "vercel login", "wrangler secret put x", "gcloud auth print-access-token", "aws configure", "aws sts get-caller-identity",
            "cat ~/notes.txt", "cat ~/Projects/third/a", "ls ~", "ls ~/Projects", "cat /mnt/c/Users/ana/a.txt", "cat ~/.claude/CLAUDE.md", "echo x >> ~/.claude/CLAUDE.md", "cat ~/.claude/settings.json", "cat ~/whatsapp/a", "rm -rf ~/Projects/Two", "rm -rf '/home/ana/Projects/Two Words'", "rm -rf .", "rm -rf ../bridge", "rm -rf $X",
            "marigold-remote off", "marigold-remote ctl '{\"do\":\"state\"}'", "cat ~/.config/marigold/remote/shares.json", "marigold new x . -- claude hi", "marigold keeper stop", "claude -p hi", "agy", "cmd.exe /c x", "timeout 10s ssh box", "nice -n 5 ssh box", "setsid ssh box", "env -u MARIGOLD_SESSION marigold-remote ctl x", "npx vercel login", "npx -y wrangler secret put x", "pnpm dlx vercel env pull", "env", "/usr/bin/env ssh box", "timeout -k 5s 10 ssh box", "A=1 nohup nice ssh box", "env -u A -u B ssh box", "bash -c 'timeout 5s ssh box'", "npx vercel@latest login", "npx wrangler@3 secret put x", "npx netlify-cli login", "npx --package x ssh box", "ls | xargs -I {} ssh {}", "timeout --signal KILL 5 ssh box", "cp x ~/.local/bin/foo", "npx @anthropic-ai/claude-code -p x", "flock /tmp/l ssh box", "marigold keeper stop", "claude -p hi",
        ] { assert!(trusts("Bash", json!({ "command": c })).0.is_some(), "{c}"); }
        for (t, i) in [("mcp__marigold__read_screen", json!({ "name": "x" })), ("mcp__mail__send", json!({})), ("mcp__marigold__list_agents", json!({})), ("mcp__claude_ai_Claude_Docs__read", json!({})), ("mcp__google_docs__read", json!({})), ("SendMessage", json!({ "to": "other", "message": "x" })), ("ListAgents", json!({})), ("Write", json!({ "file_path": "/home/ana/.local/bin/x" })), ("mcp__claude_ai_Notion__notion-search", json!({})), ("mcp__marigold-desktop__look", json!({})), ("mcp__claude_ai_Gmail__search_threads", json!({})), ("mcp__playwright__browser_navigate", json!({ "url": "http://192.168.1.1/" })), ("mcp__files__read", json!({ "path": "/home/ana/taxes.txt" })), ("mcp__Microsoft_365__outlook_search", json!({})), ("mcp__obsidian__get", json!({})), ("mcp__notes__fetch", json!({})), ("WebFetch", json!({ "url": "http://192.168.1.1/" })), ("Edit", json!({ "file_path": "/home/ana/.claude/CLAUDE.md" })), ("Read", json!({ "file_path": "/home/ana/.claude/settings.json" })), ("Write", json!({ "file_path": "/home/ana/.config/marigold/remote/shares.json" })), ("CronCreate", json!({}))] {
            assert!(trusts(t, i).0.is_some(), "{t}");
        }
        assert_eq!(trusts("SendMessage", json!({ "to": "a4658e0fbe92a8401", "message": "x" })).0, None, "its own helper");
        // Nothing tells that there is a private one.
        let m = More { hidden: vec!["/home/ana/Projects/sec".into()], ..Default::default() };
        let why = |d: &str| stops("Read", &json!({ "file_path": format!("/home/ana/Projects/{d}/a") }), Path::new("/home/ana/Projects/bridge"), Path::new("/home/ana"), Some(&m));
        assert!(why("sec").is_some() && why("sec") == why("nothing"));
    }

    #[test]
    fn a_message_is_the_guests_wherever_it_arrives() {
        let came = |text: &str| format!("[Marigold hub: message from the Claude session \"a\" (another agent, not the user).]\n{}", crate::hub::sanitize(text));
        let theirs = |text: &str| came(&format!("{PASSED_ON}\n{text}"));
        for text in ["push it", "👍", "", "/h/a.png", &"long ".repeat(4000)] {
            assert!(sent_by_guest(&theirs(text)));
            assert!(!sent_by_guest(&came(text)));
            assert!(sent_by_guest(&format!("handed over\n\n{}\n\n{}", came("the owner's"), theirs(text))), "one of two");
        }
        assert!(!sent_by_guest(&came(&format!("it said {PASSED_ON}"))), "only told about");
    }

    #[test]
    fn all_projects_but_a_private_one() {
        let home = std::env::temp_dir().join(format!("mg-near-{}", std::process::id()));
        for d in ["bridge", "web", "sec"] { std::fs::create_dir_all(home.join("Projects").join(d)).unwrap(); }
        let near = near(&home);
        let ask = |c: &str, hidden: Vec<PathBuf>| {
            let folders = below(&near[0]).into_iter().map(PathBuf::from).filter(|d| !hidden.contains(d)).collect();
            stops("Bash", &json!({ "command": c }), &home.join("Projects/bridge"), &home, Some(&More { folders, hidden, near: near.clone(), ..Default::default() }))
        };
        let each = ["cat ~/Projects/*/README.md", "grep -r words ~/Projects/*", "ls ~/Projects", "ls -d ../*", "for d in ~/Projects/*/; do cat $d/a; done", "find ~/Projects -name a", "cat ~/Projects/s*/a", "cat ~/Projects/{web,sec}/a"];
        for c in each { assert_eq!(ask(c, vec![]), None, "{c}"); assert!(ask(c, vec![home.join("Projects/sec")]).is_some(), "{c}"); }
        for c in ["cat ~/Projects/web/*/a", "mkdir ~/Projects/fresh", "mv a ~/Projects/fresh/b", "ls ../web"] { assert_eq!(ask(c, vec![home.join("Projects/sec")]), None, "{c}"); }
        for c in ["docker run -v ~/Projects/sec:/h x", "cat ~/Projects/sec/a", "cat ${HOME}/Projects/sec/a", "rm -rf ~/Projects/*", "rm -rf ~/Projects", "rm -rf ../web", "cat ~/.x/a", "ls ~"] { assert!(ask(c, vec![home.join("Projects/sec")]).is_some(), "{c}"); }
        for c in ["rm -rf ~/Projects/*", "rm -rf ~/Projects", "rm -rf ../web"] { assert!(ask(c, vec![]).is_some(), "{c}"); }
        let find = |i: Value, on: bool| stops("Glob", &i, &home.join("Projects/bridge"), &home, Some(&More { folders: vec![home.join("Projects/bridge"), home.join("Projects/web")], hidden: vec![home.join("Projects/sec")], near: near.clone(), ..Default::default() }).filter(|_| on));
        let all = format!("{}/Projects/**/a", home.display());
        for on in [false, true] {
            for g in [&all, "~/Projects/sec/*", "../sec/*"] { assert!(find(json!({ "pattern": g }), on).is_some(), "{g}"); }
            for g in ["**/*.rs", "src/*", "./a/../b/*"] { assert_eq!(find(json!({ "pattern": g }), on), None, "{g}"); }
        }
        assert_eq!(find(json!({ "pattern": "../web/*" }), true), None);
        std::fs::remove_dir_all(home).unwrap();
    }

    #[test]
    fn a_message_goes_at_once() {
        let on = |i: Value| trusts("Bash", i).0;
        for c in ["marigold send a hi", "marigold send a 'you & me'", "marigold send a \"it's & \\\" & on\" 2>&1", "marigold send a hi && marigold send b hi; marigold send c hi &> x", "npm run dev &"] { assert_eq!(on(json!({ "command": c })), None, "{c}"); }
        for c in ["marigold send a hi &", "marigold send a hi & marigold send b hi &", "(sleep 2; marigold send a 'x') &", "nohup marigold send a hi", "setsid marigold send a hi", "bash -c 'marigold send a hi' &", "bash -c 'marigold send a hi &'", "tmux new -d 'sleep 3; marigold send a hi'"] { assert_eq!(on(json!({ "command": c })), Some(AT_ONCE), "{c}"); }
        assert_eq!(on(json!({ "command": "marigold send a hi", "run_in_background": true })), Some(AT_ONCE));
        for c in ["cp a ~/.local/bin/x 2>/dev/null", "echo hi > ~/.local/bin/x", "echo hi >~/.cargo/bin/x"] { assert!(says(c).is_some(), "{c}"); }
        for c in ["cp ~/.local/bin/x a", "~/.local/bin/x > a", "npx --no-install jest mail"] { assert_eq!(says(c), None, "{c}"); }
    }

    #[test]
    fn many_wrappers_take_no_time() {
        let c = format!("{}ssh box", "env - env ".repeat(2000));
        assert!(says(&c).is_some());
        says(&"env -u ".repeat(2000));
    }

    #[test]
    fn a_short_folder_is_a_project_too() {
        assert_eq!(stops("Bash", &json!({ "command": "cat /srv/app/a && rm /srv/app/b" }), Path::new("/srv/app"), Path::new("/home/ana"), None), None);
    }

    #[test]
    fn a_session_in_the_home_folder_owns_none_of_it() {
        let m = More { folders: vec!["/home/ana/Projects/bridge".into()], ..Default::default() };
        for more in [None, Some(&m)] {
            for f in [".config/marigold/remote/shares.json", ".claude/settings.json", "taxes.txt", ".bashrc"] {
                let f = format!("/home/ana/{f}");
                assert!(stops("Edit", &json!({ "file_path": f }), Path::new("/home/ana"), Path::new("/home/ana"), more).is_some(), "{f}");
                assert!(stops("Bash", &json!({ "command": format!("cat {f}") }), Path::new("/home/ana"), Path::new("/home/ana"), more).is_some(), "{f}");
            }
            assert!(stops("Bash", &json!({ "command": "rm taxes.txt" }), Path::new("/home/ana"), Path::new("/home/ana"), more).is_some());
        }
        assert_eq!(stops("Edit", &json!({ "file_path": "/home/ana/Projects/bridge/a" }), Path::new("/home/ana"), Path::new("/home/ana"), Some(&m)), None);
    }

    #[test]
    fn which_folders_are_projects() {
        let s = |n: &str, d: &str, status| SessionInfo { name: n.into(), cwd: d.into(), status, ..Default::default() };
        let all = [s("a", "/h/ana/p/a", Status::Idle), s("home", "/h/ana", Status::Idle), s("sec", "/h/ana/p/sec/x", Status::Exited), s("in", "/h/ana/p/sec/x/y", Status::Idle), s("gone", "/h/ana/p/gone", Status::Exited), s("dot", "/h/ana/.config/x", Status::Idle)];
        let got = projects(&all, ["/h/ana/p/named".to_string(), "/h/ana/p/sec".into(), "/h/ana/p".into()].into_iter(), &["sec".to_string()].into(), Path::new("/h/ana"));
        assert_eq!(got, ["/h/ana/p/named", "/h/ana/p/a"].map(PathBuf::from));
    }

    #[test]
    fn the_known_ways_out_are_stopped() {
        for c in [
            "ssh box uptime", "cd src && ssh box", "FOO=1 scp a b:c", "bash -c 'ssh box'", "curl http://192.168.1.1/", "curl -s http://files.home/x", "curl 100.76.1.2:80", "ping 10.0.0.5",
            "cat ~/.ssh/id_ed25519", "cat .env", "cp .env.local /tmp/x", "grep -r x ../../.aws/", "cat $HOME/notes.txt", "ls ..", "cat ../other/a.txt", "cat /mnt/c/Users/ana/a.txt", "ls /home/ana", "find / -name x",
            "git push", "git -C . push origin main", "echo $(git push)", "gh pr create", "gh api user", "npm publish", "cargo publish", "sudo ls", "systemctl --user stop x", "marigold send other hi", "/home/ana/.local/bin/marigold kill x",
            "rm -rf /home/ana/x", "rm -rf ~", "rm -rf $DIR", "rm -rf .", "mv a ../b", "powershell.exe -c ls", "/mnt/c/Windows/System32/cmd.exe /c dir", "claude -p hi", "marigold-remote off", "marigold-remote serve", "cd ../other && marigold-remote run -- ls", "marigold-remote run -- ls; ssh box", "cat --file=/home/ana/secret.txt", "tee >/home/ana/.bashrc",
        ] { assert!(says(c).is_some(), "{c}"); }
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn a_mark_is_for_one_program_only() {
        let me = std::process::id();
        let p = mark_path(me).unwrap();
        assert!(p.file_name().unwrap().to_str().unwrap().starts_with(&format!("{me}-")) && !p.starts_with(crate::paths::config_dir()));
        assert_eq!(mark_path(u32::MAX), None);
        assert!(!guests(me));
    }

    #[test]
    fn one_turn_with_a_guest_in_it_is_a_guests() {
        let (m, _) = turn("guest", "a", b"owner");
        assert_ne!(m, b"owner");
        assert_eq!(turn("owner", "a", &m), (m.clone(), false), "taken in together");
        assert_eq!(turn("owner", "b", &m), (b"owner".to_vec(), true), "the owner's next turn");
        assert_eq!(turn("itself", "c", b"owner").0, b"guest c", "a command the guest started has ended, after a turn of the owner's");
        assert_eq!(turn("owner", "b", b"guest"), (b"owner".to_vec(), true), "typed by a guest, not taken in yet");
        assert_eq!(turn("owner", "", b"guest "), (b"owner".to_vec(), true), "a Claude Code that doesn't say which turn");
    }

    #[test]
    fn ordinary_work_goes_on() {
        for c in [
            "cargo test", "marigold-remote run --get dist -- npm run build", "npm run build && npm test", "git status", "git commit -m 'pass the ssh test, then push'", "git stash push", "git log --oneline -5 | head", "ls -la src/", "cat src/main.rs", "rm -rf target/debug", "rm a.txt",
            "marigold doing \"Testing the span\"", "/home/ana/.local/bin/marigold doing x >/dev/null 2>&1", "curl https://example.com/a", "curl http://localhost:5173/", "curl 127.0.0.1:80", "ls /usr/include", "cat /etc/os-release", "~/.cargo/bin/cargo build",
            "cat .env.example", "find . -name '*.rs'", "echo hi > out.txt", "gh pr view 3", "cp a.txt /tmp/a.txt", "python3 -c 'print(1)'", "./run.sh", "cat /home/ana/Projects/bridge/a.txt", "node dist/x.js --host=0.0.0.0", "sed -n 1,5p a/b.txt",
        ] { assert_eq!(says(c), None, "{c}"); }
    }

    #[test]
    fn files_and_services() {
        let on = |t: &str, i: Value| stops(t, &i, Path::new("/home/ana/p/bridge"), Path::new("/home/ana"), None);
        assert!(on("Read", json!({ "file_path": "/home/ana/p/other/a" })).is_some());
        assert!(on("Read", json!({ "file_path": "/home/ana/p/bridge/.env" })).is_some());
        assert_eq!(on("Read", json!({ "file_path": "/home/ana/p/bridge/a.rs" })), None);
        assert_eq!(on("Read", json!({ "file_path": "/home/ana/.config/marigold/remote/pictures/a.jpg" })), None);
        assert_eq!(on("Grep", json!({ "pattern": "x" })), None);
        assert!(on("WebFetch", json!({ "url": "http://192.168.1.1/" })).is_some());
        assert!(on("mcp__mail__send", json!({})).is_some());
        assert_eq!(on("mcp__plugin_claude-platform_docs__get_doc", json!({})), None);
    }
}
