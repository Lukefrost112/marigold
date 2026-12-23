//! "Go on, and keep the question": while the owner is away, what only they can answer is said no to for now, and kept for them.
//! Only in a turn that a guest began, and never a yes: nothing is let through by itself.
use crate::owner::{self, Now, home, keyboard, now, private, to_session, typed};
use crate::rights::{Away, Can};
use crate::show;
use anyhow::{Context, Result};
use marigold_core::proto::{Request, Status};
use marigold_core::{chat, client, guard};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::{Duration, Instant};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Kept {
    /// Unix seconds; also which one it is.
    pub at: u64,
    pub name: String,
    pub what: String,
}

fn path() -> PathBuf {
    home().join("kept.json")
}

pub fn all() -> Vec<Kept> {
    std::fs::read(path()).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
}

static FILE: Mutex<()> = Mutex::new(());

fn change(f: impl FnOnce(&mut Vec<Kept>)) -> Result<()> {
    let _one = FILE.lock().unwrap_or_else(|e| e.into_inner());
    let lock = std::fs::File::create(home().join("kept.lock"))?;
    lock.lock()?;
    let mut l = all();
    f(&mut l);
    private(&path(), &serde_json::to_vec(&l)?)
}

pub fn done(at: u64) -> Result<()> {
    change(|l| l.retain(|k| k.at != at))
}

const LATER: &str = "[Marigold: the owner is away and decides that later. This isn't a no for good, and not a yes either: don't look for another way to do it. \
Go on with what doesn't need it, and say at the end what is still open.]";

/// Every few seconds, while sharing is on.
pub fn look() {
    static SEEN: Mutex<Option<HashMap<String, (String, Instant)>>> = Mutex::new(None);
    let after = std::env::var("MARIGOLD_KEEP_AFTER").ok().and_then(|s| s.parse().ok()).unwrap_or(60);
    let Ok(n) = Now::read() else { return };
    if n.rights.away != Away::Go || !n.rights.is_on(now()) { return }
    let mut seen = SEEN.lock().unwrap_or_else(|e| e.into_inner());
    let seen = seen.get_or_insert_default();
    seen.retain(|name, _| n.all.iter().any(|s| s.name == *name && s.status == Status::Waiting));
    for s in n.all.iter().filter(|s| s.status == Status::Waiting && s.pid.is_some_and(guard::guests)) {
        let can = n.can(s);
        if !can.contains(&Can::Write) { continue }
        let Some(q) = chat::live_screen(&s.name).ok().and_then(|t| chat::question(&t)) else { continue };
        // The guest can answer it themselves.
        if show::question(&q, n.tool(s).as_deref(), &can).is_some() { continue }
        let first = seen.entry(s.name.clone()).or_insert_with(|| (q.text.clone(), Instant::now()));
        if first.0 != q.text { *first = (q.text.clone(), Instant::now()); }
        if first.1.elapsed() < Duration::from_secs(after) { continue }
        let r = later(&s.name, &s.activity, &q);
        owner::log(&format!("kept for the owner in {:?}: {}{}", s.name, words(&s.activity, &q), r.as_ref().err().map(|e| format!(" ({e:#})")).unwrap_or_default()));
        seen.remove(&s.name);
    }
}

/// Claude's own words can be only "Do you want to proceed?"; what it wants stands in the list.
fn words(wants: &str, q: &chat::Question) -> String {
    if wants.is_empty() || q.text.contains(wants) { q.text.clone() } else { format!("{wants}\n{}", q.text) }
}

fn later(name: &str, wants: &str, q: &chat::Question) -> Result<()> {
    let no = q.choices.iter().position(|c| { let l = c.label.trim().to_ascii_lowercase(); l == "no" || l.starts_with("no,") }).context("it has no \"No\", so it waits")?;
    // Written down first: what isn't kept is not refused either.
    let k = Kept { at: now(), name: name.into(), what: words(wants, q).chars().take(2000).collect() };
    change(|l| { while l.iter().any(|o| o.at == k.at) { l.iter_mut().filter(|o| o.at == k.at).for_each(|o| o.at -= 1); } l.push(k); if l.len() > 50 { l.remove(0); } })?;
    let _one = keyboard(name);
    chat::answer(q, no, || chat::live_screen(name), |k, a| typed(name, k, Some(a)))?;
    std::thread::sleep(Duration::from_millis(700));
    to_session(name)?;
    let Err(e) = client::request_existing(&Request::Input { name: name.into(), text: LATER.into(), enter: true, expect: None }) else { return Ok(()) };
    // Real Claude tells no hook about a "No", so a keeper of before 0.1.29 thinks it still asks. It has looked for unsent
    // text before it says so; whether something is open is read from the screen here.
    let screen = chat::live_screen(name)?;
    if !format!("{e:#}").contains("answer its question first") || chat::question(&screen).is_some() || chat::in_the_way(name, &screen).is_some() { return Err(e) }
    const NO: &str = "Interrupted · What should";
    typed(name, &String::from_utf8_lossy(&marigold_core::hub::paste_bytes(LATER)), Some(NO))?;
    std::thread::sleep(Duration::from_millis(400));
    typed(name, "\r", Some(NO))
}
