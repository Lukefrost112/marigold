//! `marigold`: command-line front end for marigold-keeper.

use anyhow::{Context, Result, bail};
use marigold_core::agent::Agent;
use marigold_core::client;
use marigold_core::proto::{self, Request, Status};
use std::io::{Read, Write};
use std::path::PathBuf;
use std::time::Duration;

const HELP: &str = "\
marigold - keep Claude Code sessions alive after you close the terminal

USAGE:
  marigold new <name> [folder] [--resume <id>] [-d] [-- <program> <args>...]
        start a session (default program: claude --name <name>) and attach to it;
        -d = start it but do not attach
  marigold resume [search] [-d] [--all]
        pick a past Claude conversation (newest first, filtered by the words
        in <search>) and start `claude --resume <id>` in its folder
  marigold ls [--json]          list sessions with their status
  marigold attach [name]        a session in this terminal, as its own program shows it (no name: pick one);
                                Ctrl+\\ leaves it running
  marigold hub                  all sessions as tabs of one kitty window (needs the terminal kitty)
  marigold peek <name>          print the session's screen as plain text
  marigold send <name> <text>   type a message into a session (queued while it is busy)
  marigold mcp                  let sessions write to each other: an MCP server for Claude Code
  marigold kill <name>          stop a session (its program is closed)
  marigold forget <name>        remove an exited session from the list
  marigold rename <name> <new>  give a session a new name
  marigold icon [name|none]     inside a session: the picture it goes by in Marigold (no name: list them)
  marigold doing <words>        inside a session: the tiny line under its name, what it is doing
  marigold hook                 (for Claude Code hooks) record live status; silent
  marigold setup [--remove]  let Claude Code, agy (Gemini) and Codex (ChatGPT) tell Marigold when they need you (their hooks), or take that out
  marigold setup --limits    also show how much of the week is used (through Claude Code's status line)
  marigold version           which version this is
  marigold limits            ask agy (Gemini) and Codex (ChatGPT) how much of the week is used, if that was a while ago
  marigold made              what the sessions made and changed, as JSON (for the search)
  marigold where             what Marigold finds on this machine (JSON)
  marigold restore              open again what ran before the computer or the keeper was restarted
  marigold keeper restart       after an update: close every session, start the new keeper, open them again
  marigold keeper stop          stop the keeper (closes every session! marigold restore opens them again)

The keeper starts by itself the first time you run marigold.
";

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    // Hook mode first and alone: silent, fast, always exit 0 (see live.rs).
    if args.first().map(String::as_str) == Some("hook") {
        // `marigold hook --agy`: called by Antigravity CLI (see live::from_antigravity).
        // `--codex`: by Codex (live::from_codex).
        marigold_core::live::run_hook(match args.get(1).map(String::as_str) { Some("--agy") => Agent::Gemini, Some("--codex") => Agent::ChatGPT, _ => Agent::Claude });
        std::process::exit(0);
    }
    // `marigold statusline --agy`: agy's status line (see gemini_usage.rs).
    if args.first().map(String::as_str) == Some("statusline") && args.get(1).map(String::as_str) != Some("--agy") {
        marigold_core::setup::statusline(&args[1..]);
        std::process::exit(0);
    }
    if args.first().map(String::as_str) == Some("statusline") {
        marigold_core::gemini_usage::run();
        std::process::exit(0);
    }
    let code = match run(&args) {
        Ok(c) => c,
        Err(e) => {
            eprintln!("marigold: {e:#}");
            1
        }
    };
    std::process::exit(code);
}

fn run(args: &[String]) -> Result<i32> {
    let Some(cmd) = args.first() else {
        print!("{HELP}");
        return Ok(0);
    };
    let rest = &args[1..];
    if wants_help(cmd, rest) {
        print!("{HELP}");
        return Ok(0);
    }
    match cmd.as_str() {
        "new" => {
            let mut rest = rest.to_vec();
            // In a guest's turn the name says so. Else "there is one already" would tell of a private one.
            if marigold_core::guard::not_for_it().map_err(anyhow::Error::msg)?.is_some() && let Some(i) = (0..rest.len()).find(|i| !rest[*i].starts_with('-') && (*i == 0 || !["-r", "--resume"].contains(&rest[i - 1].as_str()))) {
                let n = &mut rest[i];
                n.push_str("-guest"); println!("It is called {n}."); }
            cmd_new(&rest)
        }
        "resume" | "r" => cmd_resume(rest),
        "ls" | "list" => cmd_ls(rest.iter().any(|a| a == "--json")),
        "attach" | "a" => rest.first().map_or_else(attach_which, |name| attach(name)),
        "hub" => cmd_hub(),
        // Hidden: relays for Marigold's Windows window (see bridge.rs).
        "bridge" => marigold_core::bridge::run_bridge().map(|_| 0),
        "pipe" => marigold_core::bridge::run_pipe().map(|_| 0),
        "version" | "--version" | "-V" => {
            println!("marigold {}", env!("CARGO_PKG_VERSION"));
            Ok(0)
        }
        "where" => {
            marigold_core::before::move_in(&marigold_core::paths::bases());
            println!("{}", serde_json::to_string(&marigold_core::setup::here())?);
            Ok(0)
        }
        "made" => {
            println!("{}", serde_json::to_string(&marigold_core::made::all()?)?);
            Ok(0)
        }
        "limits" => {
            // Both at once: each asks over the network.
            let gemini = std::thread::spawn(marigold_core::gemini_usage::refresh);
            let chatgpt = marigold_core::codex_usage::refresh();
            println!("{}", if gemini.join().unwrap_or(false) || chatgpt { "new" } else { "as before" });
            Ok(0)
        }
        "setup" => {
            print!("{}", marigold_core::setup::run(rest)?);
            Ok(0)
        }
        "mcp" => marigold_core::mcp::run().map(|_| 0),
        "send" => {
            // From inside a session it is that session; from a plain terminal, "terminal".
            let from = marigold_core::before::session().and_then(|n| n.into_string().ok()).unwrap_or_else(|| "terminal".into());
            let to = need(rest, 0, "name")?;
            let text = rest[1..].join(" ");
            let text = marigold_core::guard::may_send(to, &text).map_err(anyhow::Error::msg)?;
            let r = client::request(&Request::Send { name: to.into(), from, text })?;
            println!("{}", r.text.unwrap_or_default());
            Ok(0)
        }
        "icon" => cmd_icon(rest.first().map(String::as_str)),
        "doing" => {
            let name = marigold_core::before::session().and_then(|n| n.into_string().ok()).filter(|n| proto::valid_name(n)).context("marigold doing works inside a session (this terminal isn't one)")?;
            marigold_core::live::set_doing(&name, &rest.join(" ")).context("this session has said nothing to Marigold yet")?;
            Ok(0)
        }
        "peek" => {
            marigold_core::guard::may_reach(need(rest, 0, "name")?).map_err(anyhow::Error::msg)?;
            let r = client::request(&Request::Peek { name: need(rest, 0, "name")?.into() })?;
            print!("{}", r.text.unwrap_or_default());
            Ok(0)
        }
        "kill" => {
            marigold_core::guard::may_reach(need(rest, 0, "name")?).map_err(anyhow::Error::msg)?;
            client::request(&Request::Kill { name: need(rest, 0, "name")?.into() })?;
            Ok(0)
        }
        "rename" => {
            #[cfg(unix)]
            marigold_core::remote::renamed(need(rest, 0, "name")?, need(rest, 1, "new name")?)?;
            client::request(&Request::Rename {
                name: need(rest, 0, "name")?.into(),
                to: need(rest, 1, "new name")?.into(),
            })?;
            Ok(0)
        }
        "forget" => {
            client::request(&Request::Forget { name: need(rest, 0, "name")?.into() })?;
            Ok(0)
        }
        "restore" => restore(),
        "keeper" if rest.first().map(String::as_str) == Some("restart") => keeper_restart(rest.iter().any(|a| a == "--yes")),
        "keeper" if rest.first().map(String::as_str) == Some("stop") => {
            match client::connect_existing() {
                Ok(s) => match close(client::request_on(s, &Request::List)?)? {
                    0 => println!("keeper stopped"),
                    n => println!("keeper stopped, with {n} sessions. To open them again: marigold restore"),
                },
                Err(_) => println!("keeper was not running"),
            }
            Ok(0)
        }
        "-h" | "--help" | "help" => {
            print!("{HELP}");
            Ok(0)
        }
        other => bail!("unknown command {other:?} (try marigold --help)"),
    }
}

/// `marigold new --help` explains, and starts or stops nothing. After `--` it is for the session's program; in what is sent, only words.
fn wants_help(cmd: &str, rest: &[String]) -> bool {
    let of = if matches!(cmd, "send" | "doing") { rest.get(..1).unwrap_or_default() } else { rest };
    of.iter().take_while(|a| *a != "--").any(|a| a == "--help" || a == "-h")
}

fn restore() -> Result<i32> {
    let n = client::request(&Request::List)?.left.len();
    if n == 0 {
        println!("Nothing to open again.");
        return Ok(0);
    }
    let why = client::request(&Request::Restore)?.text;
    let failed = why.as_deref().map_or(0, |w| w.lines().count());
    println!("{} opened again{}", n - failed, why.map(|w| format!(". Not these:\n{w}")).unwrap_or_default());
    Ok(if failed == 0 { 0 } else { 1 })
}

/// End the keeper that runs, and write down what it had: it may be older than that list. How many there are to open again.
fn close(list: marigold_core::proto::Response) -> Result<usize> {
    use marigold_core::again;
    let runs: Vec<_> = list.sessions.into_iter().filter(|s| s.status != Status::Exited).collect();
    let file = again::path();
    let mut all: Vec<_> = list.left.into_iter().filter(|l| runs.iter().all(|s| s.name != l.name)).collect();
    all.extend(again::note(&runs, &marigold_core::live::read_all(&marigold_core::live::status_dir()), &again::load(&file)));
    let socket = marigold_core::paths::socket_path();
    client::request_on(client::connect_existing()?, &Request::Shutdown)?;
    for _ in 0..100 {
        if std::os::unix::net::UnixStream::connect(&socket).is_err() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    // The sessions get three seconds to end by themselves; a conversation can't be opened while it still is.
    let there = |pid: u32| std::path::Path::new(&format!("/proc/{pid}")).exists();
    for _ in 0..50 {
        if !runs.iter().filter_map(|s| s.pid).any(there) {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    again::save(&file, &all).context("could not write down what ran")?;
    Ok(all.len())
}

/// The keeper of today, with the sessions of the one that runs.
fn keeper_restart(yes: bool) -> Result<i32> {
    if marigold_core::before::session().is_some() {
        bail!("this terminal is inside a session, and that would close too. Open a plain terminal and run it there");
    }
    let Ok(old) = client::connect_existing() else {
        client::connect()?;
        println!("No keeper ran. One does now.");
        return restore();
    };
    let list = client::request_on(old, &Request::List)?;
    if !yes && list.sessions.iter().any(|s| s.status != Status::Exited) {
        cmd_ls(false)?;
        print!("\nThese close, and open again in their conversations. One that works stops in the middle of it.\nGo on? [y/N] ");
        std::io::Write::flush(&mut std::io::stdout())?;
        let mut answer = String::new();
        std::io::stdin().read_line(&mut answer)?;
        if !answer.trim().to_lowercase().starts_with('y') {
            println!("Nothing was changed.");
            return Ok(1);
        }
    }
    let n = close(list)?;
    client::connect()?;
    println!("The keeper is {} now.", env!("CARGO_PKG_VERSION"));
    if n == 0 { Ok(0) } else { restore() }
}

fn need<'a>(args: &'a [String], i: usize, what: &str) -> Result<&'a str> {
    args.get(i).map(String::as_str).with_context(|| format!("missing <{what}> (try marigold --help)"))
}

/// `marigold icon NAME`, run inside a session: the picture it goes by in Marigold. `none` takes it away.
fn cmd_icon(icon: Option<&str>) -> Result<i32> {
    use marigold_core::prefs::{Change, ICONS, SessionPrefs};
    let Some(icon) = icon else {
        println!("{}", ICONS.join(" "));
        return Ok(0);
    };
    let started_as = marigold_core::before::session().and_then(|n| n.into_string().ok()).ok_or_else(|| anyhow::anyhow!("marigold icon works inside a session (this terminal isn't one)"))?;
    let pids = marigold_core::live::ancestors();
    let mut why = None;
    SessionPrefs::edit(&SessionPrefs::path(), |p| {
        let name = p.name_by_pid(&pids).unwrap_or(&started_as).to_string();
        let icon = (icon != "none").then(|| icon.to_string());
        p.apply(Change::Icon { name, icon }, &[]).unwrap_or_else(|e| (why = Some(e), false).1)
    })?;
    match why {
        Some(e) => bail!(e),
        None => Ok(0),
    }
}

fn cmd_new(args: &[String]) -> Result<i32> {
    let mut name = None;
    let mut folder = None;
    let mut resume = None;
    let mut detached = false;
    let mut argv = Vec::new();
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "--" => {
                argv = it.by_ref().cloned().collect();
            }
            "--resume" | "-r" => resume = Some(it.next().context("--resume needs a session id")?.clone()),
            "-d" | "--detached" => detached = true,
            other if other.starts_with('-') => bail!("marigold new doesn't know {other} (what is for the session's own program goes after --)"),
            _ if name.is_none() => name = Some(a.clone()),
            _ if folder.is_none() => folder = Some(a.clone()),
            other => bail!("unexpected argument {other:?}"),
        }
    }
    let name = name.context("missing <name>")?;
    let folder = match folder {
        Some(f) => PathBuf::from(f),
        None => std::env::current_dir()?,
    };
    let cwd = std::fs::canonicalize(&folder).with_context(|| format!("folder not found: {}", folder.display()))?;
    let (cols, rows) = term_size().unwrap_or((120, 36));
    client::request(&Request::Create {
        name: name.clone(),
        cwd: cwd.to_string_lossy().into_owned(),
        argv,
        resume,
        cols,
        rows,
    })?;
    if detached || !is_tty() {
        println!("started {name} in {}", cwd.display());
        return Ok(0);
    }
    attach(&name)
}

/// `marigold resume [search] [-d] [--all]`: numbered list of past conversations,
/// read a number, start (or switch to) the session.
fn cmd_resume(args: &[String]) -> Result<i32> {
    use marigold_core::history;
    let detached = args.iter().any(|a| a == "-d" || a == "--detached");
    let show_all = args.iter().any(|a| a == "--all");
    let query: Vec<&str> = args.iter().map(String::as_str).filter(|a| !a.starts_with('-')).collect();
    let query = query.join(" ");
    let all = history::scan(&history::projects_dir());
    let found: Vec<&history::Conversation> = all.iter().filter(|c| c.matches(&query)).collect();
    if found.is_empty() {
        println!("No past conversations match {query:?} (looked in {}).", history::projects_dir().display());
        return Ok(1);
    }
    let sessions = match client::connect_existing() {
        Ok(s) => client::request_on(s, &Request::List)?.sessions,
        Err(_) => Vec::new(),
    };
    let limit = if show_all { found.len() } else { found.len().min(20) };
    let home = std::env::var("HOME").unwrap_or_default();
    for (i, c) in found.iter().take(limit).enumerate() {
        let folder = if !home.is_empty() && c.cwd.starts_with(&home) { format!("~{}", &c.cwd[home.len()..]) } else { c.cwd.clone() };
        let live = match c.live_in(&sessions) {
            Some(s) => format!("  [open: {}]", s.name),
            None => String::new(),
        };
        let label: String = c.label().chars().take(70).collect();
        println!("{:>3}. {label}{live}", i + 1);
        println!("     {folder} · {}", history::relative_time(history::ago(c.modified)));
    }
    if found.len() > limit {
        println!("     … {} more (add search words, or --all)", found.len() - limit);
    }
    if !is_tty() {
        return Ok(0);
    }
    print!("Resume which? [1-{limit}, Enter = cancel] ");
    std::io::stdout().flush()?;
    let mut line = String::new();
    std::io::stdin().read_line(&mut line)?;
    let Ok(n) = line.trim().parse::<usize>() else { return Ok(0) };
    let Some(c) = found.get(n.wrapping_sub(1)).filter(|_| n >= 1 && n <= limit) else {
        bail!("no conversation number {n}");
    };
    if let Some(s) = c.live_in(&sessions) {
        println!("Already open as {}; attaching.", s.name);
        return if detached { Ok(0) } else { attach(&s.name) };
    }
    if !std::path::Path::new(&c.cwd).is_dir() {
        bail!("its folder no longer exists: {}", c.cwd);
    }
    let taken: Vec<&str> = sessions.iter().map(|s| s.name.as_str()).collect();
    let name = history::session_name_for(&c.cwd, &taken);
    let (cols, rows) = term_size().unwrap_or((120, 36));
    client::request(&Request::Create {
        name: name.clone(),
        cwd: c.cwd.clone(),
        argv: vec![],
        resume: Some(c.id.clone()),
        cols,
        rows,
    })?;
    if detached {
        println!("started {name} in {}", c.cwd);
        return Ok(0);
    }
    attach(&name)
}

fn cmd_ls(json: bool) -> Result<i32> {
    let sessions = match client::connect_existing() {
        Ok(s) => client::request_on(s, &Request::List)?.sessions,
        Err(_) => Vec::new(),
    };
    let mut sessions = sessions;
    // In a guest's turn the private ones aren't there, and nothing says so.
    if let Some(private) = marigold_core::guard::not_for_it().map_err(anyhow::Error::msg)? { sessions.retain(|s| !private.contains(&s.name)); }
    marigold_core::live::look_again(&mut sessions);
    marigold_core::live::apply_from_disk(&mut sessions);
    if json {
        println!("{}", serde_json::to_string_pretty(&sessions)?);
        return Ok(0);
    }
    if sessions.is_empty() {
        println!("No sessions. Start one with: marigold new <name> <folder>");
        return Ok(0);
    }
    let home = std::env::var("HOME").unwrap_or_default();
    println!("{:<18} {:<10} {:<34} NOW", "NAME", "STATUS", "FOLDER");
    for s in sessions {
        let mark = match s.status {
            Status::Working => "●",
            Status::Waiting => "!",
            Status::Idle => "○",
            Status::Exited => "×",
        };
        let folder = if !home.is_empty() && s.cwd.starts_with(&home) {
            format!("~{}", &s.cwd[home.len()..])
        } else {
            s.cwd.clone()
        };
        let now = marigold_core::live::now_ms();
        let mut what = s.activity.clone();
        if let Some(since) = s.since_ms {
            let secs = now.saturating_sub(since) / 1000;
            let t = marigold_core::live::elapsed(secs);
            what = match s.status {
                Status::Working | Status::Waiting => format!("{what} · {t}"),
                _ => format!("{what} · {t} ago"),
            };
        }
        if !s.note.is_empty() {
            what = format!("{what} · {}", s.note);
        }
        println!("{:<18} {} {:<8} {:<34} {}", s.name, mark, s.status.label(), folder, what);
    }
    Ok(0)
}

/// Write a kitty session file with one tab per running session and open it.
fn cmd_hub() -> Result<i32> {
    let sessions: Vec<_> = client::request(&Request::List)?
        .sessions
        .into_iter()
        .filter(|s| s.status != Status::Exited)
        .collect();
    if sessions.is_empty() {
        println!("No running sessions. Start one with: marigold new <name> <folder>");
        return Ok(1);
    }
    let me = std::env::current_exe()?;
    let file = marigold_core::paths::runtime_dir().join("hub.kitty-session");
    std::fs::create_dir_all(file.parent().unwrap())?;
    std::fs::write(&file, kitty_session(&me.to_string_lossy(), &sessions))?;
    let kitty = marigold_core::paths::find_program("kitty").context("kitty not found")?;
    std::process::Command::new(kitty)
        .args(["--detach", "--class", "marigold-hub", "--title", "Marigold", "--session"])
        .arg(&file)
        .stdin(std::process::Stdio::null())
        .spawn()
        .context("could not start kitty")?
        .wait()?;
    println!("opened kitty with {} tab(s)", sessions.len());
    Ok(0)
}

/// Build the kitty session file (see `kitty --session` in kitty's docs:
/// `new_tab <title>`, `cd <dir>`, `launch <cmd>`).
pub fn kitty_session(program: &str, sessions: &[proto::SessionInfo]) -> String {
    let mut out = String::from("# written by `marigold hub`\n");
    for s in sessions {
        out.push_str(&format!("new_tab {}\n", s.name));
        out.push_str(&format!("cd {}\n", s.cwd));
        out.push_str(&format!("launch --title {} {} attach {}\n", s.name, shell_quote(program), s.name));
    }
    out
}

fn shell_quote(s: &str) -> String {
    if s.chars().all(|c| c.is_ascii_alphanumeric() || "/-_.".contains(c)) {
        s.to_string()
    } else {
        format!("'{}'", s.replace('\'', "'\\''"))
    }
}

// ---------------------------------------------------------------------------
// Raw terminal attach
// ---------------------------------------------------------------------------

fn is_tty() -> bool {
    unsafe { libc::isatty(0) == 1 && libc::isatty(1) == 1 }
}

fn term_size() -> Option<(u16, u16)> {
    let mut ws: libc::winsize = unsafe { std::mem::zeroed() };
    if unsafe { libc::ioctl(1, libc::TIOCGWINSZ, &mut ws) } == 0 && ws.ws_col > 0 {
        Some((ws.ws_col, ws.ws_row))
    } else {
        None
    }
}

/// Puts the terminal in raw mode and restores it when dropped.
struct RawMode(libc::termios);

impl RawMode {
    fn enable() -> Result<Self> {
        unsafe {
            let mut t: libc::termios = std::mem::zeroed();
            if libc::tcgetattr(0, &mut t) != 0 {
                bail!("stdin is not a terminal");
            }
            let saved = t;
            libc::cfmakeraw(&mut t);
            libc::tcsetattr(0, libc::TCSANOW, &t);
            Ok(RawMode(saved))
        }
    }
}

impl Drop for RawMode {
    fn drop(&mut self) {
        unsafe {
            libc::tcsetattr(0, libc::TCSANOW, &self.0);
        }
        // Undo modes the program may have turned on: mouse reporting, bracketed
        // paste, focus events, kitty keyboard protocol, alternate screen, hidden cursor.
        let reset = b"\x1b[?1000l\x1b[?1002l\x1b[?1003l\x1b[?1006l\x1b[?2004l\x1b[?1004l\x1b[<10u\x1b[?1049l\x1b[?25h\x1b[0m";
        let _ = std::io::stdout().write_all(reset);
        let _ = std::io::stdout().flush();
    }
}

/// Ctrl+\ arrives as 0x1c, or as `ESC [ 92 ; 5 u` when the kitty keyboard
/// protocol is on.
pub fn find_detach(buf: &[u8]) -> Option<usize> {
    if let Some(i) = buf.iter().position(|&b| b == 0x1c) {
        return Some(i);
    }
    let pat = b"\x1b[92;5u";
    buf.windows(pat.len()).position(|w| w == pat)
}

/// `marigold attach` alone: the way in when you don't know the name, or the window doesn't open.
fn attach_which() -> Result<i32> {
    let mut sessions = client::request(&Request::List)?.sessions;
    sessions.retain(|s| s.exit_code.is_none());
    if sessions.is_empty() {
        println!("No session is running. `marigold restore` opens what ran before, `marigold resume` an old conversation.");
        return Ok(1);
    }
    for (i, s) in sessions.iter().enumerate() {
        println!("{:>3}. {}   {}", i + 1, s.name, s.cwd);
    }
    if !is_tty() {
        return Ok(0);
    }
    print!("Which one? [1-{}, Enter = cancel] ", sessions.len());
    std::io::stdout().flush()?;
    let mut line = String::new();
    std::io::stdin().read_line(&mut line)?;
    let line = line.trim();
    if line.is_empty() {
        return Ok(0);
    }
    let by_number = line.parse::<usize>().ok().and_then(|n| sessions.get(n.wrapping_sub(1)));
    let Some(s) = by_number.or_else(|| sessions.iter().find(|s| s.name == line)) else { bail!("no session {line:?}") };
    println!("Ctrl+\\ leaves it running.");
    attach(&s.name)
}

fn attach(name: &str) -> Result<i32> {
    if !is_tty() {
        bail!("attach needs a terminal");
    }
    let (cols, rows) = term_size().unwrap_or((120, 36));
    let mut conn = client::attach(name, cols, rows)?;
    let mut writer = conn.writer()?;
    let raw = RawMode::enable()?;

    // Input + resize thread. Polls the terminal size every 250 ms (simpler than a
    // SIGWINCH handler and good enough for a human dragging a window).
    let mut input_writer = conn.writer()?;
    std::thread::spawn(move || {
        let mut stdin = std::io::stdin();
        let mut buf = [0u8; 4096];
        let mut last = (cols, rows);
        loop {
            // poll(2) with a timeout so we can also check for resizes.
            let mut pfd = libc::pollfd { fd: 0, events: libc::POLLIN, revents: 0 };
            let ready = unsafe { libc::poll(&mut pfd, 1, 250) };
            if let Some(size) = term_size()
                && size != last
            {
                last = size;
                if input_writer.resize(size.0, size.1).is_err() {
                    break;
                }
            }
            if ready <= 0 {
                continue;
            }
            let n = match stdin.read(&mut buf) {
                Ok(0) | Err(_) => {
                    input_writer.detach();
                    break;
                }
                Ok(n) => n,
            };
            if let Some(i) = find_detach(&buf[..n]) {
                if i > 0 {
                    let _ = input_writer.send_input(&buf[..i]);
                }
                // A small window would leave it small: Marigold reads its menus from the screen.
                if last.0 < 120 || last.1 < 30 {
                    let _ = input_writer.resize(120, 36);
                }
                input_writer.detach();
                break;
            }
            if input_writer.send_input(&buf[..n]).is_err() {
                break;
            }
        }
    });

    // Output: frames -> stdout, until EXIT or the connection closes (detach).
    let mut stdout = std::io::stdout();
    let mut exit = None;
    loop {
        match proto::read_frame(&mut conn.reader) {
            Ok((proto::OUTPUT, data)) => {
                stdout.write_all(&data)?;
                stdout.flush()?;
            }
            Ok((proto::EXIT, data)) if data.len() == 4 => {
                exit = Some(i32::from_be_bytes([data[0], data[1], data[2], data[3]]));
                break;
            }
            Ok(_) => {}
            Err(_) => break,
        }
    }
    writer.detach();
    drop(raw);
    match exit {
        Some(code) => {
            println!("\r\n[{name} exited with code {code}; `marigold forget {name}` removes it]");
            // Give the user a moment to read the message when this runs in a hub tab.
            std::thread::sleep(Duration::from_millis(300));
        }
        None => println!("\r\n[detached from {name}; it keeps running. `marigold attach {name}` to come back]"),
    }
    Ok(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detach_keys() {
        assert_eq!(find_detach(b"abc\x1cdef"), Some(3));
        assert_eq!(find_detach(b"ab\x1b[92;5u"), Some(2));
        assert_eq!(find_detach(b"plain"), None);
    }

    #[test]
    fn kitty_session_file() {
        let s = proto::SessionInfo {
            name: "beam".into(),
            cwd: "/home/a/Projects/beam".into(),
            argv: vec![],
            pid: None,
            status: Status::Idle,
            activity: String::new(),
            created: 0,
            quiet_secs: 0,
            exit_code: None,
            attached: 0,
            doing: None,
            note: String::new(),
            since_ms: None,
            live: false,
            tool: None,
            agents: Vec::new(),
            workflows: Vec::new(),
            jobs: Vec::new(),
        };
        let out = kitty_session("/usr/bin/marigold", &[s]);
        assert!(out.contains("new_tab beam\ncd /home/a/Projects/beam\nlaunch --title beam /usr/bin/marigold attach beam\n"));
    }
}
