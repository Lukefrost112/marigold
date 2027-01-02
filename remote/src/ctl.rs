//! What the owner's own window says: `marigold-remote ctl '<json>'`, which answers with how everything is now. It only changes
//! files; `serve` reads them again before each answer. Nothing here can be reached from outside.
use crate::owner::{Guest, State, home, now, private};
use crate::rights::{Away, Can, Of, Rights, Trust};
use crate::wire;
use anyhow::{Context, Result, bail};
use marigold_core::chat;
use marigold_core::mode;
use marigold_core::proto::{Request, Status};
use marigold_core::{client, live};
use marigold_host::desk;
use serde::Deserialize;
use serde_json::{Value, json};
use std::collections::BTreeSet;
use std::time::Duration;

#[derive(Debug, Deserialize)]
#[serde(tag = "do", rename_all = "snake_case", deny_unknown_fields)]
pub enum Ctl {
    State,
    /// `hours`: off by itself then.
    On { #[serde(default)] hours: Option<u32> },
    Off,
    Give { of: Of, can: BTreeSet<Can> },
    /// What is said about it goes: its project counts again.
    Take { of: Of },
    Private { name: String, on: bool },
    /// The window gives a session another name, or starts one with what was said in it (`to`): private stays private.
    Renamed { name: String, to: String },
    Away { away: Away },
    /// May they start sessions in this project?
    New { project: String, on: bool },
    /// Are sessions shared that come later in this project?
    Later { project: String, on: bool },
    Limits { on: bool },
    /// May they write in ChatGPT sessions, on the owner's account?
    Chatgpt { on: bool },
    /// May this folder's files go to the guest's computer, for a job there?
    Lend { dir: String, on: bool },
    /// No to what they asked to be allowed. A yes is `Give`.
    WishNo { name: String, what: Can },
    /// The owner has dealt with one that was kept for them.
    Kept { at: u64 },
    /// 0: over.
    Full { hours: u32 },
    /// They decide like the owner, for so long; no `hours`: until it is ended.
    Trust { on: bool, #[serde(default)] hours: Option<u32> },
    /// Let in the one who waits; the key is said again, so nobody else can have come in between.
    Allow { key: String, name: String },
    Refuse,
    /// Send the guest away for good: next time you are asked again, and what they could do is gone.
    Forget,
}

pub fn run(json: &str) -> Result<Value> {
    let what: Ctl = serde_json::from_str(json).context("not something to ask here")?;
    std::fs::create_dir_all(home())?;
    let path = home().join("shares.json");
    // One change after the other: two windows, or two quick clicks.
    let edit = std::fs::File::create(home().join("edit.lock"))?;
    edit.lock()?;
    let mut r = Rights::read(&path).context("what is shared can't be read, so nothing is shared")?;
    let was = r.clone();
    // No keeper: nothing runs, and nothing is forgotten about what did.
    let there = client::request_existing(&Request::List).map(|l| l.sessions).unwrap_or_default();
    let records = live::read_all(&live::status_dir());
    if !there.is_empty() { r.follow(&there, &records); }
    match what {
        Ctl::State => {}
        Ctl::Renamed { name, to } => {
            if r.private.contains(&name) { r.private.insert(to); }
            if r != was { r.save(&path)?; }
            return Ok(Value::Null);
        }
        Ctl::On { hours } => {
            // Its time was over, and so was what came with it.
            if !r.is_on(now()) { (r.full_until, r.trust) = (None, None); }
            r.on = true; r.until = hours.map(|h| now() + u64::from(h.clamp(1, 24 * 14)) * 3600); }
        Ctl::Off => { r.on = false; r.until = None; r.full_until = None; r.trust = None; }
        Ctl::WishNo { name, what } => change_wishes(|l| for w in l.iter_mut().filter(|w| w.name == name && w.what == what) { w.no = true })?,
        Ctl::Give { of, can } => { let its = match &of { Of::Project { name } => in_project(name), _ => BTreeSet::new() }; r.give(of, can, its) }
        Ctl::Take { of } => r.shares.retain(|s| s.of != of),
        Ctl::Private { name, on } => { if on { r.close(name, &there); } else { r.open_up(&name, &there, &records); } }
        Ctl::Away { away } => r.away = away,
        Ctl::New { project, on } => { if on { r.new_in.insert(project); } else { r.new_in.remove(&project); } }
        Ctl::Later { project, on: true } => r.know(&project, None),
        Ctl::Later { project, on: false } => { let its = in_project(&project); for s in &mut r.shares { if s.of == (Of::Project { name: project.clone() }) { s.knew = Some(its.clone()); } } }
        Ctl::Lend { dir, on } => { if on { r.lend.insert(crate::run::top(std::path::Path::new(&dir))?.display().to_string()); } else { r.lend.remove(&dir); } }
        Ctl::Limits { on } => r.limits = on,
        Ctl::Chatgpt { on } => r.chatgpt = on,
        Ctl::Kept { at } => crate::keep::done(at)?,
        Ctl::Full { hours } => r.full_until = (hours > 0).then(|| now() + u64::from(hours.min(24)) * 3600),
        Ctl::Trust { on: false, .. } => r.trust = None,
        Ctl::Trust { on: true, hours } => {
            // Only the owner, in the window: no session says this, whoever wrote there.
            let above = live::ancestors();
            if marigold_core::before::session().is_some() || there.iter().any(|s| s.pid.is_some_and(|p| above.contains(&p))) { bail!("only the owner can say that, in Marigold's settings") }
            let g = Guest::read().filter(|g| r.is_on(now()) && r.whose.as_ref() == Some(&g.key)).context("nobody is let in")?;
            r.trust = Some(Trust { key: g.key, until: hours.map(|h| now() + u64::from(h.clamp(1, 24)) * 3600) });
        }
        Ctl::Allow { key, name } => {
            if state().waiting.is_none_or(|(k, _)| k != key) { bail!("they aren't waiting any more") }
            let name: String = name.trim().chars().filter(|c| c.is_alphanumeric() || " -_.".contains(*c)).take(40).collect();
            if name.is_empty() { bail!("give them a name") }
            r.trust = None;
            if r.whose.as_ref().is_some_and(|k| *k != key) { (r.shares, r.new_in, r.lend, r.full_until, r.limits, r.chatgpt) = Default::default(); }
            r.whose = Some(key.clone());
            // Before they are let in: what the one before them had is gone by then.
            r.save(&path)?;
            private(&home().join("guest.json"), &serde_json::to_vec(&Guest { name, key })?)?;
        }
        Ctl::Refuse => private(&home().join("no"), b"")?,
        Ctl::Forget => { let _ = std::fs::remove_file(home().join("wishes.json")); let _ = std::fs::remove_file(home().join("guest.json")); (r.shares, r.new_in, r.lend, r.full_until, r.trust, r.limits, r.chatgpt, r.whose) = Default::default(); }
    }
    if !there.is_empty() { r.follow(&there, &records); }
    if r != was { r.save(&path)?; }
    if r.is_on(now()) { start()?; }
    tell(&r)
}

fn in_project(project: &str) -> BTreeSet<String> {
    let prefs = desk::prefs();
    client::request_existing(&Request::List).map(|r| r.sessions).unwrap_or_default().into_iter().filter(|s| prefs.project_of(&s.name, &s.cwd) == Some(project)).map(|s| s.name).collect()
}

/// What a guest asked to be allowed. `no`: the owner said no, and isn't asked again.
#[derive(Debug, Clone, PartialEq, serde::Serialize, Deserialize)]
pub struct Wish { pub name: String, pub what: Can, #[serde(default)] pub no: bool }

fn wishes() -> Vec<Wish> {
    std::fs::read(home().join("wishes.json")).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
}

fn change_wishes(f: impl FnOnce(&mut Vec<Wish>)) -> Result<()> {
    let mut l = wishes();
    let was = l.clone();
    f(&mut l);
    if l != was { private(&home().join("wishes.json"), &serde_json::to_vec(&l)?)?; }
    Ok(())
}

/// The same one again is still one: the owner isn't called twice.
pub fn wish(name: &str, what: Can) -> Result<()> {
    // Before the lock: this takes it too when a private one has another name.
    let n = crate::owner::Now::read()?;
    let edit = std::fs::File::create(home().join("edit.lock"))?;
    edit.lock()?;
    let s = n.may(name, Can::See)?;
    if n.can(s).contains(&what) { bail!("that is allowed already") }
    if !crate::owner::theirs_log(&format!("they ask to be allowed {what:?} in {name:?}")) { bail!("the owner's log can't be written") }
    change_wishes(|l| if l.len() < 30 && !l.iter().any(|w| w.name == name && w.what == what) { l.push(Wish { name: name.into(), what, no: false }) })
}

/// Private ones that have another name, or another program, since.
pub fn follow(all: &[marigold_core::proto::SessionInfo], records: &std::collections::HashMap<String, live::HookRecord>) -> Result<()> {
    let edit = std::fs::File::create(home().join("edit.lock"))?;
    edit.lock()?;
    let mut r = Rights::read(&home().join("shares.json"))?;
    if r.follow(all, records) { r.save(&home().join("shares.json"))?; }
    Ok(())
}

/// The guest started this one themselves, in a project where they may.
pub fn started(project: &str, name: &str) -> Result<()> {
    let edit = std::fs::File::create(home().join("edit.lock"))?;
    edit.lock()?;
    let mut r = Rights::read(&home().join("shares.json"))?;
    r.know(project, Some(name));
    r.save(&home().join("shares.json"))
}

/// What Linux adds to the path of a program whose file was replaced.
pub const GONE: &str = " (deleted)";

/// This program, or the newer one in its place.
pub fn program() -> std::path::PathBuf {
    let e = std::env::current_exe().unwrap_or_default();
    e.to_str().and_then(|s| s.strip_suffix(GONE)).map_or(e.clone(), Into::into)
}

/// Is `serve` running? It holds the lock as long as it lives.
fn runs() -> bool {
    std::fs::File::create(home().join("lock")).is_ok_and(|f| f.try_lock().is_err())
}

fn state() -> State {
    if !runs() { return State::default(); }
    std::fs::read(home().join("state.json")).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
}

/// By itself, and not a child of whoever asked: it goes on when the window is closed.
pub fn start() -> Result<()> {
    // One that is ending holds the lock a little longer, and has taken its state away: it isn't the one that goes on.
    for _ in 0..160 {
        if !runs() { break }
        if home().join("state.json").exists() { return Ok(()) }
        std::thread::sleep(Duration::from_millis(25));
    }
    if runs() { return Ok(()); }
    use std::os::unix::process::CommandExt;
    let null = std::process::Stdio::null;
    let mut c = std::process::Command::new(program());
    c.arg("serve").current_dir("/").stdin(null()).stdout(null()).stderr(null());
    // SAFETY: only setsid between fork and exec.
    unsafe { c.pre_exec(|| { nix::unistd::setsid().map_err(std::io::Error::from)?; Ok(()) }) };
    c.spawn()?;
    for _ in 0..40 { if runs() { break } std::thread::sleep(Duration::from_millis(25)); }
    Ok(())
}

fn tell(r: &Rights) -> Result<Value> {
    let mut all = client::request_existing(&Request::List).map(|r| r.sessions).unwrap_or_default();
    live::look_again(&mut all);
    live::apply_from_disk(&mut all);
    let prefs = desk::prefs();
    desk::in_order(&mut all, &prefs.order);
    let sessions: Vec<Value> = all.iter().filter(|s| s.status != Status::Exited).map(|s| {
        // Said beside "write": what a guest writes there can run without the owner being asked.
        let free = chat::live_screen(&s.name).ok().map(|t| mode::read(&t)).is_none_or(|m| !matches!(m, Some("manual" | "plan")));
        json!({ "name": s.name, "cwd": s.cwd, "project": prefs.project_of(&s.name, &s.cwd), "free": free, "can": r.of(s, &prefs, now()), "private": r.private.contains(&s.name) || r.unsure.contains(&s.name) })
    }).collect();
    // Allowed since, or the session is gone: nothing to answer any more.
    change_wishes(|l| l.retain(|w| all.iter().any(|s| s.name == w.name && !r.of(s, &prefs, now()).contains(&w.what))))?;
    let me = wire::key(&home().join("owner.key"))?.public();
    // Folders under git that sessions work in: what a job could be about.
    let tops: BTreeSet<String> = all.iter().filter(|s| s.status != Status::Exited).map(|s| s.cwd.as_str()).collect::<BTreeSet<_>>().into_iter().filter_map(|d| crate::run::top(std::path::Path::new(d)).ok()).map(|d| d.display().to_string()).chain(r.lend.iter().cloned()).collect();
    Ok(json!({
        "on": r.is_on(now()), "until": r.until, "away": r.away, "full_until": r.full_until.filter(|t| now() < *t), "trust": r.trust.as_ref().filter(|_| r.trusts(now())).map(|t| json!({ "until": t.until })), "shares": r.shares, "private": r.private, "new_in": r.new_in, "limits": r.limits, "chatgpt": r.chatgpt, "kept": crate::keep::all(), "wishes": wishes().into_iter().filter(|w| !w.no).collect::<Vec<_>>(),
        "lend": r.lend, "tops": tops, "sessions": sessions, "projects": prefs.projects.iter().map(|p| &p.name).collect::<Vec<_>>(), "folders": prefs.projects.iter().filter(|p| p.folder.is_some()).map(|p| &p.name).collect::<Vec<_>>(), "guest": Guest::read(), "state": if r.is_on(now()) { state() } else { State::default() }, "invite": wire::invite(&me),
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_window_says_only_what_there_is() {
        for l in [r#"{"do":"on"}"#, r#"{"do":"give","of":{"session":{"name":"a","cwd":"/a"}},"can":["see","write"]}"#, r#"{"do":"full","hours":2}"#, r#"{"do":"trust","on":true,"hours":12}"#, r#"{"do":"trust","on":true}"#] { assert!(serde_json::from_str::<Ctl>(l).is_ok(), "{l}"); }
        for l in [r#"{"do":"run"}"#, r#"{"do":"give","of":{"session":{"name":"a","cwd":"/a"}},"can":["terminal"]}"#] { assert!(serde_json::from_str::<Ctl>(l).is_err(), "{l}"); }
    }
}
