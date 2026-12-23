//! The guest lends their computer: everything the guest decides is decided here, in the program on their side. The owner can only ask.
use crate::frames::{self, End, Job, Limits};
use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::BTreeSet;
use std::path::PathBuf;
use std::process::Stdio;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::io::{AsyncRead, AsyncWrite, AsyncWriteExt};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Set {
    pub on: bool,
    /// Off by itself then (Unix seconds).
    pub until: Option<u64>,
    /// Said yes to, by the names the owner gave them.
    pub projects: BTreeSet<String>,
    pub apart: bool,
    pub cores: u32,
    pub memory_gb: u32,
    pub disk_gb: u32,
    pub minutes: u32,
    pub charging: bool,
    pub gaming: bool,
    /// The break-out test held here, with this version.
    pub tested: Option<String>,
}

impl Default for Set {
    fn default() -> Self {
        Set { on: false, until: None, projects: BTreeSet::new(), apart: true, cores: 4, memory_gb: 6, disk_gb: 10, minutes: 60, charging: true, gaming: true, tested: None }
    }
}

/// One change by the guest, from their own window.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum Change {
    /// `hours`: for that long; none: until it is switched off.
    On { hours: Option<u32> },
    Off {},
    Project { name: String, on: bool },
    /// Without a separated space only when `sure`.
    Apart { on: bool, #[serde(default)] sure: bool },
    Limits { cores: u32, memory_gb: u32, disk_gb: u32, minutes: u32, charging: bool, gaming: bool },
    Stop {},
}

struct Runs { job: Job, since: u64, out: Vec<u8>, stop: tokio::sync::mpsc::Sender<&'static str> }

/// What the program that has this in it adds: how its Linux is started, and what the computer is doing.
pub struct Here {
    pub start: Box<dyn Fn(&[&str]) -> std::process::Command + Send + Sync>,
    pub charging: Box<dyn Fn() -> bool + Send + Sync>,
    pub gaming: Box<dyn Fn() -> bool + Send + Sync>,
    pub changed: Box<dyn Fn() + Send + Sync>,
}

pub struct Lend {
    dir: PathBuf,
    owner: String,
    here: Here,
    set: Mutex<Set>,
    runs: Mutex<Option<Runs>>,
    last: Mutex<Value>,
    asked: Mutex<Vec<String>>,
    /// Goes up with every change: the owner is told again.
    pub news: tokio::sync::watch::Sender<u64>,
}

fn now() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

const VERSION: &str = env!("CARGO_PKG_VERSION");
/// The separated space of this kind; another number asks for the test again.
const SPACE: &str = "1";

impl Lend {
    pub fn new(dir: PathBuf, owner: String, here: Here) -> Self {
        // Another owner is another person: nothing said to one holds for the next. Unreadable: off.
        let set = std::fs::read(dir.join(format!("helper-{}.json", &owner[..owner.len().min(16)]))).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
        Lend { dir, owner, here, set: Mutex::new(set), runs: Mutex::new(None), last: Mutex::new(Value::Null), asked: Mutex::new(vec![]), news: tokio::sync::watch::channel(0).0 }
    }

    fn changed(&self) {
        self.news.send_modify(|n| *n += 1);
        (self.here.changed)();
    }

    fn save(&self, s: &Set) -> Result<()> {
        std::fs::create_dir_all(&self.dir)?;
        let p = self.dir.join(format!("helper-{}.json", &self.owner[..self.owner.len().min(16)]));
        let part = p.with_extension("part");
        std::fs::write(&part, serde_json::to_vec(s)?)?;
        Ok(std::fs::rename(part, p)?)
    }

    fn log(&self, what: &str) -> Result<()> {
        std::fs::create_dir_all(&self.dir)?;
        let what: String = what.chars().map(|c| if c.is_control() { ' ' } else { c }).take(2000).collect();
        std::io::Write::write_all(&mut std::fs::OpenOptions::new().create(true).append(true).open(self.dir.join("helper.log"))?, format!("{} {what}\n", now()).as_bytes()).context("the log of this computer can't be written")
    }

    pub fn change(&self, c: Change) -> Result<()> {
        let mut s = self.set.lock().unwrap().clone();
        let stop = |why| if let Some(r) = &*self.runs.lock().unwrap() { let _ = r.stop.try_send(why); };
        match c {
            Change::On { hours } => {
                if s.apart && s.tested.as_deref() != Some(SPACE) { bail!("Test the separation first.") }
                (s.on, s.until) = (true, hours.map(|h| now() + u64::from(h.clamp(1, 72)) * 3600));
            }
            Change::Off {} => { (s.on, s.until) = (false, None); stop("they switched it off"); }
            Change::Project { name, on } => {
                self.asked.lock().unwrap().retain(|a| *a != name);
                if on { s.projects.insert(name); } else { s.projects.remove(&name); if self.runs.lock().unwrap().as_ref().is_some_and(|r| r.job.project == name) { stop("they took the project away"); } }
            }
            Change::Apart { on, sure } => {
                if !on && !sure { bail!("Without a space of its own, a job can read and change everything in your Linux and your Windows files.") }
                if s.apart != on { s.on = false; stop("they changed how jobs run"); }
                s.apart = on;
            }
            Change::Limits { cores, memory_gb, disk_gb, minutes, charging, gaming } => { (s.cores, s.memory_gb, s.disk_gb, s.minutes) = (cores.clamp(1, 256), memory_gb.clamp(1, 512), disk_gb.clamp(1, 500), minutes.clamp(1, 24 * 60)); (s.charging, s.gaming) = (charging, gaming); }
            Change::Stop {} => { stop("they stopped it"); return Ok(()) }
        }
        self.save(&s)?;
        *self.set.lock().unwrap() = s;
        self.changed();
        Ok(())
    }

    /// Tries to break out, here. Only when every try is held may the separated space be used.
    pub fn test(&self) -> Result<Value> {
        let out = (self.here.start)(&["help", "--test"]).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped()).output().context("there is no Linux (WSL) here with Marigold in it")?;
        let all: Vec<Value> = String::from_utf8_lossy(&out.stdout).lines().filter_map(|l| serde_json::from_str(l).ok()).collect();
        let tries: Vec<&Value> = all.iter().filter(|v| v["what"].is_string()).collect();
        let held = out.status.success() && tries.len() >= 12 && tries.iter().all(|t| t["held"] == true) && all.iter().any(|v| v["end"] == true);
        let mut s = self.set.lock().unwrap().clone();
        s.tested = held.then(|| SPACE.into());
        if !held && s.apart { s.on = false; }
        self.save(&s)?;
        *self.set.lock().unwrap() = s;
        let _ = self.log(&format!("break-out test: {}", if held { "held" } else { "NOT held" }));
        self.changed();
        if tries.is_empty() {
            let said = [out.stderr, out.stdout].iter().map(|b| String::from_utf8_lossy(b).replace('\0', "").trim().to_string()).find(|t| !t.is_empty()).unwrap_or_default();
            if said.contains("bubblewrap") { bail!("{said}") }
            // An older one answers with how it is used; wsl.exe with words of its own.
            bail!("Marigold in this computer's Linux (WSL) is missing or older than this window. Install it there again, then test once more.{}", if said.is_empty() || said.starts_with("marigold-remote") { String::new() } else { format!(" It said: {}", said.chars().take(300).collect::<String>()) })
        }
        Ok(json!({ "held": held, "tries": tries, "packages": all.iter().any(|v| v["packages"] == true) }))
    }

    /// For the guest's own window.
    pub fn state(&self) -> Value {
        let s = self.set.lock().unwrap().clone();
        let r = self.runs.lock().unwrap().as_ref().map(|r| json!({ "project": r.job.project, "command": r.job.command.join(" "), "by": r.job.by, "since": r.since, "out": tail(&r.out) }));
        json!({ "set": s, "on": self.is_on(&s), "tested": s.tested.as_deref() == Some(SPACE), "runs": r, "last": *self.last.lock().unwrap(), "asked": *self.asked.lock().unwrap(), "log": self.dir.join("helper.log").display().to_string(), "version": VERSION })
    }

    /// For the owner: only what they need to know.
    pub fn told(&self) -> Value {
        let s = self.set.lock().unwrap().clone();
        json!({ "on": self.is_on(&s), "apart": s.apart, "busy": self.runs.lock().unwrap().is_some(), "projects": s.projects, "cores": s.cores, "memory_gb": s.memory_gb })
    }

    fn is_on(&self, s: &Set) -> bool {
        s.on && s.until.is_none_or(|t| now() < t) && (!s.apart || s.tested.as_deref() == Some(SPACE))
    }

    /// Why not now.
    fn not_now(&self) -> Option<&'static str> {
        let s = self.set.lock().unwrap().clone();
        if !self.is_on(&s) { return Some("their computer doesn't help right now: it is switched off there") }
        if s.charging && !(self.here.charging)() { return Some("their computer runs on its battery, and helps only while it charges") }
        if s.gaming && (self.here.gaming)() { return Some("they have something full screen (a game, a film), and their computer doesn't help then") }
        None
    }

    /// One stream of the owner's. Nothing is started, and nothing written but the log, before every answer is yes.
    pub async fn serve(self: Arc<Self>, mut tx: impl AsyncWrite + Unpin + Send + 'static, mut rx: impl AsyncRead + Unpin + Send + 'static) -> Result<()> {
        let (kind, b) = tokio::time::timeout(Duration::from_secs(15), frames::next(&mut rx)).await??;
        if kind != b'H' || b.len() > 64 << 10 { bail!("no job") }
        let job: Job = serde_json::from_slice(&b)?;
        let (stop, mut stopped) = tokio::sync::mpsc::channel(4);
        let said = job.command.join(" ");
        let no = self.not_now().map(str::to_string).or_else(|| {
            if job.project.is_empty() || job.project.len() > 200 || job.project.chars().any(char::is_control) || job.command.is_empty() { return Some("that is no job".into()) }
            if !self.set.lock().unwrap().projects.contains(&job.project) {
                let mut a = self.asked.lock().unwrap();
                if a.len() < 20 && !a.contains(&job.project) { a.push(job.project.clone()); }
                return Some(format!("they haven't said yes to {} yet; they are asked in their window now", job.project));
            }
            let mut r = self.runs.lock().unwrap();
            if r.is_some() { return Some("their computer is busy with another job".into()) }
            if let Err(e) = self.log(&format!("{} in {}: {said}", job.by, job.project)) { return Some(format!("{e:#}")) }
            *r = Some(Runs { job: job.clone(), since: now(), out: vec![], stop });
            None
        });
        if let Some(why) = no {
            self.changed();
            tx.write_all(&frames::json(b'X', &End { code: None, why: Some(why), no: true })).await?;
            tx.shutdown().await?;
            return Ok(());
        }
        self.changed();
        let end = self.run(&job, &mut tx, rx, &mut stopped).await.unwrap_or_else(|e| End { code: None, why: Some(format!("{e:#}")), no: false });
        *self.runs.lock().unwrap() = None;
        let _ = self.log(&format!("over: {said}: {}", end.why.clone().unwrap_or_else(|| format!("code {}", end.code.unwrap_or(-1)))));
        *self.last.lock().unwrap() = json!({ "project": job.project, "command": said, "code": end.code, "why": end.why, "at": now() });
        self.changed();
        tx.write_all(&frames::json(b'X', &end)).await?;
        tx.shutdown().await?;
        Ok(())
    }

    async fn run(&self, job: &Job, tx: &mut (impl AsyncWrite + Unpin), mut rx: impl AsyncRead + Unpin + Send + 'static, stopped: &mut tokio::sync::mpsc::Receiver<&'static str>) -> Result<End> {
        let s = self.set.lock().unwrap().clone();
        let l = Limits { owner: self.owner.clone(), cores: s.cores, memory_gb: s.memory_gb, disk_gb: s.disk_gb, minutes: s.minutes, apart: s.apart };
        let mut c = tokio::process::Command::from((self.here.start)(&["help"]));
        let mut c = c.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).kill_on_drop(true).spawn().context("their Linux (WSL) didn't start")?;
        let (mut to, mut from) = (c.stdin.take().context("stdin")?, c.stdout.take().context("stdout")?);
        to.write_all(&frames::json(b'L', &l)).await?;
        to.write_all(&frames::json(b'H', job)).await?;
        to.flush().await?;
        tx.write_all(&frames::frame(b'A', b"")).await?;
        let (gone, mut left) = tokio::sync::oneshot::channel::<()>();
        // Both ways by themselves: the owner's end and the job's.
        let up = tokio::spawn(async move {
            while let Ok((k, b)) = frames::next(&mut rx).await { if !matches!(k, b'J' | b'D' | b'E') || to.write_all(&frames::frame(k, &b)).await.is_err() || to.flush().await.is_err() { break } }
            let _ = gone.send(());
        });
        let (give, mut got) = tokio::sync::mpsc::channel(8);
        let down = tokio::spawn(async move { while let Ok(f) = frames::next(&mut from).await { if give.send(f).await.is_err() { break } } });
        let mut why = None;
        let mut look = tokio::time::interval(Duration::from_secs(3));
        let end = loop {
            tokio::select! {
                f = got.recv() => match f {
                    Some((b'X', b)) => break serde_json::from_slice::<End>(&b).ok(),
                    Some((k @ (b'N' | b'O' | b'R' | b'B'), b)) => {
                        if k == b'O' && let Some(r) = &mut *self.runs.lock().unwrap() { r.out.extend(&b); let n = r.out.len(); if n > 16_000 { r.out.drain(..n - 8_000); } }
                        // An owner who takes nothing for a minute is gone.
                        if !matches!(tokio::time::timeout(Duration::from_secs(60), tx.write_all(&frames::frame(k, &b))).await, Ok(Ok(()))) { why = Some("the line broke"); break None }
                    }
                    _ => break None,
                },
                _ = &mut left => { why = Some("the line broke, or it was stopped over there"); break None }
                Some(w) = stopped.recv() => { why = Some(w); break None }
                _ = look.tick() => if let Some(w) = self.not_now() { why = Some(w); break None },
            }
        };
        // Its input closes: whatever still runs in Linux ends with that, and this waits until it has.
        up.abort();
        let _ = up.await;
        got.close();
        if tokio::time::timeout(Duration::from_secs(8), c.wait()).await.is_err() { let _ = c.kill().await; }
        down.abort();
        Ok(end.filter(|_| why.is_none()).unwrap_or(End { code: None, why: Some(why.unwrap_or("it broke off there").into()), no: false }))
    }
}

/// The end of the output, without colours and other orders to a terminal.
fn tail(b: &[u8]) -> String {
    let s = String::from_utf8_lossy(&b[b.len().saturating_sub(6000)..]).into_owned();
    let mut out = String::new();
    let mut i = s.chars().peekable();
    while let Some(c) = i.next() {
        match c {
            '\x1b' => if i.next() == Some('[') { while i.next().is_some_and(|c| !c.is_ascii_alphabetic()) {} },
            '\n' | '\t' => out.push(c),
            c if c.is_control() => {}
            c => out.push(c),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lend(name: &str) -> (PathBuf, Arc<Lend>, Arc<std::sync::atomic::AtomicUsize>) {
        let d = std::env::temp_dir().join(format!("marigold-lend-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let n = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let m = n.clone();
        let here = Here { start: Box::new(move |_| { m.fetch_add(1, std::sync::atomic::Ordering::SeqCst); std::process::Command::new("false") }), charging: Box::new(|| true), gaming: Box::new(|| false), changed: Box::new(|| {}) };
        (d.clone(), Arc::new(Lend::new(d, "k".repeat(64), here)), n)
    }

    async fn ask(l: &Arc<Lend>, job: &str) -> End {
        let (a, b) = tokio::io::duplex(1 << 16);
        let (r, w) = tokio::io::split(b);
        let t = tokio::spawn(l.clone().serve(w, r));
        let (mut r, mut w) = tokio::io::split(a);
        w.write_all(&frames::frame(b'H', job.as_bytes())).await.unwrap();
        let e = loop { let (k, b) = frames::next(&mut r).await.unwrap(); if k == b'X' { break serde_json::from_slice(&b).unwrap() } };
        t.await.unwrap().unwrap();
        e
    }

    const JOB: &str = r#"{"project":"P","command":["true"],"get":[],"by":"s"}"#;

    #[tokio::test]
    async fn an_owner_who_just_sends_a_job_starts_nothing() {
        let (d, l, started) = lend("off");
        let e = ask(&l, JOB).await;
        assert!(e.no && e.why.unwrap().contains("switched off"));
        assert_eq!(started.load(std::sync::atomic::Ordering::SeqCst), 0);
        assert!(!d.exists(), "nothing written");
        // Not without the test, and not without a separated space unless they are sure.
        assert!(l.change(Change::On { hours: None }).is_err());
        assert!(l.change(Change::Apart { on: false, sure: false }).is_err());
        l.change(Change::Apart { on: false, sure: true }).unwrap();
        l.change(Change::On { hours: Some(8) }).unwrap();
        let e = ask(&l, JOB).await;
        assert!(e.no && e.why.unwrap().contains("haven't said yes"));
        assert_eq!((started.load(std::sync::atomic::Ordering::SeqCst), l.state()["asked"][0].as_str()), (0, Some("P")));
        l.change(Change::Project { name: "P".into(), on: true }).unwrap();
        assert!(!ask(&l, JOB).await.no);
        assert_eq!(started.load(std::sync::atomic::Ordering::SeqCst), 1);
        // Back to a separated space: off until it is tested.
        l.change(Change::Apart { on: true, sure: false }).unwrap();
        assert!(ask(&l, JOB).await.no);
        assert!(std::fs::read_to_string(d.join("helper.log")).unwrap().contains("s in P: true"));
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn output_is_only_text() {
        assert_eq!(tail(b"\x1b[31mred\x1b[0m\r\nok\x07"), "red\nok");
    }
}
