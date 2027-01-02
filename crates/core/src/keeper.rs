//! `marigold-keeper`: owns every session in a pseudo-terminal (PTY).
//!
//! Shape of the daemon (plain threads, no async runtime):
//!
//! - one thread accepts connections on the Unix socket;
//! - one thread per connection reads the request and answers it;
//! - per session: a *reader* thread copies PTY output into a `vt100` screen model
//!   (for status + redraw on attach) and to every attached client, and a
//!   *waiter* thread waits for the program to exit.
//!
//! Closing a terminal or the GUI only closes a socket connection. The program keeps
//! running because the keeper, not the terminal, holds the PTY.


/// For its log. That can be on a full disk, and `eprintln!` would end the thread then, with a lock in its hand: no session could be
/// reached any more.
macro_rules! say {
    ($($what:tt)*) => {{
        use std::io::Write;
        let _ = writeln!(std::io::stderr(), $($what)*);
    }};
}

use crate::proto::{self, Request, Response, SessionInfo, Status};
use crate::status;
use anyhow::{Context, Result, bail};
use portable_pty::{CommandBuilder, MasterPty, PtySize, native_pty_system};
use std::collections::HashMap;
use std::io::{BufRead, BufReader, Read, Write};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{self, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

/// Lines of history the keeper remembers per session (sent again on attach).
const SCROLLBACK: usize = 5000;
/// At most this many history lines are replayed on attach.
const REPLAY_LINES: usize = 2000;

enum Msg {
    Output(Arc<Vec<u8>>),
    Exit(i32),
}

struct Session {
    name: String,
    /// The name it was created with: its `MARIGOLD_SESSION`, which its hooks and
    /// its `marigold mcp` keep using after a rename.
    born_name: String,
    /// A person left text in the prompt line (typed, not yet sent).
    unsent: bool,
    /// When a person last pressed a key in it (ms since the epoch, 0 = never).
    last_key_ms: u64,
    cwd: String,
    argv: Vec<String>,
    created: u64,
    pid: Option<u32>,
    master: Box<dyn MasterPty + Send>,
    parser: vt100::Parser,
    last_output: Instant,
    clients: Vec<(u64, Sender<Msg>)>,
    exit_code: Option<i32>,
}

impl Session {
    /// Does unsent text stand in its message field? The screen says it (text can come back there by Esc or the arrow up, and be deleted
    /// again); the keys do for other programs, and while the screen is a moment behind them.
    fn holds(&self) -> bool {
        let fresh = crate::live::now_ms().saturating_sub(self.last_key_ms) < 1500;
        let seen = crate::chat::unsent(self.parser.screen());
        if fresh { self.unsent || seen == Some(true) } else { seen.unwrap_or(self.unsent) }
    }

    fn info(&self) -> SessionInfo {
        let (status, activity) = match self.exit_code {
            Some(code) => (Status::Exited, format!("exited with code {code}")),
            None => status::classify(&self.parser.screen().contents()),
        };
        SessionInfo {
            name: self.name.clone(),
            cwd: self.cwd.clone(),
            argv: self.argv.clone(),
            pid: self.pid,
            status,
            activity,
            created: self.created,
            quiet_secs: self.last_output.elapsed().as_secs(),
            exit_code: self.exit_code,
            attached: self.clients.len(),
            note: String::new(),
            doing: None,
            since_ms: None,
            live: false,
            tool: None,
            agents: Vec::new(),
            workflows: Vec::new(),
            jobs: Vec::new(),
        }
    }

    fn resize(&mut self, cols: u16, rows: u16) {
        let cols = cols.clamp(10, 1000);
        let rows = rows.clamp(3, 500);
        if self.parser.screen().size() != (rows, cols) {
            self.parser.screen_mut().set_size(rows, cols);
        }
        let _ = self.master.resize(PtySize { rows, cols, pixel_width: 0, pixel_height: 0 });
    }

    /// Bytes that redraw this session in a fresh terminal: the history as plain
    /// text (so it lands in the terminal's scrollback), then the screen itself.
    fn redraw_bytes(&mut self) -> Vec<u8> {
        let (rows, cols) = self.parser.screen().size();
        let mut out = Vec::new();
        let screen = self.parser.screen_mut();
        screen.set_scrollback(usize::MAX);
        let history = screen.scrollback();
        let mut lines: Vec<String> = Vec::new();
        // Walk the history from oldest to newest, one screenful at a time.
        let mut offset = history;
        while offset > 0 {
            screen.set_scrollback(offset);
            let take = (rows as usize).min(offset);
            lines.extend(screen.rows(0, cols).take(take));
            offset -= take;
        }
        screen.set_scrollback(0);
        if !self.parser.screen().alternate_screen() && !lines.is_empty() {
            out.extend_from_slice(b"\x1b[0m\x1b[H\x1b[2J");
            let skip = lines.len().saturating_sub(REPLAY_LINES);
            for l in &lines[skip..] {
                out.extend_from_slice(l.trim_end().as_bytes());
                out.extend_from_slice(b"\r\n");
            }
            // Push the history off the visible screen before drawing the screen.
            for _ in 0..rows {
                out.extend_from_slice(b"\r\n");
            }
        }
        // vt100's state_formatted() restores the input modes (mouse, bracketed
        // paste, cursor keys) but not the alternate screen. Claude Code's
        // fullscreen renderer runs there, so say so first: the viewer then knows
        // the wheel belongs to the program, and our replayed history stays in
        // its normal-screen scrollback instead of under Claude's view.
        if self.parser.screen().alternate_screen() {
            out.extend_from_slice(b"\x1b[?1049h");
        }
        out.extend_from_slice(&self.parser.screen().state_formatted());
        out
    }

    fn broadcast(&mut self, msg: impl Fn() -> Msg) {
        self.clients.retain(|(_, tx)| tx.send(msg()).is_ok());
    }
}

type SessionRef = Arc<Mutex<Session>>;

/// PTY writers live outside the session lock: a write can block when the program
/// is not reading input, and that must not stop output from being processed.
type Writer = Arc<Mutex<Box<dyn Write + Send>>>;

pub struct Keeper {
    sessions: Mutex<HashMap<String, (SessionRef, Writer)>>,
    next_client: AtomicU64,
    /// Marigold hub: messages waiting for their target to go idle, and the per-pair limit.
    hub_queue: Mutex<Vec<crate::hub::Pending>>,
    hub_rate: Mutex<crate::hub::RateLimit>,
    /// What ran when the last keeper ended ([`crate::again`]), and the file where this one notes what runs.
    left: Mutex<Vec<crate::again::Left>>,
    notes: std::path::PathBuf,
    /// Held while the notes are written. True: this keeper ends, and they stay as they are.
    noting: Mutex<bool>,
}

/// Not now: a person is typing there, or a menu is open.
const TYPING: &str = "the user is typing there";
/// How long mail waits for a session that is gone: a Restart ends it and starts it again.
const GONE_MS: u64 = 60_000;

impl Keeper {
    fn new() -> Arc<Self> {
        Arc::new(Keeper {
            sessions: Mutex::new(HashMap::new()),
            next_client: AtomicU64::new(1),
            hub_queue: Mutex::new(Vec::new()),
            hub_rate: Mutex::new(crate::hub::RateLimit::default()),
            left: Mutex::new(crate::again::load(&crate::again::path())),
            notes: crate::again::path(),
            noting: Mutex::new(false),
        })
    }

    /// Write down what runs, if that changed. `last`: this keeper ends now.
    fn note(&self, ended: &mut HashMap<String, Instant>, last: bool) {
        use crate::again;
        let mut done = self.noting.lock().unwrap();
        if *done {
            return;
        }
        *done = last;
        let mut now = self.list();
        now.retain(|s| {
            let since = if s.status == Status::Exited { *ended.entry(s.name.clone()).or_insert_with(Instant::now) } else { Instant::now() };
            again::counts(s, since.elapsed())
        });
        let before = again::load(&self.notes);
        let mut all: Vec<again::Left> = self.left.lock().unwrap().iter().filter(|l| now.iter().all(|s| s.name != l.name)).cloned().collect();
        all.extend(again::note(&now, &crate::live::read_all(&crate::live::status_dir()), &before));
        if all != before
            && let Err(e) = again::save(&self.notes, &all)
        {
            say!("marigold-keeper: could not note what runs: {e}");
        }
    }

    /// Open again what ran before. What could not be stays in the list; the answer says why.
    fn restore(self: &Arc<Self>) -> String {
        let left = std::mem::take(&mut *self.left.lock().unwrap());
        let mut why = Vec::new();
        for (l, how) in crate::again::plan(&left) {
            let done = how.map_err(anyhow::Error::msg).and_then(|argv| self.create(l.name.clone(), l.cwd.clone(), argv, None, 120, 36));
            if let Err(e) = done {
                why.push(format!("{}: {e:#}", l.name));
                self.left.lock().unwrap().push(l);
            }
        }
        why.join("\n")
    }

    /// A session's info with the hook status merged in (what `marigold ls` shows).
    fn live_info(&self, name: &str) -> Option<SessionInfo> {
        let (s, _) = self.get(name)?;
        let mut infos = vec![s.lock().unwrap().info()];
        crate::live::apply_from_disk(&mut infos);
        infos.pop()
    }

    /// May a message be typed into it now? A Codex that hasn't said anything yet is known by its screen.
    fn takes(&self, i: &SessionInfo) -> bool {
        crate::hub::can_deliver(i) || !i.live && i.exit_code.is_none() && i.quiet_secs >= 1 && crate::agent::Agent::of(&i.argv) == crate::agent::Agent::ChatGPT
            && self.get(&i.name).is_some_and(|(s, _)| crate::codex::rests(&s.lock().unwrap().parser.screen().contents()))
    }

    /// Marigold hub `send`: type now if the target is idle, else queue it.
    fn hub_send(&self, to: &str, from: &str, text: &str) -> Result<&'static str> {
        use crate::hub;
        let from = &self.current_name(from);
        let to = &self.current_name(to);
        if to == from {
            bail!("a session can't send a message to itself");
        }
        let target = self.live_info(to).with_context(|| format!("no session called {to:?}"))?;
        let clean = hub::sanitize(text);
        if clean.is_empty() {
            bail!("the message is empty");
        }
        if let Some(why) = hub::too_long(text) {
            bail!(why);
        }
        if target.exit_code.is_some() {
            hub::log(from, to, "refused (exited)", &clean);
            bail!("{to} has exited");
        }
        if !self.hub_rate.lock().unwrap().allow(from, to, crate::live::now_ms()) {
            hub::log(from, to, "refused (rate limit)", &clean);
            bail!(
                "rate limit: {} messages from {from} to {to} in 10 minutes already; wait, or ask the user",
                hub::MAX_PER_WINDOW
            );
        }
        let from_agent = self.get(from).map(|(s, _)| crate::agent::Agent::of(&s.lock().unwrap().argv).label()).unwrap_or("outside");
        let message = hub::envelope(from, from_agent, &clean);
        let typing = self.person_typing(to);
        let typed = if self.takes(&target) && !typing { self.hub_type(to, &message) } else { Err(anyhow::anyhow!(TYPING)) };
        if typed.is_ok() {
            hub::log(from, to, "delivered", &clean);
            Ok("delivered")
        } else if let Err(e) = typed && e.to_string() != TYPING {
            Err(e)
        } else {
            let mut queue = self.hub_queue.lock().unwrap();
            let first = self.first_name(to);
            if queue.iter().filter(|p| p.to == first).count() >= hub::MAX_WAITING {
                bail!("{to} is busy and {} messages wait for it already: try again later", hub::MAX_WAITING);
            }
            queue.push(hub::Pending {
                from: from.into(),
                to: first,
                message,
                queued_at: crate::live::now_ms(),
            });
            drop(queue);
            hub::log(from, to, if typing { "queued (the user is typing there)" } else { "queued (target busy)" }, &clean);
            Ok("queued")
        }
    }

    /// The session's name now, also when given the name it was created with
    /// (its hooks and `marigold mcp` still use that after a rename).
    fn current_name(&self, name: &str) -> String {
        let map = self.sessions.lock().unwrap();
        if map.contains_key(name) {
            return name.to_string();
        }
        map.iter()
            .find(|(_, (s, _))| s.lock().unwrap().born_name == name)
            .map(|(n, _)| n.clone())
            .unwrap_or_else(|| name.to_string())
    }

    /// The name it was created with.
    fn first_name(&self, name: &str) -> String {
        self.get(name).map_or_else(|| name.to_string(), |(s, _)| s.lock().unwrap().born_name.clone())
    }

    /// Is a person typing into this session (text waiting in its prompt line), or looking at a menu in it?
    fn person_typing(&self, name: &str) -> bool {
        self.get(name).is_some_and(|(s, _)| {
            let s = s.lock().unwrap();
            crate::hub::person_typing(s.holds(), s.last_key_ms, crate::live::now_ms()) || {
                let screen = s.parser.screen().contents();
                crate::chat::menu(&screen).is_some() || crate::helpers::in_front(&screen).is_some()
            }
        })
    }

    /// Take the messages queued for `to` (its hook delivers them mid-turn).
    fn hub_take(&self, to: &str) -> Vec<String> {
        let to = &self.current_name(to);
        let first = self.first_name(to);
        let mut q = self.hub_queue.lock().unwrap();
        let (mine, rest): (Vec<_>, Vec<_>) = std::mem::take(&mut *q).into_iter().partition(|p| p.to == first);
        *q = rest;
        drop(q);
        for p in &mine {
            let short = p.message.split_once('\n').map(|x| x.1).unwrap_or("");
            crate::hub::log(&p.from, to, "delivered (by the session's hook, nothing typed)", short);
        }
        mine.into_iter().map(|p| p.message).collect()
    }

    /// Type a hub message into a session: one bracketed paste, then Enter.
    fn hub_type(&self, to: &str, message: &str) -> Result<()> {
        let (_, writer) = self.get(to).context("session gone")?;
        // One lock for paste + pause + Enter, so no keystroke from an attached
        // terminal can land inside the message.
        let mut w = writer.lock().unwrap();
        // Somebody's message may have held the lock until now, and what it opened (a menu) would take this one's Enter.
        if self.person_typing(to) {
            bail!(TYPING);
        }
        let codex = self.get(to).is_some_and(|(s, _)| crate::agent::Agent::of(&s.lock().unwrap().argv) == crate::agent::Agent::ChatGPT);
        w.write_all(&crate::hub::paste_bytes(&if codex { crate::codex::message(message) } else { message.to_string() }))?;
        w.flush()?;
        // Give the program a moment to take in the paste before Enter.
        std::thread::sleep(Duration::from_millis(400));
        w.write_all(b"\r")?;
        w.flush()?;
        Ok(())
    }

    /// [`Request::Input`]: a person's message or keys from the chat window.
    fn person_input(&self, name: &str, text: &str, enter: bool, expect: Option<&str>) -> Result<()> {
        let (session, writer) = self.get(name).with_context(|| format!("no session called {name:?}"))?;
        // The writer first (the order `hub_type` and attached clients use): what
        // is checked below still holds when the keys are written.
        let waiting = enter && self.live_info(name).is_some_and(|i| i.status == Status::Waiting);
        let mut w = writer.lock().unwrap();
        {
            let s = session.lock().unwrap();
            if s.exit_code.is_some() {
                bail!("{name} has exited");
            }
            if enter && s.holds() {
                bail!("there is unsent text in {name}'s prompt: send or clear it in the terminal first");
            }
            // `expect` with a message: meant for what is there, a subagent in front ([`crate::helpers`]).
            if enter && expect.is_none() && let Some(why) = crate::chat::in_the_way(name, &s.parser.screen().contents()) {
                bail!("{why}");
            }
            if expect.is_some_and(|e| !s.parser.screen().contents().contains(e)) {
                bail!("the question on {name}'s screen has changed");
            }
        }
        if waiting {
            bail!("{name} is waiting for an answer: answer its question first");
        }
        if enter {
            let codex = crate::agent::Agent::of(&session.lock().unwrap().argv) == crate::agent::Agent::ChatGPT;
            w.write_all(&crate::hub::paste_bytes(&if codex { crate::codex::message(text) } else { text.to_string() }))?;
            w.flush()?;
            std::thread::sleep(Duration::from_millis(400));
            w.write_all(b"\r")?;
            // What it does with that shows in a moment: until then mail waits, as after a key in the terminal.
            session.lock().unwrap().last_key_ms = crate::live::now_ms();
        } else {
            w.write_all(text.as_bytes())?;
        }
        w.flush()?;
        Ok(())
    }

    /// Every 2 s: deliver queued messages whose target went idle; drop old ones.
    fn hub_pump(self: Arc<Self>) {
        // When a target was first missed: a Restart is over in a moment, and its mail must still be there then.
        let mut missed: HashMap<String, u64> = HashMap::new();
        loop {
            std::thread::sleep(Duration::from_secs(2));
            let now = crate::live::now_ms();
            let mut typed_into = std::collections::HashSet::new();
            let mut at = 0;
            // One by one, and only that one out of the queue meanwhile: a hook that takes its mail now, or a Restart that gives it
            // another name, must find the rest there.
            loop {
                let p = {
                    let mut q = self.hub_queue.lock().unwrap();
                    if at >= q.len() { break }
                    q.remove(at)
                };
                let short = p.message.split_once('\n').map(|x| x.1).unwrap_or("").to_string();
                let to = self.current_name(&p.to);
                let info = self.live_info(&to);
                if info.is_some() { missed.remove(&p.to); }
                let over = match info {
                    None if now.saturating_sub(*missed.entry(p.to.clone()).or_insert(now)) < GONE_MS => None,
                    None => Some("dropped (session gone)".to_string()),
                    Some(i) if i.exit_code.is_some() => Some("dropped (exited)".into()),
                    // Someone is typing there: wait, however long (never type over a person).
                    Some(_) if self.person_typing(&to) => None,
                    // One message per target per round: after typing, it is busy again.
                    Some(i) if self.takes(&i) && typed_into.insert(to.clone()) => match self.hub_type(&to, &p.message) {
                        Ok(()) => Some("delivered (from queue)".into()),
                        Err(e) if e.to_string() == TYPING => None,
                        Err(e) => Some(format!("dropped ({e})")),
                    },
                    Some(_) if now.saturating_sub(p.queued_at) > crate::hub::QUEUE_TTL_MS => Some("dropped (still busy after a day)".into()),
                    Some(_) => None,
                };
                match over {
                    Some(what) => crate::hub::log(&p.from, &to, &what, &short),
                    None => {
                        let mut q = self.hub_queue.lock().unwrap();
                        at = at.min(q.len());
                        q.insert(at, p);
                        at += 1;
                    }
                }
            }
            let waits: std::collections::HashSet<String> = self.hub_queue.lock().unwrap().iter().map(|p| p.to.clone()).collect();
            missed.retain(|to, _| waits.contains(to));
        }
    }

    fn get(&self, name: &str) -> Option<(SessionRef, Writer)> {
        self.sessions.lock().unwrap().get(name).cloned()
    }

    fn list(&self) -> Vec<SessionInfo> {
        let all: Vec<SessionRef> = self.sessions.lock().unwrap().values().map(|(s, _)| s.clone()).collect();
        let mut infos: Vec<SessionInfo> = all.iter().map(|s| s.lock().unwrap().info()).collect();
        infos.sort_by(|a, b| a.created.cmp(&b.created).then(a.name.cmp(&b.name)));
        infos
    }

    fn create(
        self: &Arc<Self>,
        name: String,
        cwd: String,
        mut argv: Vec<String>,
        resume: Option<String>,
        cols: u16,
        rows: u16,
    ) -> Result<SessionInfo> {
        if !proto::valid_name(&name) {
            bail!("invalid name {name:?}: use letters, digits, '-', '_' or '.' (max 40)");
        }
        if !Path::new(&cwd).is_dir() {
            bail!("folder does not exist: {cwd}");
        }
        if argv.is_empty() {
            argv = vec!["claude".into(), "--name".into(), name.clone()];
            if let Some(id) = resume {
                argv.push("--resume".into());
                argv.push(id);
            }
        }
        let (program, path) = crate::paths::find_program_as_you(&argv[0])
            .with_context(|| format!("program not found: {} (is it on PATH?)", argv[0]))?;
        // The last thing looked at: Restart asks with a name that is still taken, to hear whether the rest is there.
        {
            let map = self.sessions.lock().unwrap();
            if map.contains_key(&name) || map.values().any(|(s, _)| s.lock().unwrap().born_name == name) {
                bail!("a session called {name:?} already exists");
            }
        }

        let size = PtySize { rows: rows.clamp(3, 500), cols: cols.clamp(10, 1000), pixel_width: 0, pixel_height: 0 };
        let pair = native_pty_system().openpty(size).context("could not open a PTY")?;
        let plain = program.clone();
        let (program, args) = crate::limits::inside(program, &argv[1..]);
        let limited = if program == plain { "no memory limit: systemd-run doesn't work here" } else { "inside the memory limit" };
        let mut cmd = CommandBuilder::new(&program);
        cmd.args(&args);
        cmd.cwd(&cwd);
        if let Some(path) = path {
            cmd.env("PATH", path);
        }
        cmd.env("TERM", "xterm-256color");
        cmd.env("COLORTERM", "truecolor");
        cmd.env("MARIGOLD_SESSION", &name);
        // If the keeper was started from inside a Claude Code session, do not leak
        // that session's markers into the new one.
        for var in ["CLAUDECODE", "CLAUDE_CODE_ENTRYPOINT", "CLAUDE_CODE_SSE_PORT", "MARIGOLD_SOCKET", crate::before::SESSION] {
            cmd.env_remove(var);
        }
        let mut child = pair.slave.spawn_command(cmd).with_context(|| format!("could not start {}", argv[0]))?;
        drop(pair.slave);
        let mut reader = pair.master.try_clone_reader()?;
        let writer: Writer = Arc::new(Mutex::new(pair.master.take_writer()?));
        let pid = child.process_id();

        let session = Arc::new(Mutex::new(Session {
            name: name.clone(),
            born_name: name.clone(),
            unsent: false,
            last_key_ms: 0,
            cwd,
            argv,
            created: SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0),
            pid,
            master: pair.master,
            parser: vt100::Parser::new(size.rows, size.cols, SCROLLBACK),
            last_output: Instant::now(),
            clients: Vec::new(),
            exit_code: None,
        }));
        let info = session.lock().unwrap().info();
        self.sessions.lock().unwrap().insert(name.clone(), (session.clone(), writer));

        // Reader: PTY output -> screen model + attached clients.
        let s = session.clone();
        std::thread::Builder::new().name(format!("read-{name}")).spawn(move || {
            let mut buf = vec![0u8; 64 * 1024];
            loop {
                match reader.read(&mut buf) {
                    Ok(0) | Err(_) => break,
                    Ok(n) => {
                        let data = Arc::new(buf[..n].to_vec());
                        let mut sess = s.lock().unwrap();
                        sess.parser.process(&data);
                        sess.last_output = Instant::now();
                        sess.broadcast(|| Msg::Output(data.clone()));
                    }
                }
            }
        })?;

        // Waiter: notice when the program exits.
        let s = session.clone();
        std::thread::Builder::new().name(format!("wait-{name}")).spawn(move || {
            let code = match child.wait() {
                Ok(st) => st.exit_code() as i32,
                Err(_) => -1,
            };
            // Give the reader a moment to pass on the last output first.
            std::thread::sleep(Duration::from_millis(150));
            let mut sess = s.lock().unwrap();
            sess.exit_code = Some(code);
            say!("marigold-keeper: session {} exited with code {code}", sess.name);
            sess.broadcast(|| Msg::Exit(code));
        })?;

        // What ran under this name before is this one now, or its name is taken.
        self.left.lock().unwrap().retain(|l| l.name != name);
        say!("marigold-keeper: started session {name} (pid {pid:?}, {limited})");
        Ok(info)
    }

    fn kill(&self, name: &str) -> Result<()> {
        let (session, _) = self.sessions.lock().unwrap().remove(name).context("no such session")?;
        let born = session.lock().unwrap().born_name.clone();
        self.mail_stays(&born, name);
        let pid = session.lock().unwrap().pid;
        if let Some(pid) = pid {
            // portable-pty starts the program as a session leader, so its pid is
            // also its process-group id: signal the whole group (claude + its tools).
            let pgid = nix::unistd::Pid::from_raw(pid as i32);
            let _ = nix::sys::signal::killpg(pgid, nix::sys::signal::Signal::SIGHUP);
            std::thread::spawn(move || {
                for _ in 0..30 {
                    std::thread::sleep(Duration::from_millis(100));
                    if session.lock().unwrap().exit_code.is_some() {
                        return;
                    }
                }
                let _ = nix::sys::signal::killpg(pgid, nix::sys::signal::Signal::SIGKILL);
            });
        }
        say!("marigold-keeper: killed session {name}");
        Ok(())
    }

    fn forget(&self, name: &str) -> Result<()> {
        let mut map = self.sessions.lock().unwrap();
        let (session, _) = map.get(name).context("no such session")?;
        if session.lock().unwrap().exit_code.is_none() {
            bail!("session {name:?} is still running; kill it instead");
        }
        let born = session.lock().unwrap().born_name.clone();
        map.remove(name);
        drop(map);
        self.mail_stays(&born, name);
        Ok(())
    }

    /// A session that goes can come again at once under the name it has now (a restart): what waits for it is found by that one then.
    fn mail_stays(&self, born: &str, name: &str) {
        for p in self.hub_queue.lock().unwrap().iter_mut().filter(|p| p.to == born) {
            p.to = name.into();
        }
    }

    fn rename(&self, name: &str, to: &str) -> Result<()> {
        if !proto::valid_name(to) {
            bail!("invalid name {to:?}: use letters, digits, '-', '_' or '.' (max 40)");
        }
        let mut map = self.sessions.lock().unwrap();
        if name == to {
            return Ok(());
        }
        if map.contains_key(to) || map.iter().any(|(n, (s, _))| n != name && s.lock().unwrap().born_name == to) {
            bail!("a session called {to:?} already exists");
        }
        let entry = map.remove(name).context("no such session")?;
        entry.0.lock().unwrap().name = to.to_string();
        map.insert(to.to_string(), entry);
        say!("marigold-keeper: renamed session {name} -> {to}");
        Ok(())
    }

    fn kill_all(&self) {
        let names: Vec<String> = self.sessions.lock().unwrap().keys().cloned().collect();
        for n in names {
            let _ = self.kill(&n);
        }
    }

    /// Serve one connection.
    fn handle(self: &Arc<Self>, stream: UnixStream) -> Result<()> {
        let mut reader = BufReader::new(stream.try_clone()?);
        let mut line = String::new();
        reader.read_line(&mut line)?;
        let req: Request = match serde_json::from_str(line.trim()) {
            Ok(r) => r,
            Err(e) => return reply(&stream, Response::err(format!("bad request: {e}"))),
        };
        match req {
            Request::List => reply(&stream, Response { ok: true, sessions: self.list(), left: self.left.lock().unwrap().clone(), ..Default::default() }),
            Request::Restore => {
                let why = self.restore();
                reply(&stream, Response { ok: true, text: (!why.is_empty()).then_some(why), ..Default::default() })
            }
            Request::LetGo => {
                self.left.lock().unwrap().clear();
                reply(&stream, Response::ok())
            }
            Request::Create { name, cwd, argv, resume, cols, rows } => {
                match self.create(name, cwd, argv, resume, cols, rows) {
                    Ok(info) => reply(&stream, Response { ok: true, session: Some(info), ..Default::default() }),
                    Err(e) => reply(&stream, Response::err(format!("{e:#}"))),
                }
            }
            Request::Status { name } => match self.get(&name) {
                Some((s, _)) => {
                    let info = s.lock().unwrap().info();
                    reply(&stream, Response { ok: true, session: Some(info), ..Default::default() })
                }
                None => reply(&stream, Response::err(format!("no session called {name:?}"))),
            },
            Request::Send { name, from, text } => match self.hub_send(&name, &from, &text) {
                Ok(what) => reply(&stream, Response { ok: true, text: Some(what.into()), ..Default::default() }),
                Err(e) => reply(&stream, Response::err(format!("{e:#}"))),
            },
            Request::Input { name, text, enter, expect } => match self.person_input(&name, &text, enter, expect.as_deref()) {
                Ok(()) => reply(&stream, Response::ok()),
                Err(e) => reply(&stream, Response::err(format!("{e:#}"))),
            },
            Request::TakeMail { name } => {
                let mail = self.hub_take(&name);
                reply(&stream, Response { ok: true, text: (!mail.is_empty()).then(|| mail.join("\n\n")), ..Default::default() })
            }
            Request::Peek { name } => match self.get(&name) {
                Some((s, _)) => {
                    let text = s.lock().unwrap().parser.screen().contents();
                    reply(&stream, Response { ok: true, text: Some(text), ..Default::default() })
                }
                None => reply(&stream, Response::err(format!("no session called {name:?}"))),
            },
            Request::Kill { name } => match self.kill(&name) {
                Ok(()) => reply(&stream, Response::ok()),
                Err(e) => reply(&stream, Response::err(format!("{name}: {e:#}"))),
            },
            Request::Forget { name } => match self.forget(&name) {
                Ok(()) => reply(&stream, Response::ok()),
                Err(e) => reply(&stream, Response::err(format!("{name}: {e:#}"))),
            },
            Request::Rename { name, to } => match self.rename(&name, &to) {
                Ok(()) => reply(&stream, Response::ok()),
                Err(e) => reply(&stream, Response::err(format!("{name}: {e:#}"))),
            },
            Request::Shutdown => {
                self.note(&mut HashMap::new(), true);
                reply(&stream, Response::ok())?;
                self.kill_all();
                std::thread::sleep(Duration::from_millis(300));
                remove_own_socket();
                std::process::exit(0);
            }
            Request::Attach { name, cols, rows } => {
                let Some((session, writer)) = self.get(&name) else {
                    return reply(&stream, Response::err(format!("no session called {name:?}")));
                };
                self.attach(stream, reader, session, writer, cols, rows)
            }
        }
    }

    fn attach(
        &self,
        stream: UnixStream,
        mut reader: BufReader<UnixStream>,
        session: SessionRef,
        writer: Writer,
        cols: u16,
        rows: u16,
    ) -> Result<()> {
        let id = self.next_client.fetch_add(1, Ordering::Relaxed);
        let (tx, rx) = mpsc::channel::<Msg>();
        let info;
        let resized;
        {
            // Under the session lock: queue the redraw first, then register, so no
            // output can slip in between the two.
            let mut s = session.lock().unwrap();
            let before = s.parser.screen().size();
            s.resize(cols, rows);
            resized = s.parser.screen().size() != before;
            let redraw = s.redraw_bytes();
            tx.send(Msg::Output(Arc::new(redraw))).ok();
            if let Some(code) = s.exit_code {
                tx.send(Msg::Exit(code)).ok();
            }
            s.clients.push((id, tx));
            info = s.info();
        }
        reply(&stream, Response { ok: true, session: Some(info), ..Default::default() })?;

        // Nudge the program's size so full-screen apps (like Claude's TUI) redraw,
        // but only when the attach kept the size: a new size already sent the
        // program a SIGWINCH, and Claude Code answers every one with a full
        // repaint, so a nudge on top would only repaint it twice more.
        if !resized {
            let s = session.clone();
            // Use the size current at nudge time, not the attach-time size: a client
            // (the GUI) often sends its real size right after attaching, and nudging
            // back to the attach size would undo it (the "terminal smaller than the
            // window" bug, 13 Nov).
            let _ = (cols, rows);
            std::thread::spawn(move || {
                let (r, c) = s.lock().unwrap().parser.screen().size();
                if r > 3 {
                    s.lock().unwrap().resize(c, r - 1);
                    std::thread::sleep(Duration::from_millis(60));
                    let (r2, c2) = s.lock().unwrap().parser.screen().size();
                    // Restore only if nobody resized in between; otherwise keep theirs.
                    if (r2, c2) == (r - 1, c) {
                        s.lock().unwrap().resize(c, r);
                    }
                }
            });
        }

        // Output pump: channel -> socket frames.
        let mut out = stream.try_clone()?;
        let pump = std::thread::spawn(move || {
            for msg in rx {
                let res = match msg {
                    Msg::Output(data) => proto::write_frame(&mut out, proto::OUTPUT, &data),
                    Msg::Exit(code) => proto::write_frame(&mut out, proto::EXIT, &code.to_be_bytes()),
                };
                if res.is_err() {
                    break;
                }
            }
        });

        // Input: socket frames -> PTY.
        loop {
            match proto::read_frame(&mut reader) {
                Ok((proto::INPUT, data)) => {
                    if let Some(unsent) = crate::hub::typed_state(&data) {
                        let mut s = session.lock().unwrap();
                        s.unsent = unsent;
                        s.last_key_ms = crate::live::now_ms();
                    }
                    let mut w = writer.lock().unwrap();
                    if w.write_all(&data).and_then(|_| w.flush()).is_err() {
                        break;
                    }
                }
                Ok((proto::RESIZE, data)) => {
                    if let Some((c, r)) = proto::parse_resize(&data) {
                        session.lock().unwrap().resize(c, r);
                    }
                }
                Ok((proto::DETACH, _)) | Err(_) => break,
                Ok(_) => {}
            }
        }
        session.lock().unwrap().clients.retain(|(cid, _)| *cid != id);
        let _ = stream.shutdown(std::net::Shutdown::Both);
        let _ = pump.join();
        Ok(())
    }
}

fn reply(mut stream: &UnixStream, resp: Response) -> Result<()> {
    let mut line = serde_json::to_vec(&resp)?;
    line.push(b'\n');
    stream.write_all(&line)?;
    stream.flush()?;
    Ok(())
}

/// The socket this keeper bound, and its inode.
static BOUND: std::sync::OnceLock<(std::path::PathBuf, u64)> = std::sync::OnceLock::new();

/// On shutdown, remove the socket this keeper bound, and only while it is still
/// ours. Before 21 Dec it removed the default path (`paths::socket_path()`),
/// which in a keeper started by `marigold` (MARIGOLD_SOCKET removed) is the real
/// keeper's socket: stopping a test keeper cut the real one off.
fn remove_own_socket() {
    use std::os::unix::fs::MetadataExt;
    if let Some((path, ino)) = BOUND.get()
        && std::fs::metadata(path).is_ok_and(|m| m.ino() == *ino)
    {
        let _ = std::fs::remove_file(path);
    }
}

/// Run the keeper on `socket` until it is told to shut down.
pub fn run(socket: &Path) -> Result<()> {
    if let Some(dir) = socket.parent() {
        std::fs::create_dir_all(dir)?;
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o700));
    }
    if socket.exists() {
        if UnixStream::connect(socket).is_ok() {
            bail!("another marigold-keeper is already running on {}", socket.display());
        }
        std::fs::remove_file(socket).ok(); // stale socket from a crash
    }
    let listener = UnixListener::bind(socket).with_context(|| format!("could not bind {}", socket.display()))?;
    say!("marigold-keeper: listening on {}", socket.display());
    if let Ok(meta) = std::fs::metadata(socket) {
        use std::os::unix::fs::MetadataExt;
        let _ = BOUND.set((socket.to_path_buf(), meta.ino()));
    }

    // A keeper started from a terminal must not die when that terminal closes.
    unsafe {
        libc::signal(libc::SIGHUP, libc::SIG_IGN);
    }

    let keeper = Keeper::new();
    let pump = keeper.clone();
    std::thread::spawn(move || pump.hub_pump());
    let notes = keeper.clone();
    std::thread::spawn(move || {
        let mut ended = HashMap::new();
        loop {
            std::thread::sleep(Duration::from_secs(3));
            notes.note(&mut ended, false);
        }
    });
    for conn in listener.incoming() {
        let Ok(stream) = conn else { continue };
        let k = keeper.clone();
        std::thread::spawn(move || {
            if let Err(e) = k.handle(stream) {
                say!("marigold-keeper: connection error: {e:#}");
            }
        });
    }
    Ok(())
}
