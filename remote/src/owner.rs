//! The owner's side. Everything a guest may do is decided here: the guest's program is somebody else's and can say anything.
//!
//! `serve` runs by itself, beside the keeper, while sharing is on. The owner's window changes files ([`crate::ctl`]) and this
//! reads them again before every answer; a crash here takes no session with it.
use crate::rights::{Away, Can, Rights};
use crate::{pages, show};
use crate::wire::{self, Act, Ask, Calm, Lines, Tell};
use anyhow::{Context, Result, bail};
use base64::Engine;
use iroh::endpoint::presets;
use iroh::{Endpoint, EndpointId};
use marigold_core::agent::Agent;
use marigold_core::chat::{self, ChatItem, Question, Tail};
use marigold_core::prefs::SessionPrefs;
use marigold_core::proto::{Request, SessionInfo, Status};
use marigold_core::{client, live, mode, paths, remote, transcript};
use marigold_host::{desk, files, work};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::{BTreeSet, HashMap, VecDeque};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, Instant};

pub fn home() -> PathBuf {
    paths::config_dir().join("remote")
}

/// The one guest there is. `key`: their computer.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Guest {
    pub name: String,
    pub key: String,
}

impl Guest {
    pub fn read() -> Option<Self> {
        serde_json::from_slice(&std::fs::read(home().join("guest.json")).ok()?).ok()
    }
}

/// What the owner's window shows; written by `serve`, gone when it ends.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct State {
    /// Unix seconds of the last sign of life: one that crashed says nothing any more.
    pub seen: u64,
    pub online: bool,
    pub here: bool,
    /// Unix seconds.
    pub since: Option<u64>,
    /// The session they have open.
    pub at: Option<String>,
    /// Somebody who wants in: (key, four words).
    pub waiting: Option<(String, String)>,
    /// How the guest's computer helps ([`crate::lend::Lend::told`]).
    #[serde(default)]
    pub helper: Option<Value>,
}

pub fn private(path: &Path, bytes: &[u8]) -> Result<()> {
    let part = path.with_extension("part");
    let _ = std::fs::remove_file(&part);
    let mut o = std::fs::OpenOptions::new();
    std::os::unix::fs::OpenOptionsExt::mode(&mut o, 0o600);
    o.write(true).create_new(true).open(&part)?.write_all(bytes)?;
    Ok(std::fs::rename(part, path)?)
}

fn tell_window(s: &State) {
    *LAST.lock().unwrap() = s.clone();
    alive();
}

static LAST: Mutex<State> = Mutex::new(State { seen: 0, online: false, here: false, since: None, at: None, waiting: None, helper: None });

fn alive() {
    let s = State { seen: now(), ..LAST.lock().unwrap().clone() };
    let _ = serde_json::to_vec(&s).map(|b| private(&home().join("state.json"), &b));
}

pub fn now() -> u64 {
    live::now_ms() / 1000
}

/// False: it isn't written down. Then nothing is done for a guest either.
pub fn log(what: &str) -> bool {
    // Nobody can push out what stands there with long lines, or with many ([`theirs_log`]).
    let short: String = what.chars().take(1000).map(|c| if c.is_control() { ' ' } else { c }).collect();
    let line = format!("{} {short}{}\n", now(), if short.len() < what.len() { "…" } else { "" });
    let p = paths::log_path().with_file_name("remote.log");
    static ONE: Mutex<()> = Mutex::new(());
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    if p.metadata().is_ok_and(|m| m.len() > 4_000_000) {
        for i in (1..9).rev() { let _ = std::fs::rename(p.with_extension(format!("log.{i}")), p.with_extension(format!("log.{}", i + 1))); }
        let _ = std::fs::rename(&p, p.with_extension("log.1"));
    }
    let mut o = std::fs::OpenOptions::new();
    std::os::unix::fs::OpenOptionsExt::mode(&mut o, 0o600);
    o.create(true).append(true).open(p).and_then(|mut f| f.write_all(line.as_bytes())).is_ok()
}

/// What a guest makes it write: 200 lines a minute. False, as for [`log`]: then it isn't done.
pub fn theirs_log(what: &str) -> bool {
    static LATELY: Mutex<VecDeque<Instant>> = Mutex::new(VecDeque::new());
    {
        let mut l = LATELY.lock().unwrap_or_else(|e| e.into_inner());
        while l.front().is_some_and(|t| t.elapsed() > Duration::from_secs(60)) { l.pop_front(); }
        if l.len() >= 200 { return false }
        l.push_back(Instant::now());
    }
    log(what)
}

/// Everything a decision needs, read fresh. What can't be read allows nothing.
pub(crate) struct Now {
    pub all: Vec<SessionInfo>,
    records: HashMap<String, live::HookRecord>,
    prefs: SessionPrefs,
    pub rights: Rights,
}

impl Now {
    pub fn read() -> Result<Self> {
        let mut all = client::request_existing(&Request::List)?.sessions;
        live::look_again(&mut all);
        let records = live::apply_from_disk(&mut all);
        let mut rights = Rights::read(&home().join("shares.json")).unwrap_or_default();
        if rights.follow(&all, &records) { crate::ctl::follow(&all, &records)?; }
        Ok(Now { all, records, prefs: desk::prefs(), rights })
    }

    /// For what this guest asked: nothing, once they were sent away or somebody else is the guest.
    pub fn of(guest: &Guest) -> Result<Self> {
        if Guest::read().is_none_or(|g| g.key != guest.key) { bail!("the owner sent you away") }
        Self::read()
    }

    pub fn may(&self, name: &str, what: Can) -> Result<&SessionInfo> {
        match self.rights.may(&self.all, &self.prefs, name, what, now()) {
            Err(e) => self.all.iter().find(|s| s.name == name && self.can(s).contains(&what)).ok_or(anyhow::Error::msg(e)),
            Ok(s) => Ok(s),
        }
    }

    pub fn can(&self, s: &SessionInfo) -> BTreeSet<Can> {
        let mut can = self.rights.of(s, &self.prefs, now());
        // Trusted: what it asks in their own turn is theirs to answer.
        if can.contains(&Can::Write) && self.rights.trusts(now()) && s.pid.is_some_and(marigold_core::guard::guests_turn) { can.extend([Can::Answer, Can::Approve]); }
        can
    }

    pub fn tool(&self, s: &SessionInfo) -> Option<String> {
        live::record_for(&self.records, s).and_then(|r| r.tool.clone())
    }

    fn list(&self) -> Value {
        let mut all = self.all.clone();
        desk::in_order(&mut all, &self.prefs.order);
        let mut projects: Vec<&str> = Vec::new();
        let rows: Vec<Value> = all.iter().filter_map(|s| {
            let can = self.can(s);
            if can.is_empty() { return None; }
            let project = self.prefs.project_of(&s.name, &s.cwd);
            if let Some(p) = project && !projects.contains(&p) { projects.push(p); }
            let w = if can.contains(&Can::Run) { work::of(s) } else { work::Work::default() };
            let files = can.contains(&Can::Files);
            Some(json!({
                "name": s.name, "cwd": if files { s.cwd.clone() } else { s.cwd.rsplit('/').next().unwrap_or("").into() }, "agent": Agent::of(&s.argv), "status": work::shown_status(s), "failed": marigold_core::live::failed(s), "asks": marigold_core::live::asks(s),
                // The command it asks about is for those who may say yes to it.
                "activity": if files || can.contains(&Can::Approve) { s.activity.clone() } else { String::new() },
                "note": s.note, "doing": s.doing, "tool": s.tool.as_deref().filter(|t| *t == "Agent"), "since_ms": s.since_ms, "agents": w.helpers.iter().filter(|h| h.ended.is_none()).count(), "work": w,
                "color": self.prefs.color(&s.name), "icon": self.prefs.icons.get(&s.name), "pinned": self.prefs.pinned.contains(&s.name), "project": project, "account": self.rights.account_shut(s).then_some("chatgpt"), "pages": pages::of(s, &can), "can": can,
            }))
        }).collect();
        for p in self.prefs.projects.iter().map(|p| &p.name) { if !projects.contains(&p.as_str()) && self.rights.new_folder(&self.all, &self.prefs, p, now()).is_some() { projects.push(p) } }
        json!({ "rows": rows, "projects": projects.iter().map(|p| json!({ "name": p, "folder": null, "new": self.rights.new_folder(&self.all, &self.prefs, p, now()).is_some() })).collect::<Vec<_>>(), "left": [], "error": null, "can_type": true, "limits": self.rights.limits.then(desk::limits) })
    }
}

fn chat_file(s: &SessionInfo, records: &HashMap<String, live::HookRecord>) -> Option<PathBuf> {
    let id = live::record_for(records, s).and_then(|r| r.session_id.clone()).or_else(|| Agent::conversation(&s.argv).map(str::to_string))?;
    transcript::file_of(Agent::of(&s.argv), &s.cwd, &id).filter(|p| p.is_file())
}

/// One at a time in a session's terminal.
pub(crate) fn keyboard(session: &str) -> std::sync::MutexGuard<'static, ()> {
    static ALL: Mutex<Option<HashMap<String, &'static Mutex<()>>>> = Mutex::new(None);
    let m: &'static Mutex<()> = ALL.lock().unwrap().get_or_insert_default().entry(session.into()).or_insert_with(|| Box::leak(Box::default()));
    m.lock().unwrap_or_else(|e| e.into_inner())
}

pub(crate) fn typed(name: &str, keys: &str, under: Option<&str>) -> Result<()> {
    client::request_existing(&Request::Input { name: name.into(), text: keys.into(), enter: false, expect: under.map(Into::into) }).map(drop)
}

pub(crate) fn to_session(name: &str) -> Result<()> {
    marigold_core::helpers::to_session(&mut marigold_core::helpers::Live(name))
}

/// The question that is open now, as this guest may see it, and as it is.
fn open_question(n: &Now, name: &str) -> Option<(Question, Question)> {
    let s = n.may(name, Can::See).ok()?;
    if s.status != Status::Waiting { return None; }
    let q = chat::question(&chat::live_screen(name).ok()?)?;
    Some((show::question(&q, n.tool(s).as_deref(), &n.can(s))?, q))
}

/// Does it reach the session's program? Those go one after the other.
fn reaches(what: &Act) -> bool {
    match what {
        Act::Say { .. } | Act::Answer { .. } | Act::AnswerText { .. } | Act::Interrupt {} | Act::Stop { .. } | Act::HelperSay { .. } | Act::Restart {} | Act::Mode { .. } => true,
        Act::Picture { .. } | Act::HelperChat { .. } | Act::Output { .. } | Act::File { .. } | Act::Get { .. } => false,
    }
}

/// One thing a guest asked for. Whether they may is asked here, each time, with what is true now.
fn act(g: &Guest, name: &str, what: Act) -> Result<Value> {
    let mut n = Now::of(g)?;
    n.may(name, Can::See)?;
    // It may have waited behind others for seconds: what was allowed before that says nothing.
    let _one = reaches(&what).then(|| keyboard(name));
    if _one.is_some() { n = Now::of(g)?; }
    let guest = g.name.as_str();
    let done = |r: Result<()>| r.map(|()| Value::Null);
    match what {
        Act::Say { text, pics, now: at_once } => {
            let s = n.may(name, Can::Write)?;
            // It can have finished meanwhile: then a message is just a message.
            let at_once = at_once && desk::may_send_now(s).is_none();
            if text.is_empty() && pics.is_empty() {
                if at_once { to_session(name)?; desk::send_now(name, "")?; }
                return Ok(Value::Null);
            }
            let mut text = remote::typed(guest, &text, n.rights.away == Away::Go, n.rights.trusts(now())).context("there is nothing in it")?;
            if pics.len() > 6 { bail!("six pictures at most") }
            for p in &pics {
                // Only what `Picture` made, by its bare name.
                let f = pictures().join(p);
                if p.contains(['/', '\\']) || p.starts_with('.') || !f.is_file() { bail!("no such picture") }
                if !text.contains(remote::PICTURES) { text += &format!("\n\n{}", remote::PICTURES); }
                text += &format!("\n{}", f.display());
            }
            // Nothing would hold their turn to its limits there. Its hooks say nothing before its first message.
            if Agent::of(&s.argv) == Agent::ChatGPT && live::record_for(&n.records, s).is_none() && !marigold_core::setup::codex_trusted() { bail!("its owner has to allow Marigold's hooks in ChatGPT first") }
            to_session(name)?;
            if let Some(why) = chat::in_the_way(name, &chat::live_screen(name)?) { bail!("{why}") }
            guest_turn(&n, name)?;
            if at_once { desk::send_now(name, &text)? } else { chat::say(name, &text)? }
            Ok(Value::Null)
        }
        Act::Picture { data } => {
            n.may(name, Can::Write)?;
            let b = base64::prelude::BASE64_STANDARD.decode(data).context("not a picture")?;
            let ext = desk::picture_ext(&b).context("not a picture")?;
            std::fs::create_dir_all(pictures())?;
            // The agent has them in its conversation; the files go after a week.
            for e in std::fs::read_dir(pictures())?.flatten() { if e.metadata().and_then(|m| m.modified()).is_ok_and(|t| t.elapsed().is_ok_and(|a| a > Duration::from_secs(7 * 86400))) { let _ = std::fs::remove_file(e.path()); } }
            if std::fs::read_dir(pictures())?.count() > 200 { bail!("too many pictures already") }
            let f = format!("{:x}-{:04x}.{ext}", live::now_ms(), std::hash::BuildHasher::hash_one(&std::hash::RandomState::new(), 0) & 0xffff);
            private(&pictures().join(&f), &b)?;
            Ok(json!(f))
        }
        Act::Answer { text, key, label } => {
            n.may(name, Can::See)?;
            let (seen, q) = open_question(&n, name).filter(|(s, _)| s.text == text).context("it isn't asking that any more")?;
            seen.choices.iter().find(|c| c.key == key && c.label == label).context("the owner has to choose that one")?;
            let i = q.choices.iter().position(|c| c.key == key && c.label == label).context("it isn't asking that any more")?;
            done(chat::answer(&q, i, || chat::live_screen(name), |k, a| typed(name, k, Some(a))))
        }
        Act::AnswerText { text, answer, label } => {
            n.may(name, Can::Answer)?;
            let (_, q) = open_question(&n, name).filter(|(s, _)| s.text == text).context("it isn't asking that any more")?;
            if show::asks(n.may(name, Can::Answer).ok().and_then(|s| n.tool(s)).as_deref(), &q) != show::Asks::Question { bail!("only the owner answers this one") }
            let answer = remote::plain(&answer).context("there is nothing in it")?;
            guest_turn(&n, name)?;
            let whose = if n.rights.trusts(now()) { "from the guest, whom the owner trusts like themselves" } else { "from the guest, not the owner" };
            let said = format!("({whose}) {}", answer.replace('\n', " "));
            done(match label {
                Some(l) => {
                    let i = q.choices.iter().position(|c| c.label == l).context("it isn't asking that any more")?;
                    chat::write_choice(&q, i, &said, || chat::live_screen(name), |k, a| typed(name, k, Some(a)))
                }
                None => chat::write_answer(&q, Some(&said), || chat::live_screen(name), |k, a| typed(name, k, Some(a))),
            })
        }
        Act::Interrupt {} => {
            let file = chat_file(n.may(name, Can::Write)?, &n.records);
            to_session(name)?;
            let Some(shown) = chat::stop(|| chat::live_screen(name), |k, a| typed(name, k, a))? else { return Ok(Value::Null) };
            live::note_stop(name);
            let back = chat::given_back(shown, file.as_deref());
            let letters = |s: &str| s.chars().filter(|c| c.is_alphanumeric()).collect::<String>();
            let marked = !back.known && back.shown.starts_with("[Pasted text #") && back.shown.find(']') == Some(back.shown.len() - 1);
            // As they wrote it, without the note before it. Only a mark for a paste, and nothing in the file yet: their window knows if it is theirs.
            let theirs = match &back.from {
                Some(f) => f.strip_prefix(chat::GUEST).filter(|f| letters(f) == letters(guest)).map(|_| back.text.clone()),
                None if marked => Some(back.shown.clone()),
                None => remote::read(&back.shown.split_whitespace().collect::<Vec<_>>().join(" ")).map(|(_, t)| remote::pictures(&t).0),
            };
            if theirs.is_none() && !back.known && !back.shown.contains("[Pasted text #") && !back.shown.strip_prefix('/').is_some_and(|c| !c.split_whitespace().next().unwrap_or("").contains('/')) {
                // The owner's, and written down nowhere else: it stays where it was. One that is in the chat doesn't, as every command is: the next would be added to it.
                typed(name, &format!("\x1b[200~{}\x1b[201~", back.shown.replace('\x1b', "")), None)?;
            }
            // What is another's they are told nothing about.
            Ok(theirs.map_or(Value::Null, |text| serde_json::json!({ "back": chat::Back { shown: text.clone(), text, from: None, cut: back.cut, known: back.known } })))
        }
        Act::Stop { what, of } => {
            let s = n.may(name, Can::Run)?;
            let which = match what.as_str() { "helper" => work::Which::Helper { id: of }, "flow" => work::Which::Flow { id: of }, "job" => work::Which::Job { id: of }, _ => bail!("no such thing") };
            done(work::stop(s, &which))
        }
        Act::HelperSay { of, text } => {
            n.may(name, Can::Write)?;
            let s = n.may(name, Can::Run)?;
            let text = remote::typed(guest, &text, true, n.rights.trusts(now())).context("there is nothing in it")?;
            guest_turn(&n, name)?;
            helpers_theirs(&n, name)?;
            done(work::say(s, &of, &text.replace('\n', " ")))
        }
        Act::HelperChat { of, fresh } => {
            n.may(name, Can::Files)?;
            let s = n.may(name, Can::Run)?;
            Ok(show::helper(desk::agent_chat(s, &of, fresh), &n.can(s))?)
        }
        Act::Output { of } => {
            n.may(name, Can::Files)?;
            Ok(serde_json::to_value(work::printed(n.may(name, Can::Run)?, &of))?)
        }
        Act::Restart {} => {
            n.may(name, Can::Write)?;
            n.may(name, Can::Run)?;
            done(desk::restart_in(name, Some("default")))
        }
        Act::File { path } => file(&n.may(name, Can::Files)?.cwd, &path),
        Act::Get { path } => {
            let real = shared(&n.may(name, Can::Files)?.cwd, &path)?;
            let long = real.metadata()?.len();
            if long > 6_000_000 { bail!("it is too big to send ({} MB)", long / 1_000_000) }
            Ok(json!({ "name": real.file_name().unwrap_or_default().to_string_lossy(), "data": base64::prelude::BASE64_STANDARD.encode(std::fs::read(&real)?) }))
        }
        Act::Mode { to } => {
            n.may(name, Can::Write)?;
            let s = n.may(name, Can::Run)?;
            // On its way there it passes the freer ones: nothing may run meanwhile.
            if s.status != Status::Idle { bail!("change the mode when it has finished") }
            to_session(name)?;
            let is = mode::read(&chat::live_screen(name)?).context("it doesn't say which mode it is in")?;
            let mut set = SET.lock().unwrap_or_else(|e| e.into_inner());
            let owners = set.get(name).filter(|(pid, _, last)| *pid == s.pid && *last == is).map_or(is, |(_, o, _)| *o);
            let to = match to { Calm::Plan => "plan", Calm::Manual => "manual", Calm::Edits if matches!(owners, "edits" | "auto" | "bypass") => "edits", Calm::Edits => bail!("the owner has it ask before it edits") };
            let got = mode::turn(Some(to), || chat::live_screen(name), |k, under| typed(name, k, Some(under)))?;
            set.insert(name.into(), (s.pid, owners, got.mode));
            if !got.found { bail!("it doesn't have that mode") }
            Ok(Value::Null)
        }
    }
}

/// session -> (its program, the mode the owner had it in, the one a guest put it in)
static SET: Mutex<std::collections::BTreeMap<String, (Option<u32>, &'static str, &'static str)>> = Mutex::new(std::collections::BTreeMap::new());

/// From here on the session's hook stops the known commands ([`marigold_core::guard`]).
pub(crate) fn guest_turn(n: &Now, name: &str) -> Result<()> {
    let pid = n.all.iter().find(|s| s.name == name).and_then(|s| s.pid).context("it doesn't run")?;
    marigold_core::guard::mark(pid).context("the owner's computer can't look after this turn")
}

/// They write to a helper: what it does from here on is theirs, also while the owner's turns come.
fn helpers_theirs(n: &Now, name: &str) -> Result<()> {
    let pid = n.all.iter().find(|s| s.name == name).and_then(|s| s.pid).context("it doesn't run")?;
    marigold_core::guard::helpers_theirs(pid).context("the owner's computer can't look after this helper")
}

/// A new session for the guest. Its name begins with theirs: so nothing is said about names that are taken by others.
fn begin(g: &Guest, project: &str, name: &str) -> Result<Value> {
    static LATELY: Mutex<VecDeque<Instant>> = Mutex::new(VecDeque::new());
    let n = Now::of(g)?;
    let guest = g.name.as_str();
    let folder = n.rights.new_folder(&n.all, &n.prefs, project, now()).context("you can't start sessions there")?.to_string();
    let slug = |s: &str| s.to_lowercase().split(|c: char| !c.is_ascii_alphanumeric()).filter(|w| !w.is_empty()).collect::<Vec<_>>().join("-");
    let (who, what) = (slug(guest), slug(name));
    let base: String = format!("{}-{}", if who.is_empty() { "guest" } else { &who }, if what.is_empty() { "session" } else { &what }).chars().take(36).collect();
    let name = (1..99).map(|i| if i == 1 { base.clone() } else { format!("{base}-{i}") }).find(|n_| n.all.iter().all(|s| s.name != *n_)).context("choose another name")?;
    // Each one costs the owner's limits.
    let mut lately = LATELY.lock().unwrap_or_else(|e| e.into_inner());
    while lately.front().is_some_and(|t| t.elapsed() > Duration::from_secs(3600)) { lately.pop_front(); }
    if lately.len() >= 6 { bail!("that is enough new sessions for this hour") }
    lately.push_back(Instant::now());
    crate::ctl::started(project, &name)?;
    Ok(desk::start_asking(&name, &folder)?.into())
}

fn pictures() -> PathBuf {
    home().join("pictures")
}

/// A file of the session's folder: not through a link out of it, and nothing that usually holds a secret.
pub(crate) fn secret(p: &str) -> bool {
    let l = p.to_ascii_lowercase();
    l.starts_with('.') || ["secret", "credential", "password", "token", "id_rsa", "id_dsa", "id_ecdsa", "id_ed25519", "service-account"].iter().any(|w| l.contains(w)) || [".pem", ".key", ".p12", ".pfx", ".kdbx", ".keystore", ".jks", ".sqlite", ".sqlite3", ".db", ".p8", ".ppk", ".tfstate", ".ovpn"].iter().any(|e| l.ends_with(e))
}

/// Somebody's home folder, on either side, or something above one.
pub(crate) fn a_home(d: &Path) -> bool {
    marigold_core::guard::a_home(d, &paths::home())
}

fn shared(cwd: &str, path: &str) -> Result<PathBuf> {
    const NO: &str = "that file isn't shared";
    let root = std::fs::canonicalize(cwd).context(NO)?;
    let real = std::fs::canonicalize(files::absolute(path, cwd)).map_err(|_| anyhow::anyhow!(NO))?;
    // A session in the home folder would share all of it.
    let inside = real.strip_prefix(&root).ok().filter(|_| !a_home(&root));
    if inside.is_none() && !marigold_core::guard::may_open(&real, &root) { bail!(NO) }
    let named = inside.unwrap_or_else(|| real.strip_prefix(paths::home()).or_else(|_| real.strip_prefix("/")).unwrap_or(&real));
    if named.components().any(|c| secret(&c.as_os_str().to_string_lossy())) { bail!(NO) }
    if !real.is_file() { bail!("that isn't a file") }
    Ok(real)
}

pub fn file(cwd: &str, path: &str) -> Result<Value> {
    let real = shared(cwd, path)?;
    let m = real.metadata()?;
    let linux = real.to_string_lossy().into_owned();
    let kind = files::kind(&linux);
    let (mut text, mut data, mut cut) = (None, None, false);
    match kind {
        files::Kind::Image | files::Kind::Pdf if !linux.to_ascii_lowercase().ends_with(".svg") => {
            if m.len() > 6_000_000 { bail!("it is too big to send ({} MB)", m.len() / 1_000_000) }
            data = Some(base64::prelude::BASE64_STANDARD.encode(std::fs::read(&real)?));
        }
        files::Kind::Other => bail!("there is nothing to show of it"),
        _ => {
            let mut b = Vec::new();
            std::io::Read::read_to_end(&mut std::io::Read::take(std::fs::File::open(&real)?, 400_000), &mut b)?;
            cut = m.len() > 400_000;
            text = Some(String::from_utf8_lossy(&b).into_owned());
        }
    }
    Ok(json!({ "path": linux, "name": real.file_name().unwrap_or_default().to_string_lossy(), "kind": kind, "text": text, "cut": cut, "served": null, "data": data, "stamp": files::stamp(&linux)? }))
}

/// Runs until sharing is switched off.
pub async fn serve() -> Result<()> {
    std::fs::create_dir_all(home())?;
    // Two with one key would take each other's guest.
    let lock = std::fs::File::create(home().join("lock"))?;
    if lock.try_lock().is_err() { return Ok(()); }
    let on = || Rights::read(&home().join("shares.json")).is_ok_and(|r| r.is_on(now()));
    if !on() { return Ok(()); }
    tell_window(&State::default());
    let ep = Endpoint::builder(presets::N0).secret_key(wire::key(&home().join("owner.key"))?).alpns(vec![wire::ALPN.to_vec()]).bind().await?;
    log("on");
    // The next one who comes; `only`: anybody else is sent away.
    let next = async |only: Option<EndpointId>| loop {
        let incoming = ep.accept().await?;
        // What isn't a whole hello is nothing to tell of.
        let Ok(Ok(c)) = tokio::time::timeout(Duration::from_secs(15), async { incoming.await }).await else { continue };
        if only.is_none_or(|o| o == c.remote_id()) { return Some(c); }
        c.close(0u32.into(), b"busy");
    };
    let serve = async {
        ep.online().await;
        tell_window(&State { online: true, ..Default::default() });
        let mut again = None;
        while let Some(c) = match again.take() { Some(c) => Some(c), None => next(None).await } {
            // The same guest anew: their old line is dead, whether or not it has been noticed yet.
            let end = tokio::select! { end = hello(&ep, &c) => end, new = next(Some(c.remote_id())) => { again = new; Err(anyhow::anyhow!("came again")) } };
            log(&format!("guest gone: {}", end.err().map(|e| e.to_string()).unwrap_or_default()));
            c.close(0u32.into(), b"over");
            tell_window(&State { online: true, ..Default::default() });
        }
    };
    let runs = async { if let Err(e) = crate::run::listen().await { log(&format!("no jobs for the guest's computer: {e:#}")); } std::future::pending::<()>().await };
    let keeps = async { loop { tokio::time::sleep(Duration::from_secs(3)).await; let _ = tokio::task::spawn_blocking(crate::keep::look).await; } };
    let off = async { let mut n = 0u32; while on() && !updated() { n += 1; if n % 12 == 0 { alive() } tokio::time::sleep(Duration::from_millis(400)).await } };
    let mut term = tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())?;
    tokio::select! { _ = serve => {}, _ = keeps => {}, _ = runs => {}, _ = off => {}, _ = term.recv() => {}, _ = tokio::signal::ctrl_c() => {} }
    log("off");
    let _ = std::fs::remove_file(home().join("state.json"));
    let _ = tokio::time::timeout(Duration::from_secs(2), ep.close()).await;
    // An update put another program in this one's place: that one goes on.
    if updated() && on() { drop(lock); crate::ctl::start()?; }
    Ok(())
}

fn updated() -> bool {
    std::env::current_exe().is_ok_and(|e| e.to_string_lossy().ends_with(crate::ctl::GONE) && crate::ctl::program().is_file())
}

/// Who is it? The one guest goes on; when there is none yet, the owner is asked.
async fn hello(ep: &Endpoint, c: &iroh::endpoint::Connection) -> Result<()> {
    let who: EndpointId = c.remote_id();
    let known = |g: Option<Guest>| g.filter(|g| g.key == who.to_string());
    let mut guest = Guest::read();
    if guest.is_some() && known(guest.clone()).is_none() { bail!("somebody else was turned away") }
    let (mut tx, rx) = tokio::time::timeout(Duration::from_secs(15), c.accept_bi()).await??;
    if guest.is_none() {
        wire::write(&mut tx, &Tell::Wait {}).await?;
        tell_window(&State { online: true, waiting: Some((who.to_string(), wire::words(&ep.id(), &who))), ..Default::default() });
        // A "No" that came after the one before had left is not for this one.
        let _ = std::fs::remove_file(home().join("no"));
        log("somebody wants in");
        let asked = Instant::now();
        loop {
            tokio::select! { _ = tokio::time::sleep(Duration::from_millis(400)) => {}, _ = c.closed() => bail!("they left before they were let in") }
            guest = Guest::read();
            if known(guest.clone()).is_some() { break }
            if guest.is_some() || asked.elapsed() > Duration::from_secs(600) || home().join("no").is_file() {
                let _ = std::fs::remove_file(home().join("no"));
                c.close(1u32.into(), b"no");
                bail!("not let in");
            }
        }
    }
    let guest = guest.context("nobody")?;
    log("guest here");
    struct Gone;
    impl Drop for Gone { fn drop(&mut self) { *crate::run::LINE.lock().unwrap() = None; } }
    let _gone = Gone;
    // Beside it, not in it: a guest who stops reading holds up everything that writes to them.
    let turns = std::sync::atomic::AtomicU64::new(now());
    let over = async {
        let mut no = 0;
        loop {
            tokio::time::sleep(Duration::from_millis(500)).await;
            let still = Guest::read().is_some_and(|g| g.key == who.to_string()) && Rights::read(&home().join("shares.json")).is_ok_and(|r| r.is_on(now()));
            // A moment for telling them.
            no = if still { 0 } else { no + 1 };
            if no > 3 { return "sent away" }
            if now().saturating_sub(turns.load(std::sync::atomic::Ordering::Relaxed)) > 240 { return "they take nothing in any more" }
        }
    };
    tokio::select! { r = talk(&guest, who, c, tx, rx, &turns) => r, why = over => bail!("{why}") }
}

struct Open {
    name: String,
    n: u64,
    tail: Option<Tail>,
    items: Vec<ChatItem>,
    /// Where what they have begins.
    start: usize,
    shown: Vec<Value>,
    queue: Vec<String>,
    first: bool,
    question: Option<Value>,
    mode: Option<Option<&'static str>>,
}

const NO_LOG: &str = "the owner's log can't be written, so nothing is done";
const ITEMS: usize = 60;
const BYTES: usize = 150_000;

const TOO_MUCH: &str = "too much at once: wait a moment";

/// May one more thing of theirs begin? Sixty a minute, twelve at one time.
fn turn(asked: &mut VecDeque<Instant>, acts: &std::sync::Arc<tokio::sync::Semaphore>, done: &tokio::sync::mpsc::Sender<Tell>) -> Option<tokio::sync::OwnedSemaphorePermit> {
    while asked.front().is_some_and(|t| t.elapsed() > Duration::from_secs(60)) { asked.pop_front(); }
    if asked.len() >= 60 || done.capacity() < 4 { return None }
    let one = acts.clone().try_acquire_owned().ok()?;
    asked.push_back(Instant::now());
    Some(one)
}

async fn talk(guest: &Guest, who: EndpointId, c: &iroh::endpoint::Connection, mut tx: iroh::endpoint::SendStream, rx: iroh::endpoint::RecvStream, turns: &std::sync::atomic::AtomicU64) -> Result<()> {
    let mut lines = Lines::new(rx, wire::GUEST_LINE);
    let mut open: Option<Open> = None;
    let mut list = Value::Null;
    let mut asked: VecDeque<Instant> = VecDeque::new();
    let mut state = State { online: true, here: true, since: Some(now()), ..Default::default() };
    tell_window(&state);
    let (done, mut finished) = tokio::sync::mpsc::channel::<Tell>(16);
    let mut told = Instant::now();
    let many = std::sync::Arc::new(tokio::sync::Semaphore::new(24));
    let mut tick = tokio::time::interval(Duration::from_millis(600));
    tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    // What waits or runs at one time.
    let acts = std::sync::Arc::new(tokio::sync::Semaphore::new(12));
    loop {
        turns.store(now(), std::sync::atomic::Ordering::Relaxed);
        tokio::select! {
            line = lines.next() => match {
                let line = line?;
                match serde_json::from_slice::<Ask>(&line) {
                    Ok(a) => a,
                    // A newer Marigold over there knows more than this one: it is told so, and the rest goes on.
                    Err(_) => {
                        let id = unknown(&line).context("not something a guest can ask")?;
                        if done.capacity() < 4 { bail!("too much of what isn't known") }
                        let _ = done.try_send(Tell::Done { id, ok: None, error: Some("the owner's Marigold doesn't know that".into()) });
                        continue;
                    }
                }
            } {
                Ask::Here {} => {}
                Ask::Lend { lend, .. } => {
                    if lend.to_string().len() > 8000 { bail!("too much about their computer") }
                    *crate::run::LINE.lock().unwrap() = Some((c.clone(), lend.clone()));
                    state.helper = Some(lend);
                    tell_window(&state);
                }
                Ask::Open { name, n } => {
                    if !theirs_log(&format!("wants to see {name:?}")) { continue }
                    state.at = Now::of(guest).ok().and_then(|x| x.may(&name, Can::See).ok().map(|_| name.clone()));
                    tell_window(&state);
                    open = Some(Open { name, n, tail: None, items: vec![], start: 0, shown: vec![], queue: vec![], first: true, question: None, mode: None });
                    tick.reset_immediately();
                }
                Ask::New { id, project, name } => {
                    let Some(one) = turn(&mut asked, &acts, &done) else {
                        wire::write(&mut tx, &Tell::Done { id, ok: None, error: Some(TOO_MUCH.into()) }).await?;
                        continue;
                    };
                    let (g, done) = (guest.clone(), done.clone());
                    tokio::task::spawn_blocking(move || {
                        let _one = one;
                        let r = if theirs_log(&format!("{} wants a session in {project:?}", g.name)) { begin(&g, &project, &name) } else { Err(anyhow::anyhow!(NO_LOG)) };
                        let g = &g.name;
                        theirs_log(&format!("{g} starts {name:?} in {project:?}: {}", r.as_ref().map_or_else(|e| format!("{e:#}"), |v| v.to_string())));
                        let _ = done.blocking_send(match r { Ok(v) => Tell::Done { id, ok: Some(v), error: None }, Err(e) => Tell::Done { id, ok: None, error: Some(format!("{e:#}")) } });
                    });
                }
                Ask::Wish { id, name, what } => {
                    let r = tokio::task::spawn_blocking(move || crate::ctl::wish(&name, what)).await?;
                    wire::write(&mut tx, &Tell::Done { id, ok: r.is_ok().then_some(Value::Null), error: r.err().map(|e| format!("{e:#}")) }).await?;
                }
                Ask::Do { id, name, what } => {
                    let Some(one) = turn(&mut asked, &acts, &done) else {
                        wire::write(&mut tx, &Tell::Done { id, ok: None, error: Some(TOO_MUCH.into()) }).await?;
                        continue;
                    };
                    let (g, done) = (guest.clone(), done.clone());
                    let said = match &what { Act::Picture { .. } => "a picture".to_string(), w => serde_json::to_string(w).unwrap_or_default() };
                    tokio::task::spawn_blocking(move || {
                        let _one = one;
                        let r = if theirs_log(&format!("asked in {name:?}: {said}")) { act(&g, &name, what) } else { Err(anyhow::anyhow!(NO_LOG)) };
                        theirs_log(&format!("{} in {name:?}: {said}{}", if r.is_ok() { "done" } else { "refused" }, r.as_ref().err().map(|e| format!(" ({e:#})")).unwrap_or_default()));
                        let _ = done.blocking_send(match r { Ok(v) => Tell::Done { id, ok: Some(v), error: None }, Err(e) => Tell::Done { id, ok: None, error: Some(format!("{e:#}")) } });
                    });
                }
            },
            s = c.accept_bi() => {
                let (ptx, prx) = s?;
                // One too many waits for nothing: it is closed, and the browser asks again.
                let Ok(one) = many.clone().try_acquire_owned() else { continue };
                let (g, name) = (guest.clone(), guest.name.clone());
                tokio::spawn(async move {
                    let _one = one;
                    let _ = pages::serve(name, ptx, prx, move |a| {
                        let n = Now::of(&g)?;
                        let s = n.may(&a.name, Can::See)?;
                        pages::of(s, &n.can(s)).into_iter().find(|p| p.port == a.port).context("no such page")
                    }).await;
                });
            }
            Some(t) = finished.recv() => {
                // A big answer over a slow line: what they say meanwhile lies unread, and a write that gets through is a sign of them too.
                let at = Instant::now();
                wire::write(&mut tx, &t).await?;
                if at.elapsed() > Duration::from_secs(5) { lines.heard = Instant::now(); }
            }
            _ = tick.tick() => {
                if lines.heard.elapsed() > Duration::from_secs(45) { bail!("no sign of them") }
                // Sent away or switched off: before anything else.
                if Guest::read().is_none_or(|g| g.key != who.to_string()) { let _ = wire::write(&mut tx, &Tell::Over {}).await; bail!("sent away") }
                let had = open.take();
                let (n, now_open) = tokio::task::spawn_blocking(move || { let n = Now::read(); (n, had) }).await?;
                open = now_open;
                let Ok(n) = n else { continue };
                if !n.rights.is_on(now()) { let _ = wire::write(&mut tx, &Tell::Over {}).await; bail!("switched off") }
                let rows = n.list();
                if rows != list {
                    wire::write(&mut tx, &Tell::List { list: rows.clone() }).await?;
                    (list, told) = (rows, Instant::now());
                }
                if let Some(o) = open.take() {
                    let (o, news) = tokio::task::spawn_blocking(move || look(o, &n)).await?;
                    for t in news { wire::write(&mut tx, &t).await?; told = Instant::now(); }
                    open = Some(o);
                }
                if told.elapsed() > Duration::from_secs(10) { wire::write(&mut tx, &Tell::Here {}).await?; told = Instant::now(); }
            }
        }
    }
}

/// The number of something this one doesn't know, to answer it by.
fn unknown(line: &[u8]) -> Option<u64> {
    serde_json::from_slice::<Value>(line).ok()?.as_object()?.values().next()?["id"].as_u64()
}

/// What is new in the chat they have open. Asked again every time: one that stops being shared stops here.
fn look(mut o: Open, n: &Now) -> (Open, Vec<Tell>) {
    let mut news = Vec::new();
    let s = n.may(&o.name, Can::See).ok();
    let can = s.map(|s| n.can(s)).unwrap_or_default();
    let mut queue = Vec::new();
    match s.and_then(|s| chat_file(s, &n.records)) {
        None => { o.tail = None; o.items.clear(); o.start = 0; }
        Some(f) => {
            if o.tail.as_ref().is_none_or(|t| t.path() != f) { o.tail = Some(Tail::recent(f)); o.items.clear(); o.start = usize::MAX; }
            if let Some(u) = o.tail.as_mut().and_then(|t| t.poll()) { o.items.truncate(u.from); o.items.extend(u.items); o.queue = u.queue; }
            // Of what waits in the queue only the guest's own.
            queue = o.queue.iter().filter_map(|q| remote::read(q).map(|r| remote::pictures(&r.1).0)).collect();
        }
    }
    if o.start > o.items.len() {
        let mut bytes = 0;
        o.start = o.items.len().saturating_sub(ITEMS);
        for (i, x) in o.items.iter().enumerate().skip(o.start).rev() {
            bytes += show::item(x, &can).map_or(0, |v| v.to_string().len());
            if bytes > BYTES { o.start = (i + 1).min(o.items.len().saturating_sub(1)); break }
        }
    }
    let shown: Vec<Value> = o.items[o.start..].iter().filter_map(|i| show::item(i, &can)).collect();
    let key = json!(queue);
    if o.first || shown != o.shown || o.question.as_ref().is_none_or(|q| q["queue"] != key) {
        let from = shown.iter().zip(&o.shown).take_while(|(a, b)| a == b).count();
        news.push(Tell::Chat { n: o.n, chat: show::chat(&o.name, o.n, o.first, from, &shown[from..], o.start > 0, &queue) });
        o.shown = shown;
    }
    let q = json!(open_question(n, &o.name).map(|(q, _)| q));
    if o.question.as_ref().is_none_or(|was| was["q"] != q) { news.push(Tell::Question { n: o.n, question: q.clone() }); }
    o.question = Some(json!({ "q": q, "queue": key }));
    let mode = if can.contains(&Can::Run) { chat::live_screen(&o.name).ok().and_then(|t| mode::read(&t)) } else { None };
    if o.mode != Some(mode) { news.push(Tell::Mode { n: o.n, mode: mode.map(Into::into) }); o.mode = Some(mode); }
    o.first = false;
    (o, news)
}


#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_a_newer_guest_asks_is_answered() {
        assert_eq!(unknown(br#"{"help":{"id":7,"x":1}}"#), Some(7));
        for l in ["", "7", r#"{"help":{}}"#, r#""list""#, "{}"] { assert_eq!(unknown(l.as_bytes()), None, "{l}"); }
    }

    #[test]
    fn only_files_of_the_session_and_no_secrets() {
        let d = std::env::temp_dir().join(format!("marigold-remote-{}/a/b/proj", std::process::id()));
        std::fs::create_dir_all(d.join("src")).unwrap();
        std::fs::create_dir_all(d.join(".git")).unwrap();
        for (f, t) in [("src/a.rs", "fn a"), (".env", "K"), (".git/config", "K"), ("api-token.txt", "K"), ("x.pem", "K")] { std::fs::write(d.join(f), t).unwrap(); }
        std::fs::write(d.join("../other.txt"), "K").unwrap();
        std::os::unix::fs::symlink(d.join("../other.txt"), d.join("link.txt")).unwrap();
        let cwd = d.to_str().unwrap();
        assert_eq!(file(cwd, "src/a.rs").unwrap()["text"], "fn a");
        for p in [".env", ".git/config", "api-token.txt", "x.pem", "../other.txt", "link.txt", "/etc/passwd", "~/.bashrc", "file:///etc/passwd", "nothing", "src"] { assert!(file(cwd, p).is_err(), "{p}"); }
        // One that is there and one that isn't are one answer.
        assert_eq!(file(cwd, "/etc/passwd").unwrap_err().to_string(), file(cwd, "/etc/nothing").unwrap_err().to_string());
        assert!(file("/tmp", "x").is_err());
        std::fs::remove_dir_all(d.ancestors().nth(3).unwrap()).unwrap();
    }
}
