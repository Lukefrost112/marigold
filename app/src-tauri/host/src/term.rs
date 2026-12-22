//! Your own terminals: a shell in a pseudo-terminal, nothing to do with the
//! keeper's sessions. On Windows the shell is the one WSL starts (`wsl.exe`).
//! They live as long as the window does.

use anyhow::{Context, Result};
use portable_pty::{Child, ChildKiller, CommandBuilder, MasterPty, PtySize, native_pty_system};
use std::collections::HashMap;
use std::io::{Read, Write};
use std::sync::mpsc::{Sender, channel};
use std::sync::{Arc, Condvar, Mutex};

/// Output the page has not drawn yet. More than this and the shell has to wait,
/// so `yes` or a huge log can't fill the memory or freeze the window, and Ctrl+C
/// is not buried under seconds of old output.
pub const AHEAD: usize = 256 * 1024;
/// The most in one message: the page draws it without dropping frames.
const PIECE: usize = 64 * 1024;

pub enum Event {
    Data(Vec<u8>),
    /// The shell has ended; nothing follows.
    Exit(u32),
}

#[derive(Default)]
struct Flow {
    state: Mutex<Waiting>,
    changed: Condvar,
}

#[derive(Default)]
struct Waiting {
    /// Read, not sent yet: many small reads leave as one message.
    read: Vec<u8>,
    /// Sent, not drawn yet.
    sent: usize,
    closed: bool,
    ended: bool,
}

impl Flow {
    fn change(&self, f: impl FnOnce(&mut Waiting)) {
        f(&mut self.state.lock().unwrap());
        self.changed.notify_all();
    }
    /// Keep what was read, then wait while there is too much.
    fn read(&self, bytes: &[u8]) {
        self.change(|w| w.read.extend_from_slice(bytes));
        let w = self.state.lock().unwrap();
        drop(self.changed.wait_while(w, |w| w.read.len() + w.sent > AHEAD && !w.closed).unwrap());
    }
    /// The next message for the page; none once all of it is sent.
    fn next(&self) -> Option<Vec<u8>> {
        let w = self.state.lock().unwrap();
        let mut w = self.changed.wait_while(w, |w| !w.ended && (w.read.is_empty() || (w.sent > AHEAD / 2 && !w.closed))).unwrap();
        if w.read.is_empty() {
            return None;
        }
        let n = w.read.len().min(PIECE);
        let rest = w.read.split_off(n);
        w.sent += n;
        let piece = std::mem::replace(&mut w.read, rest);
        self.changed.notify_all();
        Some(piece)
    }
}

struct Term {
    input: Sender<Vec<u8>>,
    master: Box<dyn MasterPty + Send>,
    killer: Box<dyn ChildKiller + Send + Sync>,
    flow: Arc<Flow>,
}

/// The open terminals, by the number [`Terms::open`] gave.
#[derive(Clone, Default)]
pub struct Terms(Arc<Mutex<(u32, HashMap<u32, Term>)>>);

fn size(cols: u16, rows: u16) -> PtySize {
    // A zero-sized terminal crashes some programs, a huge one the console host.
    PtySize { cols: cols.clamp(2, 1000), rows: rows.clamp(1, 500), pixel_width: 0, pixel_height: 0 }
}

/// Session `name` in a terminal window of the system's own: the program itself, with nothing of Marigold's window between.
pub fn outside(name: &str) -> std::io::Result<()> {
    if !marigold_core::proto::valid_name(name) {
        return Err(std::io::Error::other("not a session's name"));
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const NEW_CONSOLE: u32 = 0x10;
        let distro = marigold_core::paths::wsl_distro();
        let helper = marigold_core::client::linux_helper();
        let inside = ["-d", &distro, "--exec", &helper, "attach", name];
        let mut tried = std::process::Command::new("wt.exe").args(["-w", "new", "new-tab", "--title", name, "wsl.exe"]).args(inside).spawn();
        if tried.is_err() {
            // No Windows Terminal: the old console window.
            tried = std::process::Command::new("wsl.exe").args(inside).creation_flags(NEW_CONSOLE).spawn();
        }
        tried.map(drop)
    }
    #[cfg(not(windows))]
    {
        let marigold = marigold_core::paths::find_program("marigold").unwrap_or_else(|| "marigold".into());
        let own = std::env::var("TERMINAL").ok().filter(|t| !t.is_empty());
        let known = [("x-terminal-emulator", "-e"), ("kitty", "--"), ("ghostty", "-e"), ("alacritty", "-e"), ("foot", "--"), ("gnome-terminal", "--"), ("konsole", "-e"), ("xterm", "-e")];
        for (program, flag) in own.iter().map(|t| (t.as_str(), "-e")).chain(known) {
            if let Some(p) = marigold_core::paths::find_program(program) {
                let mut child = std::process::Command::new(p).arg(flag).arg(&marigold).args(["attach", name]).spawn()?;
                std::thread::spawn(move || child.wait());
                return Ok(());
            }
        }
        Err(std::io::Error::other(format!("No terminal program was found. In one of yours: marigold attach {name}")))
    }
}

/// The person's login shell, in `cwd` (a Linux path) or at home when that is gone.
pub fn shell(cwd: &str) -> CommandBuilder {
    // Windows may not look into /mnt/c through WSL; by its own name it can.
    let there = crate::files::local(cwd).is_dir();
    #[cfg(windows)]
    {
        let mut c = CommandBuilder::new("wsl.exe");
        c.args(["-d", &marigold_core::paths::wsl_distro(), "--cd", if there { cwd } else { "~" }]);
        c.env("COLORTERM", "truecolor");
        c.env("WSLENV", "COLORTERM");
        c
    }
    #[cfg(not(windows))]
    {
        let mut c = CommandBuilder::new_default_prog();
        c.cwd(if there { cwd.to_string() } else { marigold_core::paths::linux_home() });
        c.env("TERM", "xterm-256color");
        c.env("COLORTERM", "truecolor");
        c
    }
}

impl Terms {
    pub fn open(&self, command: CommandBuilder, cols: u16, rows: u16, out: impl Fn(Event) + Send + 'static) -> Result<u32> {
        let pair = native_pty_system().openpty(size(cols, rows)).context("no terminal could be opened")?;
        let mut child: Box<dyn Child + Send + Sync> = pair.slave.spawn_command(command).context("the shell did not start")?;
        drop(pair.slave);
        let mut reader = pair.master.try_clone_reader()?;
        let mut writer = pair.master.take_writer()?;
        let flow = Arc::new(Flow::default());
        let (input, typed) = channel::<Vec<u8>>();
        let id = {
            let mut map = self.0.lock().unwrap();
            map.0 += 1;
            let id = map.0;
            map.1.insert(id, Term { input, master: pair.master, killer: child.clone_killer(), flow: flow.clone() });
            id
        };
        // Its own thread: a program that does not read must not block the window.
        std::thread::spawn(move || {
            for bytes in typed {
                if writer.write_all(&bytes).and_then(|()| writer.flush()).is_err() {
                    break;
                }
            }
        });
        let (done, ended) = channel::<u32>();
        let page = flow.clone();
        std::thread::spawn(move || {
            while let Some(piece) = page.next() {
                out(Event::Data(piece));
            }
            out(Event::Exit(ended.recv().unwrap_or(1)));
        });
        std::thread::spawn(move || {
            let mut buf = vec![0u8; 32 * 1024];
            loop {
                match reader.read(&mut buf) {
                    Ok(0) | Err(_) => break,
                    Ok(n) => flow.read(&buf[..n]),
                }
            }
            flow.change(|w| w.ended = true);
        });
        let terms = self.clone();
        std::thread::spawn(move || {
            let code = child.wait().map_or(1, |s| s.exit_code());
            let _ = done.send(code);
            // Windows ends the output only once its side of the terminal is closed.
            terms.forget(id);
        });
        Ok(id)
    }

    fn forget(&self, id: u32) {
        let gone = self.0.lock().unwrap().1.remove(&id);
        if let Some(t) = gone {
            t.flow.change(|w| w.closed = true);
        }
    }

    pub fn input(&self, id: u32, bytes: Vec<u8>) {
        if let Some(t) = self.0.lock().unwrap().1.get(&id) {
            let _ = t.input.send(bytes);
        }
    }

    pub fn resize(&self, id: u32, cols: u16, rows: u16) {
        if let Some(t) = self.0.lock().unwrap().1.get(&id) {
            let _ = t.master.resize(size(cols, rows));
        }
    }

    /// The page has drawn `n` more bytes.
    pub fn drawn(&self, id: u32, n: usize) {
        if let Some(t) = self.0.lock().unwrap().1.get(&id) {
            t.flow.change(|w| w.sent = w.sent.saturating_sub(n));
        }
    }

    /// End the shell; its [`Event::Exit`] follows.
    pub fn close(&self, id: u32) {
        if let Some(t) = self.0.lock().unwrap().1.get_mut(&id) {
            t.flow.change(|w| w.closed = true);
            // The Windows console asks where the cursor is when it starts and cannot
            // end before it knows: closed that early, the page never answered.
            #[cfg(windows)]
            let _ = t.input.send(b"\x1b[1;1R".to_vec());
            let _ = t.killer.kill();
        }
    }

    pub fn close_all(&self) {
        let ids: Vec<u32> = self.0.lock().unwrap().1.keys().copied().collect();
        ids.into_iter().for_each(|id| self.close(id));
    }

    pub fn count(&self) -> usize {
        self.0.lock().unwrap().1.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc::Receiver;
    use std::time::{Duration, Instant};

    /// A shell both systems have.
    fn sh(script: &str) -> CommandBuilder {
        let mut c = CommandBuilder::new(if cfg!(windows) { "wsl.exe" } else { "sh" });
        if cfg!(windows) {
            c.args(["-d", &wsl(), "--exec", "sh"]);
        }
        c.args(["-c", script]);
        c
    }
    fn wsl() -> String {
        std::env::var("MARIGOLD_WSL_DISTRO").unwrap_or_else(|_| "Debian".into())
    }
    fn open(t: &Terms, script: &str) -> (u32, Receiver<Event>) {
        let (tx, rx) = channel();
        let id = t.open(sh(script), 80, 24, move |e| drop(tx.send(e))).unwrap();
        (id, rx)
    }
    /// Everything until the exit, drawn at once; answers the console's questions
    /// (ConPTY asks where the cursor is before it shows anything).
    fn all(t: &Terms, id: u32, rx: &Receiver<Event>, until: &str) -> (String, Option<u32>) {
        let mut s = Vec::new();
        loop {
            match rx.recv_timeout(Duration::from_secs(20)).expect("the terminal went quiet") {
                Event::Data(d) => {
                    t.drawn(id, d.len());
                    if d.windows(4).any(|w| w == b"\x1b[6n") {
                        t.input(id, b"\x1b[1;1R".to_vec());
                    }
                    s.extend(d);
                    if !until.is_empty() && String::from_utf8_lossy(&s).contains(until) {
                        return (String::from_utf8_lossy(&s).into(), None);
                    }
                }
                Event::Exit(c) => return (String::from_utf8_lossy(&s).into(), Some(c)),
            }
        }
    }

    #[test]
    fn a_shell_talks_both_ways_and_reports_its_exit() {
        let t = Terms::default();
        let (id, rx) = open(&t, "printf 'ask>'; read x; echo \"got=$x\"; exit 3");
        all(&t, id, &rx, "ask>");
        t.input(id, "héllo\r".into());
        let (s, code) = all(&t, id, &rx, "");
        assert!(s.contains("got=héllo"), "{s:?}");
        assert_eq!(code, Some(3));
        let end = Instant::now() + Duration::from_secs(5);
        while t.count() > 0 {
            assert!(Instant::now() < end, "forgotten once it ended");
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    #[test]
    fn typing_arrives_in_order() {
        let t = Terms::default();
        let (id, rx) = open(&t, "stty -echo; printf 'ask>'; read x; echo \"<$x>\"");
        all(&t, id, &rx, "ask>");
        let text: String = (0..500).map(|i| char::from(b'a' + (i % 26) as u8)).collect();
        text.bytes().for_each(|b| t.input(id, vec![b]));
        t.input(id, b"\r".to_vec());
        let (s, _) = all(&t, id, &rx, "");
        // The console wraps long lines itself: compare without the breaks.
        let flat: String = s.chars().filter(|c| c.is_ascii_lowercase() || *c == '<' || *c == '>').collect();
        assert!(flat.contains(&format!("<{text}>")), "{s:?}");
    }

    #[test]
    fn a_flood_waits_for_the_page_and_can_be_closed() {
        let t = Terms::default();
        let (id, rx) = open(&t, "yes some-long-line-of-output");
        // Draw nothing: it must stop by itself.
        let mut got = 0;
        while let Ok(e) = rx.recv_timeout(Duration::from_secs(2)) {
            let Event::Data(d) = e else { panic!("ended early") };
            if d.windows(4).any(|w| w == b"\x1b[6n") {
                t.input(id, b"\x1b[1;1R".to_vec());
            }
            got += d.len();
            assert!(got < AHEAD * 2, "kept sending: {got}");
        }
        assert!(got >= AHEAD / 2, "stopped too early: {got}");
        t.drawn(id, got);
        assert!(matches!(rx.recv_timeout(Duration::from_secs(5)), Ok(Event::Data(_))), "goes on once drawn");
        t.close(id);
        loop {
            match rx.recv_timeout(Duration::from_secs(10)).expect("closing did not end it") {
                Event::Data(_) => {}
                Event::Exit(_) => break,
            }
        }
    }

    #[test]
    fn many_open_and_close_at_once_and_odd_sizes_are_harmless() {
        let t = Terms::default();
        let open: Vec<_> = (0..12).map(|_| open(&t, "cat")).collect();
        for (id, _) in &open {
            for (c, r) in [(0, 0), (1, 1), (u16::MAX, u16::MAX), (80, 24)] {
                t.resize(*id, c, r);
            }
        }
        t.close_all();
        for (_, rx) in &open {
            while let Event::Data(_) = rx.recv_timeout(Duration::from_secs(15)).expect("still open") {}
        }
        // Gone ones are ignored.
        t.input(open[0].0, b"x".to_vec());
        t.resize(open[0].0, 80, 24);
        t.close(999);
    }

    #[test]
    fn a_folder_that_is_gone_still_gives_a_shell() {
        let t = Terms::default();
        let (tx, rx) = channel();
        let id = t.open(shell("/no/such/folder"), 80, 24, move |e| drop(tx.send(e))).unwrap();
        t.input(id, b"exit 0\r".to_vec());
        assert_eq!(all(&t, id, &rx, "").1, Some(0));
    }
}
