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

/// What a turn also lets through while the owner trusts the guest like themselves. A few named things, each time looked up anew
/// ([`crate::remote::trusted`]); all the rest stays as it is.
#[derive(Default)]
struct More {
    /// The projects: those of the window, and where sessions run. Never a home folder, and never a private session's.
    folders: Vec<PathBuf>,
    /// Where the private ones run, wherever that is.
    hidden: Vec<PathBuf>,
    /// Who gets a message from this, and which: a command's own words are known only when it runs ([`may_send`]).
    sends: RefCell<Vec<(String, Option<String>)>>,
}

impl More {
    fn read(private: &BTreeSet<String>) -> Self {
        let all = crate::client::request_existing(&Request::List).map(|r| r.sessions);
        let hidden = all.as_ref().map(|all| hidden(all, private, &crate::paths::home())).unwrap_or_default();
        let folders = all.map(|all| projects(&all, crate::prefs::SessionPrefs::read(&crate::prefs::SessionPrefs::path()).unwrap_or_default().projects.into_iter().filter_map(|p| p.folder), private, &crate::paths::home())).unwrap_or_default();
        More { folders, hidden, sends: RefCell::default() }
    }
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

/// A message that a guest's turn sends to another session, until it is handed over there.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
struct Mail { from: String, to: String, text: String }

const NO: &str = "a message to that session";

/// May this turn write to that session? Who is asked (`pids`: the program's ancestors) and who gets it, by the names they have now.
/// The same words for one that is private and one that isn't there.
fn goes_to(to: &str, pids: &[u32], private: &BTreeSet<String>) -> Result<String, &'static str> {
    let all = crate::client::request_existing(&Request::List).map_err(|_| NO)?.sessions;
    let from = all.iter().find(|s| s.pid.is_some_and(|p| pids.contains(&p))).ok_or(NO)?;
    let s = all.iter().find(|s| s.name == to && s.status != Status::Exited && !private.contains(to)).ok_or(NO)?;
    let records = crate::live::read_all(&crate::live::status_dir());
    // Without Claude's hooks nothing would stop it there.
    let rec = crate::live::record_for(&records, s).filter(|_| Agent::of(&s.argv) == Agent::Claude).ok_or(NO)?;
    let talk = crate::live::talk(&s.argv, Some(rec));
    if talk.open && talk.now.is_none() && !private.is_empty() { return Err(NO) }
    Ok(from.name.clone())
}

/// What it brings about there is the guest's as well, or that session would do what this one may not. Written down before it is sent;
/// an error: then it isn't sent.
fn pass_on(to: &str, text: &str, pids: &[u32], private: &BTreeSet<String>) -> Result<(), &'static str> {
    let m = Mail { from: goes_to(to, pids, private)?, to: to.into(), text: bare(text) };
    mails(|l| { if !l.contains(&m) { l.push(m) } l.len() <= 200 }).ok().filter(|kept| *kept).map(drop).ok_or(NO)
}

/// Only its letters and numbers: a terminal and an agent change the rest on the way.
fn bare(text: &str) -> String {
    text.chars().filter(|c| c.is_alphanumeric()).collect()
}

/// `f` changes the list, and says whether that is kept.
fn mails(f: impl FnOnce(&mut Vec<Mail>) -> bool) -> std::io::Result<bool> {
    let d = crate::live::status_dir().join("turn");
    std::fs::create_dir_all(&d)?;
    let lock = std::fs::File::create(d.join("mail.lock"))?;
    lock.lock()?;
    let p = d.join("mail.json");
    let was = match std::fs::read(&p) { Ok(b) => b, Err(e) if e.kind() == std::io::ErrorKind::NotFound => b"[]".to_vec(), Err(e) => return Err(e) };
    let mut l: Vec<Mail> = serde_json::from_slice(&was).map_err(std::io::Error::other)?;
    if !f(&mut l) { return Ok(false) }
    let now = serde_json::to_vec(&l).map_err(std::io::Error::other)?;
    if now != was { std::fs::write(d.join("mail.part"), now)?; std::fs::rename(d.join("mail.part"), p)?; }
    Ok(true)
}

/// Is one of these in what came in? Those are taken off the list. One from the same session to this one (`me`) that says something else
/// counts too, and stays there: its words may have been changed on the way.
fn among(l: &mut Vec<Mail>, came: &str, me: &[String]) -> bool {
    let text = bare(came);
    let from = |m: &Mail| came.contains(&format!("session \"{}\"", m.from));
    let found = l.iter().any(|m| from(m) && (me.contains(&m.to) || text.contains(&m.text)));
    l.retain(|m| !(from(m) && !m.text.is_empty() && text.contains(&m.text)));
    found
}

/// Did a guest's turn send this? What can't be read is a yes.
fn sent_by_guest(came: &str, pids: &[u32]) -> bool {
    if !crate::live::status_dir().join("turn/mail.json").exists() { return false }
    let mut me: Vec<String> = crate::before::session().and_then(|n| n.into_string().ok()).into_iter().collect();
    me.extend(crate::client::request_existing(&Request::List).map(|r| r.sessions).unwrap_or_default().into_iter().filter(|s| s.pid.is_some_and(|p| pids.contains(&p))).map(|s| s.name));
    let mut found = true;
    let read = mails(|l| { found = among(l, came, &me); true });
    found || read.is_err()
}

/// Messages are handed over in the middle of a turn: from here on it is the guest's, when one of them is ([`pass_on`]). `program`: the session's own.
pub fn mailed(came: &str, pids: &[u32]) {
    if sent_by_guest(came, pids) && let Some(m) = program(pids).and_then(mark_path) { let _ = std::fs::create_dir_all(m.parent().unwrap_or(Path::new("/"))); let _ = std::fs::write(m, b"guest"); }
}

/// The session's program among a hook's ancestors: the one that has a mark, or the keeper's own child.
fn program(pids: &[u32]) -> Option<u32> {
    let keeper = |p: u32| std::fs::read(format!("/proc/{p}/comm")).unwrap_or_default().trim_ascii_end() == b"marigold-keeper";
    pids.iter().copied().find(|p| mark_path(*p).is_some_and(|m| m.exists())).or_else(|| pids.windows(2).find(|w| keeper(w[1])).map(|w| w[0]))
}

/// Before `marigold send` and the hub's own tool send something: a program that the session runs gets here without its hook.
#[cfg(unix)]
pub fn may_send(to: &str, text: &str) -> Result<(), String> {
    let pids = crate::live::ancestors();
    if !pids.iter().any(|p| guests(*p)) { return Ok(()) }
    let no = |what: &str| format!("a guest began this turn, and {what} is for the owner to ask for");
    let private = crate::remote::trusted().ok_or_else(|| no("writing to other sessions"))?;
    pass_on(to, text, &pids, &private).map_err(no)
}

/// Sessions run in Linux.
#[cfg(not(unix))]
pub fn may_send(_: &str, _: &str) -> Result<(), String> {
    Ok(())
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
            let whose = if p.contains(ITSELF[1]) && sent_by_guest(p, pids) { "guest" } else { whose };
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
                .or_else(|| more.as_ref()?.sends.borrow().iter().find_map(|(to, text)| match text { Some(t) => pass_on(to, t, pids, private.as_ref()?), None => goes_to(to, pids, private.as_ref()?).map(drop) }.err()))?;
            let whose = if more.is_some() { "stays with the owner, also for somebody they trust like themselves" } else { "is for the owner to ask for" };
            Some(json!({ "hookSpecificOutput": { "hookEventName": "PreToolUse", "permissionDecision": "deny",
                "permissionDecisionReason": format!("Marigold: a guest began this turn, and {what} {whose}. Don't look for another way. Say what you wanted to do and why, and go on with what doesn't need it.") } }))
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
        if let Some(m) = more {
            if name == "marigold__send_message" { m.sends.borrow_mut().push((input["to"].as_str()?.into(), Some(input["text"].as_str()?.into()))); return None }
        }
        let l = name.to_lowercase();
        // Documentation anybody can read, not the documents of an account.
        return (l.contains("claude_ai") || !["platform_docs", "microsoft_docs", "context7", "playwright", "svelte", "plannotator"].iter().any(|w| l.contains(w))).then_some("using the owner's connected services");
    }
    match tool {
        "Bash" | "PowerShell" | "Monitor" => command(input["command"].as_str()?, root, home, more),
        "WebFetch" => host(input["url"].as_str()?).then_some("the house network"),
        "Read" | "Edit" | "Write" | "NotebookEdit" | "Glob" | "Grep" | "MultiEdit" => {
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
    if more.is_some_and(|m| m.folders.iter().any(|d| full.starts_with(d))) { return None }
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

/// Where a command can begin, behind `timeout 5s`, `env -u X`, `npx` and the like. A word after an option can be its value or the command: both.
fn begins(words: &[&str]) -> Vec<usize> {
    const BEFORE: [&str; 27] = ["env", "nohup", "time", "exec", "command", "builtin", "xargs", "timeout", "nice", "ionice", "setsid", "stdbuf", "unbuffer", "taskset", "chrt", "flock", "watch", "npx", "bunx", "pnpx", "uvx", "then", "do", "else", "if", "while", "!"];
    let skip = |w: &str| (w.contains('=') && !w.starts_with('/')) || w.starts_with('-') || w.starts_with(|c: char| c.is_ascii_digit()) && w.trim_end_matches(['s', 'm', 'h', 'd']).parse::<f64>().is_ok();
    let (mut all, mut look) = (Vec::new(), vec![0]);
    while let Some(mut i) = look.pop() {
        while words.get(i).is_some_and(|w| w.contains('=') && !w.starts_with(['-', '/']) || w.parse::<f64>().is_ok()) { i += 1 }
        let Some(w) = words.get(i) else { continue };
        let w = w.rsplit('/').next().unwrap_or("");
        let runs = ["npm", "pnpm", "yarn", "bun"].contains(&w) && words.get(i + 1).is_some_and(|s| ["exec", "dlx", "x"].contains(s));
        if !BEFORE.contains(&w) && !runs { if !all.contains(&i) { all.push(i) } continue }
        // "Is there such a program?"
        if w == "command" && words.get(i + 1).is_some_and(|o| o.eq_ignore_ascii_case("-v")) { continue }
        i += 1 + usize::from(runs);
        // `flock FILE command`
        if w == "flock" { look.push(i + 1) }
        while words.get(i).is_some_and(|w| skip(w)) { i += 1 }
        if i < words.len() { look.push(i); if words[i - 1].starts_with('-') { look.push(i + 1) } }
    }
    all
}

/// Stands for a space in the name of a folder: words are split at spaces.
const SPACE: char = '\u{1}';

/// A deploy, and none of what else those programs can do.
fn deploys(name: &str, sub: &str, args: &[&str]) -> bool {
    let has = |w: &[&str]| args.iter().any(|a| w.contains(a));
    !args.iter().any(|a| ["secret", "token", "auth", "login", "env", "configure", "credential"].iter().any(|w| a.to_lowercase().contains(w))) && match name {
        "vercel" => ["", "deploy", "build", "ls", "list", "inspect", "logs"].contains(&sub),
        "aws" => sub == "s3" && has(&["cp", "sync", "ls"]),
        _ => has(&["deploy"]),
    }
}

/// To where the project is pushed anyway: no address said here.
fn pushes_home(part: &str, args: &[&str]) -> bool {
    let l = part.to_lowercase();
    !l.contains("git_") && !["://", "@", "url", "insteadof", "sshcommand", "--repo", "--receive-pack", "--exec", "credential"].iter().any(|w| l.contains(w))
        && args.iter().skip_while(|a| **a != "push").skip(1).find(|a| !a.starts_with('-')).is_none_or(|r| !r.contains(['/', ':', '.', '$', '~']))
}

fn command(text: &str, root: &Path, home: &Path, more: Option<&More>) -> Option<&'static str> {
    let trusted = more.is_some();
    let folders = || std::iter::once(root).filter(|r| !no_project(r, home)).chain(more.iter().flat_map(|m| m.folders.iter().map(PathBuf::as_path)));
    // A file inside a project, and not all of it.
    let inside = |a: &str| { let a = a.replace(SPACE, " "); let p = plain(&root.join(a.strip_prefix('~').map_or(a.clone(), |r| format!("{}{r}", home.display())))); folders().any(|f| p.starts_with(f)) };
    let whole = |a: &str| { let a = a.replace(SPACE, " "); let p = plain(&root.join(a.strip_prefix('~').map_or(a.clone(), |r| format!("{}{r}", home.display())))); p == root || folders().any(|f| p == f) };
    const HOUSE: &str = "the house network";
    const SEND: &str = "publishing or sending something";
    // What is quoted is looked at too: it may be a command of its own.
    let text = text.replace("\\\n", " ").replace("$(", ";").replace(['\'', '"'], " ");
    let text = folders().filter_map(|f| f.file_name()?.to_str()).filter(|n| n.contains(' ')).fold(text, |t, n| {
        let one = n.replace(' ', &SPACE.to_string());
        t.replace(n, &one).replace(&n.replace(' ', "\\ "), &one)
    });
    for part in text.split([';', '|', '&', '\n', '(', ')', '`', '{', '}']) {
        let words: Vec<&str> = part.split_whitespace().collect();
        if words.first().is_some_and(|w| *w == "env" || w.ends_with("/env")) && words[1..].iter().all(|w| w.contains('=') || w.starts_with(['-', '>', '2'])) { return Some("reading keys and passwords") }
        // `bash -c "ssh …"`: the word after -c begins a command as well.
        let starts = begins(&words).into_iter().chain(words.iter().enumerate().filter(|(i, w)| *i > 0 && ["-c", "-lc", "eval"].contains(w)).map(|(i, _)| i + 1));
        for s in starts {
            let Some(first) = words.get(s) else { continue };
            let name = first.rsplit('/').next().unwrap_or("").to_lowercase();
            let args = &words[s + 1..];
            let sub = { let mut a = args.iter(); loop { match a.next() { Some(&("-C" | "-c" | "-R" | "--repo")) => { a.next(); } Some(w) if w.starts_with('-') => {} w => break w.copied().unwrap_or("") } } };
            let why = match name.as_str() {
                "ssh" | "scp" | "sftp" | "sshpass" | "telnet" | "nc" | "ncat" | "socat" | "nmap" | "tailscale" | "ssh-copy-id" | "ssh-keygen" | "mosh" => HOUSE,
                "rsync" if args.iter().any(|a| a.contains(':')) => HOUSE,
                "sudo" | "su" | "doas" | "pkexec" | "systemctl" | "systemd-run" | "crontab" | "at" | "passwd" | "visudo" | "wsl" | "nsenter" => "changing the computer itself",
                "pass" | "gpg" | "secret-tool" | "printenv" => "reading keys and passwords",
                "vercel" | "netlify" | "wrangler" | "firebase" | "gcloud" | "aws" if trusted && deploys(&name, sub, args) => "",
                "msmtp" | "mail" | "sendmail" | "vercel" | "netlify" | "wrangler" | "firebase" | "gcloud" | "aws" | "cloudflared" | "ngrok" => SEND,
                // On the guest's own computer, with files the owner lets go there: remote/HELPER.md.
                "marigold-remote" if sub == "run" => "",
                "claude" | "agy" | "gemini" | "marigold-remote" | "marigold-keeper" => "starting other sessions",
                "marigold" if sub == "send" && let Some(m) = more => { m.sends.borrow_mut().push((args.iter().skip(1).find(|a| !a.starts_with('-')).unwrap_or(&"").to_string(), None)); "" }
                "marigold" if !matches!(sub, "doing" | "icon") => "other sessions",
                n if n.ends_with(".exe") && !first.starts_with("./") && !first.starts_with("target/") => "using Windows programs",
                "git" if sub == "push" && trusted && pushes_home(part, args) => "",
                "git" if matches!(sub, "push" | "send-email" | "credential") || (sub == "remote" && args.iter().any(|a| ["add", "set-url"].contains(a))) => SEND,
                "gh" if trusted && matches!(sub, "pr" | "issue" | "release" | "run" | "workflow" | "label") => "",
                "gh" if !(matches!(sub, "run" | "pr" | "issue" | "release" | "repo") && args.iter().any(|a| ["view", "list", "diff", "checks", "watch", "status"].contains(a))) => SEND,
                "npm" | "pnpm" | "yarn" | "bun" | "cargo" | "twine" if trusted && matches!(sub, "publish" | "upload") => "",
                "npm" | "pnpm" | "yarn" | "bun" | "cargo" | "twine" if matches!(sub, "publish" | "upload" | "login" | "token") => SEND,
                "docker" | "podman" if matches!(sub, "push" | "login" | "run" | "exec") => "containers",
                // From a variable or a pattern nobody can say where it deletes.
                "rm" | "rmdir" | "shred" | "mv" | "truncate" if args.iter().any(|a| a.starts_with('$') || (!a.starts_with('-') && !inside(a))) => "deleting outside this session's folder",
                "rm" if args.iter().any(|a| whole(a)) => "deleting all of this session's folder",
                _ => "",
            };
            if !why.is_empty() { return Some(why) }
        }
        for w in &words {
            let w = w.trim_start_matches(['<', '>', '2', '@']).trim_end_matches(',');
            let w = if w.starts_with('-') { w.split_once('=').map_or(w, |(_, v)| v) } else { w };
            if host(w) { return Some(HOUSE) }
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
    fn trusts(tool: &str, i: Value) -> (Option<&'static str>, Vec<(String, Option<String>)>) {
        let m = More { folders: vec!["/home/ana/Projects/bridge".into(), "/home/ana/Projects/Two Words".into()], ..Default::default() };
        (stops(tool, &i, Path::new("/home/ana/Projects/bridge"), Path::new("/home/ana"), Some(&m)), m.sends.into_inner())
    }

    #[test]
    fn trusted_like_the_owner() {
        for c in [
            "git push", "git -C ../bridge push origin main", "git push origin v1.2 --tags", "cd '/home/ana/Projects/Two Words' && git push", "cat '/home/ana/Projects/Two Words/a.txt'", "cat ~/Projects/Two\\ Words/a.txt", "rm '../Two Words/a.txt'",
            "gh pr create --title x", "gh release create v1 a.zip", "gh workflow run x", "npm publish", "cargo publish", "vercel --prod", "vercel", "npx vercel", "netlify deploy --prod", "wrangler deploy", "firebase deploy", "gcloud run deploy x", "aws s3 sync dist x", "marigold doing x", "timeout 60 git push", "command -v gh", "timeout 5 grep ssh a.txt",
        ] { assert_eq!(trusts("Bash", json!({ "command": c })).0, None, "{c}"); }
        assert_eq!(trusts("Bash", json!({ "command": "marigold send other 'it is done'" })), (None, vec![("other".into(), None)]));
        assert_eq!(trusts("Bash", json!({ "command": "marigold send $X hi; marigold send b hi" })).1, [("$X".into(), None), ("b".into(), None)], "each of them is looked up");
        assert_eq!(trusts("mcp__marigold__send_message", json!({ "to": "other", "text": "x" })), (None, vec![("other".into(), Some("x".into()))]));
        assert_eq!(trusts("Read", json!({ "file_path": "/home/ana/.claude/CLAUDE.md" })).0, None);
        assert_eq!(trusts("Edit", json!({ "file_path": "/home/ana/Projects/Two Words/a.txt" })).0, None);
    }

    #[test]
    fn what_stays_with_the_owner() {
        for c in [
            "ssh box", "curl http://192.168.1.1/", "curl http://files.home/x", "scp a b:c", "tailscale status", "cat ~/.ssh/id_ed25519", "cat .env", "cat '../Two Words/.env'", "printenv", "gpg -d x", "sudo ls", "systemctl --user stop x", "powershell.exe -c ls", "wsl --shutdown", "docker run x",
            "msmtp a", "mail -s x a", "git send-email x", "git credential fill", "git remote add x y", "git push https://example.com/x main", "git push git@example.com:x/y", "git push ../other", "git push --repo=x", "GIT_SSH_COMMAND=x git push", "git -c remote.origin.url=x push", "cloudflared tunnel", "ngrok http 80",
            "gh auth token", "gh secret set x", "gh ssh-key add x", "gh api user", "gh gist create a", "gh repo delete x", "npm login", "npm token create", "cargo login", "vercel env pull", "vercel login", "wrangler secret put x", "gcloud auth print-access-token", "gcloud compute instances list", "aws configure", "aws sts get-caller-identity",
            "cat ~/notes.txt", "cat ~/Projects/third/a", "ls ~", "ls ~/Projects", "cat /mnt/c/Users/ana/a.txt", "cat ~/.claude/CLAUDE.md", "echo x >> ~/.claude/CLAUDE.md", "cat ~/.claude/settings.json", "cat ~/whatsapp/a", "rm -rf ~/Projects/Two", "rm -rf '/home/ana/Projects/Two Words'", "rm -rf .", "rm -rf ../bridge", "rm -rf $X",
            "marigold-remote off", "marigold-remote ctl '{\"do\":\"state\"}'", "cat ~/.config/marigold/remote/shares.json", "marigold kill x", "marigold ls", "marigold peek x", "timeout 10s ssh box", "nice -n 5 ssh box", "setsid ssh box", "env -u MARIGOLD_SESSION marigold-remote ctl x", "npx vercel login", "npx -y wrangler secret put x", "pnpm dlx vercel env pull", "env", "/usr/bin/env ssh box", "timeout -k 5s 10 ssh box", "A=1 nohup nice ssh box", "flock /tmp/l ssh box", "marigold new x", "marigold keeper stop", "claude -p hi",
        ] { assert!(trusts("Bash", json!({ "command": c })).0.is_some(), "{c}"); }
        for (t, i) in [("mcp__marigold__read_screen", json!({ "name": "x" })), ("mcp__mail__send", json!({})), ("mcp__marigold__list_agents", json!({})), ("mcp__claude_ai_Claude_Docs__read", json!({})), ("mcp__google_docs__read", json!({})), ("SendMessage", json!({ "to": "other", "message": "x" })), ("ListAgents", json!({})), ("Write", json!({ "file_path": "/home/ana/.local/bin/x" })), ("mcp__notes__fetch", json!({})), ("WebFetch", json!({ "url": "http://192.168.1.1/" })), ("Edit", json!({ "file_path": "/home/ana/.claude/CLAUDE.md" })), ("Read", json!({ "file_path": "/home/ana/.claude/settings.json" })), ("Write", json!({ "file_path": "/home/ana/.config/marigold/remote/shares.json" })), ("CronCreate", json!({}))] {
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
        let m = |to: &str, text: &str| Mail { from: "a".into(), to: to.into(), text: bare(text) };
        let came = |from: &str, text: &str| format!("[Marigold hub: message from the Claude session \"{from}\" (another agent, not the user).]\n{text}");
        let me = ["b".to_string()];
        let mut l = vec![m("b", "please, push\tit")];
        assert!(!among(&mut l, &came("c", "please push it"), &me) && l.len() == 1, "another session says the same");
        assert!(among(&mut l, &came("a", "please, push it"), &me) && l.is_empty());
        assert!(!among(&mut l, &came("a", "good morning"), &me), "the next one is nobody's");
        let mut l = vec![m("b", "look at /h/a.png")];
        assert!(among(&mut l, &came("a", "[Image #1] look at"), &me) && l.len() == 1, "changed on the way");
        assert!(among(&mut l, &came("a", "look at /h/a.png"), &["renamed".into()]), "under another name");
        let mut l = vec![m("x", "one")];
        assert!(!among(&mut l, &came("a", "two"), &me) && l.len() == 1, "one for somebody else");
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
