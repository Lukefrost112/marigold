//! Marigold : the keeper's sessions as a chat. Claude Code keeps
//! running in its own terminal; this window reads its conversation and types
//! into it through the keeper, without ever resizing it.
#![cfg_attr(windows, windows_subsystem = "windows")]

mod remote;

use marigold_core::agent::Agent;
use marigold_core::chat::{self, Question, Tail, Update};
use marigold_core::group;
use marigold_core::heavy::Heavy;
use marigold_core::live::{self, HookRecord};
use marigold_core::prefs::{Change, Project, SessionPrefs, TagColor};
use marigold_core::proto::{Request, SessionInfo, Status};
use marigold_core::{client, mode, transcript};
use marigold_host::chats::{Chats, Stamp};
use marigold_host::desk::{self, Folders, Limits, Past};
use marigold_host::files::{self, Served, Shown};
use marigold_host::skills;
use marigold_host::term::{self, Event, Terms};
use marigold_host::voice::{self, Recording, Whisper};
use marigold_host::work;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};
use tauri::ipc::{Channel, InvokeResponseBody};
use tauri::webview::PageLoadEvent;
use tauri::{AppHandle, Emitter, Listener, Manager, State, WebviewUrl, WebviewWindow, WebviewWindowBuilder, WindowEvent};
use tauri_plugin_global_shortcut::{Code, GlobalShortcutExt, Modifiers, Shortcut, ShortcutState};
use tauri_plugin_opener::OpenerExt;
use tauri_plugin_window_state::StateFlags;

/// How often the session list is read, and the open conversation.
const LIST_EVERY: Duration = Duration::from_secs(1);
const CHAT_EVERY: Duration = Duration::from_millis(300);

/// A session as the page needs it.
#[derive(Clone, PartialEq, Serialize)]
struct Row {
    name: String,
    cwd: String,
    agent: Agent,
    status: Status,
    /// At its prompt because of an error; `note` says which.
    failed: bool,
    /// Its answer ended with a question, `note`, and nobody has answered it.
    asks: bool,
    activity: String,
    note: String,
    /// What it is doing, in its own words.
    doing: Option<String>,
    tool: Option<String>,
    since_ms: Option<u64>,
    agents: usize,
    /// What runs under it: subagents, workflows, commands in the background.
    work: work::Work,
    color: Option<TagColor>,
    icon: Option<String>,
    pinned: bool,
    project: Option<String>,
}

#[derive(Clone, PartialEq, Serialize)]
struct Before {
    name: String,
    cwd: String,
}

#[derive(Clone, PartialEq, Serialize)]
struct Sessions {
    rows: Vec<Row>,
    projects: Vec<Project>,
    /// What ran before the last restart and can be opened again.
    left: Vec<Before>,
    /// The heavy jobs of all sessions, where a queue for them is in use.
    heavy: Vec<Heavy>,
    error: Option<String>,
    /// The running keeper takes typed messages (it knows `Request::Input`).
    can_type: bool,
}

#[derive(Default)]
struct Shared {
    selected: Option<String>,
    /// Bumped by `select`: the follower starts over and sends everything again.
    generation: u64,
    /// What the page still has of the chat it turned to.
    have: Option<Stamp>,
    sessions: Vec<SessionInfo>,
    left: Vec<marigold_core::again::Left>,
    heavy: Vec<Heavy>,
    records: HashMap<String, HookRecord>,
    last: Option<Sessions>,
}

type Db = Mutex<Shared>;

fn row(s: &SessionInfo, p: &SessionPrefs) -> Row {
    Row {
        name: s.name.clone(),
        cwd: s.cwd.clone(),
        agent: Agent::of(&s.argv),
        status: work::shown_status(s),
        failed: live::failed(s),
        asks: live::asks(s) && (s.since_ms.is_none() || p.let_be.get(&s.name) != s.since_ms.as_ref()),
        activity: s.activity.clone(),
        note: s.note.clone(),
        doing: s.doing.clone(),
        tool: s.tool.clone(),
        since_ms: s.since_ms,
        agents: s.all_agents().filter(|a| a.ended.is_none()).count(),
        work: work::of(s),
        color: p.color(&s.name),
        icon: p.icons.get(&s.name).cloned(),
        pinned: p.pinned.contains(&s.name),
        project: p.project_of(&s.name, &s.cwd).map(str::to_string),
    }
}

/// Tell the page how the list is now, if that is news. The arrangement is read here, under the lock, so a list made
/// before a change can never follow the one made after it.
fn show_list(app: &AppHandle, db: &mut Shared, error: Option<String>, can_type: bool) {
    let prefs = desk::prefs();
    desk::in_order(&mut db.sessions, &prefs.order);
    // With an error the rows are the last ones known: they go on in Linux, and the page says that it connects again.
    let now = Sessions { rows: db.sessions.iter().map(|s| row(s, &prefs)).collect(), projects: prefs.projects.clone(), left: if error.is_none() { db.left.iter().map(|l| Before { name: l.name.clone(), cwd: l.cwd.clone() }).collect() } else { Vec::new() }, heavy: db.heavy.clone(), error, can_type };
    if db.last.as_ref() != Some(&now) {
        ask_for_you(app, db.last.as_ref(), &now);
        db.last = Some(now.clone());
        let _ = app.emit("sessions", now);
    }
}

/// The number on the taskbar button: one of the ten pictures side by side in badge.png (scripts/badge.mjs), 1 to 9 and "9+".
#[cfg(windows)]
fn badge(n: usize) -> Option<tauri::image::Image<'static>> {
    const SIDE: usize = 32;
    let all = tauri::image::Image::from_bytes(include_bytes!("../icons/badge.png")).ok()?;
    let (row, at) = (all.width() as usize * 4, n.checked_sub(1)?.min(9) * SIDE * 4);
    let one = all.rgba().chunks_exact(row).flat_map(|line| line[at..at + SIDE * 4].to_vec()).collect();
    Some(tauri::image::Image::new_owned(one, SIDE as u32, SIDE as u32))
}

/// Is the main window the one you are in? Noted when it changes: asking the window waits for the main thread, and that one can be waiting
/// for the list, which is held here. Then neither goes on.
static IN_FRONT: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(true);

/// How many wait for you stands in the window's title and on its taskbar button, so also in Alt+Tab. One that begins to wait while
/// you are in another program makes the taskbar button flash: no sound, and nothing in the way.
fn ask_for_you(app: &AppHandle, before: Option<&Sessions>, now: &Sessions) {
    let waits = |s: &Sessions| s.rows.iter().filter(|r| r.status == Status::Waiting || r.asks).map(|r| r.name.clone()).collect::<Vec<_>>();
    let (was, is) = (before.map(waits), waits(now));
    let Some(w) = app.get_webview_window("main").filter(|_| was.as_ref() != Some(&is)) else { return };
    let _ = w.set_title(&match &is[..] {
        [] => "Marigold".into(),
        [one] => format!("{one} needs you · Marigold"),
        more => format!("{} sessions need you · Marigold", more.len()),
    });
    #[cfg(windows)]
    let _ = w.set_overlay_icon(badge(is.len()));
    // Not for those that waited already when it was opened.
    let new = was.is_some_and(|was| is.iter().any(|n| !was.contains(n)));
    if new && !test_run() && !IN_FRONT.load(std::sync::atomic::Ordering::Relaxed) {
        let _ = w.request_user_attention(Some(tauri::UserAttentionType::Informational));
    }
}

/// Ask for a session that cannot exist: an older keeper does not even know the question.
fn keeper_takes_input() -> bool {
    let ask = Request::Input { name: String::new(), text: String::new(), enter: false, expect: None };
    !matches!(client::request(&ask), Err(e) if format!("{e:#}").contains("unknown variant"))
}

fn follow_sessions(app: AppHandle) {
    let mut can_type = None;
    loop {
        let (mut sessions, left, error) = match client::request(&Request::List) {
            Ok(r) => (r.sessions, r.left, None),
            Err(e) => (Vec::new(), Vec::new(), Some(format!("{e:#}"))),
        };
        live::look_again(&mut sessions);
        let records = live::apply_from_disk(&mut sessions);
        let heavy = marigold_core::heavy::now(&sessions, &records);
        if error.is_none() {
            desk::follow_renames(&desk::prefs(), &sessions);
        }
        if error.is_some() {
            can_type = None; // another keeper may come
        } else if can_type.is_none() {
            can_type = Some(keeper_takes_input());
        }
        let db = app.state::<Db>();
        let mut db = db.lock().unwrap();
        if error.is_none() {
            db.sessions = sessions;
            db.left = left;
            db.records = records;
            db.heavy = heavy;
        }
        show_list(&app, &mut db, error, can_type.unwrap_or(true));
        drop(db);
        std::thread::sleep(LIST_EVERY);
    }
}

#[derive(Clone, Serialize)]
struct ChatEvent {
    session: String,
    generation: u64,
    /// The first since the page turned to this session: not news, but how it is.
    first: bool,
    /// What the page has of this chat once it has taken this; it gives it back to `select`.
    stamp: Stamp,
    /// No conversation file yet (nothing said, or not a Claude session).
    missing: bool,
    update: Option<Update>,
}

/// The chats that were read: the one on the page, and the others so that going there takes no time.
type Read = Mutex<Chats>;
/// Wakes `follow_chat`, which else looks only every `CHAT_EVERY`.
static FOLLOWER: OnceLock<std::thread::Thread> = OnceLock::new();

/// The conversation file of a session, when it has one: Claude Code's, or agy's (Gemini).
fn chat_file(s: &SessionInfo, records: &HashMap<String, HookRecord>) -> Option<PathBuf> {
    // What its hooks say it has now; a Gemini one resumed says so only after the first message, and its chat is there
    // before.
    let id = live::record_for(records, s).and_then(|r| r.session_id.clone()).or_else(|| Agent::conversation(&s.argv).map(str::to_string))?;
    transcript::file_of(Agent::of(&s.argv), &s.cwd, &id).filter(|p| p.is_file())
}

/// Reads the chats nobody has opened yet, one after the other, and those of which only the end was read.
fn read_ahead(app: AppHandle) {
    loop {
        std::thread::sleep(Duration::from_millis(400));
        let (selected, sessions, records) = {
            let db = app.state::<Db>();
            let db = db.lock().unwrap();
            (db.selected.clone(), db.sessions.clone(), db.records.clone())
        };
        let read = app.state::<Read>();
        // The one on the page goes first, and `follow_chat` begins it.
        let on = selected.and_then(|n| sessions.iter().find(|s| s.name == n)).and_then(|s| chat_file(s, &records));
        if let Some(p) = &on {
            let (has, short) = { let c = read.lock().unwrap(); (c.has(p), c.is_short(p)) };
            if !has {
                continue;
            }
            if short {
                let whole = Tail::recent(p.clone());
                read.lock().unwrap().put(whole);
                continue;
            }
        }
        let next = sessions.iter().filter(|s| s.status != Status::Exited).filter_map(|s| chat_file(s, &records)).find(|p| !read.lock().unwrap().has(p));
        match next {
            Some(p) if !read.lock().unwrap().full() => {
                let tail = Tail::recent(p);
                read.lock().unwrap().put_ahead(tail);
            }
            _ => std::thread::sleep(Duration::from_secs(2)),
        }
    }
}

fn follow_chat(app: AppHandle) {
    let _ = FOLLOWER.set(std::thread::current());
    // Which reading of which file the page follows.
    let mut on: Option<(u64, PathBuf, u64)> = None;
    let mut answered = 0;
    let mut missing: Option<u64> = None;
    let mut asked: Option<(u64, Option<Question>)> = None;
    let mut menu: Option<(u64, Option<chat::Menu>)> = None;
    let mut may_do: Option<(u64, Option<&'static str>)> = None;
    let mut tick = 0u32;
    let mut grown: Option<u64> = None;
    // Since when agy shows something nobody here can read.
    let mut left = desk::Left::default();
    let mut odd: Option<(u64, u32)> = None;
    loop {
        std::thread::park_timeout(CHAT_EVERY);
        tick = tick.wrapping_add(1);
        let (generation, have, session, path) = {
            let db = app.state::<Db>();
            let db = db.lock().unwrap();
            let Some(s) = db.selected.as_ref().and_then(|n| db.sessions.iter().find(|s| s.name == *n)) else { continue };
            (db.generation, db.have, s.clone(), chat_file(s, &db.records))
        };
        // agy and Codex say what they have open, and what waits in their queue, only on their screen.
        let agent = Agent::of(&session.argv);
        let gemini = agent == Agent::Gemini && session.status != Status::Exited;
        let tells = gemini || agent == Agent::ChatGPT && session.status != Status::Exited;
        let panel = tells.then(|| screen_text(&session.name).ok()).flatten();
        let path = path.filter(|p| {
            let Some(screen) = panel.as_deref() else { return true };
            let at_rest = session.status == Status::Idle && live::now_ms().saturating_sub(session.created * 1000) > 10_000;
            left.shows(&session.name, p, p.metadata().and_then(|m| m.modified()).ok(), chat::agy_fresh(screen), at_rest)
        });
        let event = |missing, stamp, update| ChatEvent { session: session.name.clone(), generation, first: answered != generation, stamp, missing, update };
        match path {
            Some(path) => {
                missing = None;
                let read = app.state::<Read>();
                if !read.lock().unwrap().has(&path) {
                    let tail = Tail::quick(path.clone());
                    read.lock().unwrap().put(tail);
                }
                // What came by remote control has its words only on the screen. Asked for before the chats are locked.
                let wants = session.status == Status::Working && read.lock().unwrap().get(&path).is_some_and(|(_, t)| t.wants_screen());
                let screen = wants.then(|| screen_text(&session.name).ok()).flatten();
                let mut read = read.lock().unwrap();
                let Some(id) = read.get(&path).map(|(id, _)| id) else { continue };
                // Another session, another conversation in it (/clear), or the same one read from further back: start over.
                let now = (generation, path, id);
                if on.as_ref() != Some(&now) {
                    read.turn_to(&now.1, have.filter(|_| answered != generation));
                    on = Some(now.clone());
                }
                let Some((_, t)) = read.get(&now.1) else { continue };
                // What an earlier run of this conversation left in its queue is gone with that program.
                t.forget_queued_before(session.created * 1000);
                // At its prompt it has read everything (a moment's grace: the list is up to a second old).
                if session.status == Status::Idle {
                    t.forget_queued_before(live::now_ms().saturating_sub(5000));
                }
                if let Some(s) = screen {
                    t.see(&s);
                }
                if tells {
                    t.see_agy(panel.as_deref().filter(|_| session.status == Status::Working));
                }
                if let Some(u) = t.poll() {
                    let _ = app.emit("chat", event(false, (id, t.given()), Some(u)));
                    answered = generation;
                }
            }
            None if missing != Some(generation) => {
                missing = Some(generation);
                on = None;
                let _ = app.emit("chat", event(true, (0, 0), None));
                answered = generation;
            }
            None => {}
        }
        // While this window goes through Claude's lists itself, what is on the screen is no menu for the person.
        let Ok(_free) = keyboard_of(&session.name).try_lock() else { continue };
        // The question on its screen, while it waits for one. Theirs says it by itself: what the service makes of
        // it can be from an older version.
        let question = if tells {
            screen_text(&session.name).ok().filter(|s| chat::menu(s).is_none() && chat::in_the_way("", s).is_some()).and_then(|s| chat::question(&s))
        } else {
            (session.status == Status::Waiting).then(|| screen_text(&session.name).ok()).flatten().and_then(|s| chat::question(&s))
        };
        if asked.as_ref() != Some(&(generation, question.clone())) {
            let _ = app.emit("question", serde_json::json!({ "session": session.name, "question": question }));
            asked = Some((generation, question));
        }
        // A menu that a command opened. Nothing else tells of it, so its screen is read, every other time.
        let new = menu.as_ref().is_none_or(|(g, _)| *g != generation);
        if new || tick % 2 == 0 {
            // With one of theirs open the session counts as waiting.
            let may = tells || Agent::of(&session.argv) == Agent::Claude && matches!(session.status, Status::Idle | Status::Working);
            let shows = may.then(|| screen_text(&session.name).ok()).flatten();
            // What it may do without asking. While something is open it isn't said, and hasn't changed.
            let says = shows.as_deref().and_then(mode::read);
            if may_do.as_ref().is_none_or(|(g, m)| *g != generation || says.is_some() && *m != says) {
                let _ = app.emit("mode", serde_json::json!({ "session": session.name, "mode": says }));
                may_do = Some((generation, says));
            }
            let open = shows.and_then(|s| chat::menu(&s));
            // Not at once: while it starts there is no prompt either.
            let open = open.or_else(|| {
                let m = panel.as_deref().filter(|_| gemini).and_then(chat::agy_elsewhere);
                odd = m.is_some().then(|| odd.filter(|(g, _)| *g == generation).map_or((generation, 1), |(g, n)| (g, n + 1)));
                m.filter(|_| odd.is_some_and(|(_, n)| n > 5))
            });
            // A list that doesn't fit: more room, when nobody looks at the session in a terminal of their own.
            if tells && session.attached == 0 && grown != Some(generation) && open.as_ref().is_some_and(chat::Menu::is_part) {
                grown = Some(generation);
                let _ = client::attach(&session.name, 120, 60);
            }
            if new || menu.as_ref().is_some_and(|(_, m)| *m != open) {
                let _ = app.emit("menu", serde_json::json!({ "session": session.name, "menu": open }));
                menu = Some((generation, open));
            }
        }
    }
}

fn screen_text(name: &str) -> anyhow::Result<String> {
    Ok(client::request(&Request::Peek { name: name.into() })?.text.unwrap_or_default())
}

fn input(name: String, text: String, enter: bool, expect: Option<String>) -> Result<(), String> {
    let done = if enter && expect.is_none() { chat::say(&name, &text) } else { client::request(&Request::Input { name, text, enter, expect }).map(drop) };
    done.map_err(|e| {
        let e = format!("{e:#}");
        if e.contains("unknown variant") {
            "Read-only: Marigold's background service is older than this window. In a plain terminal: marigold keeper restart".into()
        } else {
            e
        }
    })
}

#[tauri::command]
fn sessions(db: State<'_, Db>) -> Option<Sessions> {
    db.lock().unwrap().last.clone()
}

#[tauri::command]
fn select(db: State<'_, Db>, name: String, have: Option<Stamp>) -> u64 {
    let mut db = db.lock().unwrap();
    db.selected = Some(name);
    db.have = have;
    db.generation += 1;
    if let Some(t) = FOLLOWER.get() {
        t.unpark();
    }
    db.generation
}

#[tauri::command(async)]
fn send(name: String, text: String) -> Result<(), String> {
    let _one = keyboard(&name);
    to_session(&name)?;
    // A command opens its menu a moment after it was sent: what follows it at once waits to see that.
    static LAST: Mutex<Option<(String, std::time::Instant)>> = Mutex::new(None);
    let since = LAST.lock().unwrap().as_ref().and_then(|(n, at)| (*n == name).then_some(*at));
    loop {
        // Here too, not only in the keeper: the one that runs may be older than this window.
        let screen = screen_text(&name).unwrap_or_default();
        if let Some(why) = chat::in_the_way(&name, &screen) {
            return Err(why);
        }
        if is_gemini(&name) && chat::agy_elsewhere(&screen).is_some() {
            return Err(format!("{name} has no place to write a message now: see what it shows, or open its terminal"));
        }
        if since.is_none_or(|at| at.elapsed() > Duration::from_millis(1200)) {
            break;
        }
        std::thread::sleep(Duration::from_millis(60));
    }
    let command = text.starts_with('/').then(|| name.clone());
    input(name.clone(), text, true, None)?;
    if command.is_some() {
        unknown_command(&name)?;
    }
    *LAST.lock().unwrap() = command.map(|n| (n, std::time::Instant::now()));
    Ok(())
}

fn agent_of(name: &str) -> Agent {
    client::request(&Request::List).ok().and_then(|r| r.sessions.iter().find(|s| s.name == name).map(|s| Agent::of(&s.argv))).unwrap_or(Agent::Other)
}

fn is_gemini(name: &str) -> bool {
    agent_of(name) == Agent::Gemini
}

/// A "/" command that agy or Codex doesn't know stays in its prompt, and the next message would be added to it: out again, and said.
fn unknown_command(name: &str) -> Result<(), String> {
    let agent = agent_of(name);
    if agent == Agent::ChatGPT {
        return match chat::unknown_to_codex(|| chat::live_screen(name), |k, a| typed(name, k, a)).map_err(|e| format!("{e:#}"))? {
            Some(c) => Err(format!("ChatGPT doesn't know {c}")),
            None => Ok(()),
        };
    }
    let gemini = agent == Agent::Gemini;
    // It says so after some 400 ms.
    for _ in 0..if gemini { 20 } else { 0 } {
        std::thread::sleep(Duration::from_millis(60));
        let Ok(screen) = screen_text(name) else { continue };
        if chat::menu(&screen).is_some() {
            break;
        }
        let Some(line) = Some(&screen).and_then(|s| s.lines().rev().find(|l| l.starts_with(chat::AGY_UNKNOWN)).map(|l| l.trim_end().to_string())) else { continue };
        typed(name, "\x15", &line).map_err(|e| format!("{e:#}"))?;
        return Err(format!("Gemini doesn't know {}", &line[chat::AGY_UNKNOWN.len()..]));
    }
    Ok(())
}

/// With what is in the agent's queue, and without waiting for its turn to end ([`desk::send_now`]).
#[tauri::command(async)]
fn send_now(name: String, text: String) -> Result<(), String> {
    let _one = keyboard(&name);
    to_session(&name)?;
    desk::send_now(&name, &text).map_err(|e| format!("{e:#}"))
}

/// Move, pin, colour, group: one change to how the sessions are arranged.
#[tauri::command(async)]
fn arrange(app: AppHandle, change: Change) -> Result<(), String> {
    let db = app.state::<Db>();
    let names: Vec<String> = db.lock().unwrap().sessions.iter().map(|s| s.name.clone()).collect();
    desk::arrange(change, &names).map_err(|e| format!("{e:#}"))?;
    let mut db = db.lock().unwrap();
    if let Some((None, can_type)) = db.last.as_ref().map(|l| (l.error.clone(), l.can_type)) {
        show_list(&app, &mut db, None, can_type);
    }
    Ok(())
}

/// What it asked at the end of its answer needs no reply.
#[tauri::command(async)]
fn let_be(app: AppHandle, name: String) -> Result<(), String> {
    let db = app.state::<Db>();
    let Some(asked) = db.lock().unwrap().sessions.iter().find(|s| s.name == name).and_then(|s| s.since_ms) else { return Ok(()) };
    desk::arrange(marigold_core::prefs::Change::LetBe { name, asked }, &[]).map_err(|e| format!("{e:#}"))?;
    let mut db = db.lock().unwrap();
    if let Some((None, can_type)) = db.last.as_ref().map(|l| (l.error.clone(), l.can_type)) {
        show_list(&app, &mut db, None, can_type);
    }
    Ok(())
}

/// One thing to say in Marigold's own notification window: which session, what kind of news, and what it wants.
#[derive(Clone, Serialize, Deserialize)]
struct News {
    name: String,
    kind: String,
    text: String,
}

/// What the window hasn't taken yet: it is made at the first one, and its page needs a moment.
type Notes = Mutex<Vec<News>>;

/// Say it in the corner of the screen. Not in a test run, and not over a game, a film or a presentation.
#[tauri::command(async)]
fn notify(app: AppHandle, news: News) -> Result<(), String> {
    if test_run() || remote::full_screen() {
        return Ok(());
    }
    app.state::<Notes>().lock().unwrap().push(news);
    if app.get_webview_window("note").is_some() {
        return app.emit_to("note", "note", ()).map_err(|e| e.to_string());
    }
    let args = app.config().app.windows[0].additional_browser_args.clone().unwrap_or_default();
    // It never takes the keyboard: whoever is typing goes on typing.
    WebviewWindowBuilder::new(&app, "note", WebviewUrl::App("index.html?note".into()))
        .additional_browser_args(&args)
        .title("Marigold notifications")
        .inner_size(NOTE_WIDTH, 100.0)
        .decorations(false)
        .resizable(false)
        .shadow(false)
        .transparent(true)
        .always_on_top(true)
        .skip_taskbar(true)
        .focused(false)
        .focusable(false)
        .visible(false)
        .build()
        .map(drop)
        .map_err(|e| e.to_string())
}

/// The page of the notification window takes what is new.
#[tauri::command]
fn notes(notes: State<'_, Notes>) -> Vec<News> {
    std::mem::take(&mut *notes.lock().unwrap())
}

const NOTE_WIDTH: f64 = 392.0;

/// As high as what is in it, at the lower end corner of the main screen, over the taskbar; 0: nothing is left to say.
#[tauri::command]
fn note_size(app: AppHandle, height: f64) {
    let Some(w) = app.get_webview_window("note") else { return };
    if height <= 0.0 {
        return appears(&w, false);
    }
    if let Ok(Some(m)) = w.primary_monitor() {
        let (area, k) = (m.work_area(), m.scale_factor());
        let size = tauri::PhysicalSize::new((NOTE_WIDTH * k).round() as u32, ((height * k).ceil() as u32).min(area.size.height));
        let at = tauri::PhysicalPosition::new(area.position.x + area.size.width as i32 - size.width as i32, area.position.y + area.size.height as i32 - size.height as i32);
        // There first: when it comes from a screen with another scale, Windows resizes it on the way (392 wide became 261, and the text
        // was cut off). That can move it too, so it is put there once more.
        let _ = w.set_position(at);
        let _ = w.set_size(size);
        let _ = w.set_position(at);
    }
    appears(&w, true);
}

/// `show()` would take the keyboard from the program you are in.
#[cfg(windows)]
fn appears(w: &WebviewWindow, on: bool) {
    use windows_sys::Win32::UI::WindowsAndMessaging::{SW_HIDE, SW_SHOWNOACTIVATE, ShowWindow};
    if let Ok(h) = w.hwnd() {
        // SAFETY: our own window, which lives as long as `w`.
        unsafe { ShowWindow(h.0 as _, if on { SW_SHOWNOACTIVATE } else { SW_HIDE }) };
    }
}
#[cfg(not(windows))]
fn appears(w: &WebviewWindow, on: bool) {
    let _ = if on { w.show() } else { w.hide() };
}

/// A notification was pressed: Marigold comes to the front with that session.
#[tauri::command]
fn note_open(app: AppHandle, name: String) {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.unminimize();
        let _ = w.show();
        let _ = w.set_focus();
        let _ = w.emit_to("main", "go", name);
    }
}

/// Choice `index` of the question the person saw, and of no other ([`chat::answer`]).
#[tauri::command(async)]
fn answer(name: String, question: Question, index: usize) -> Result<(), String> {
    let _one = keyboard(&name);
    let mut failed = None;
    let keys = |k: &str, anchor: &str| {
        input(name.clone(), k.into(), false, Some(anchor.into())).map_err(|e| {
            failed = Some(e);
            anyhow::anyhow!("not typed")
        })
    };
    let r = chat::answer(&question, index, || chat::live_screen(&name), keys);
    r.map_err(|e| failed.unwrap_or_else(|| format!("{e:#}")))
}

/// An answer in the person's own words, or back to the choices.
#[tauri::command(async)]
fn answer_text(name: String, question: Question, text: Option<String>, index: Option<usize>) -> Result<(), String> {
    let _one = keyboard(&name);
    if let (Some(i), Some(t)) = (index, &text) {
        return chat::write_choice(&question, i, t, || chat::live_screen(&name), |k, a| typed(&name, k, a)).map_err(|e| format!("{e:#}"));
    }
    chat::write_answer(&question, text.as_deref(), || chat::live_screen(&name), |k, a| typed(&name, k, a)).map_err(|e| format!("{e:#}"))
}

/// Choice `index` of an open menu; keys for one that has no choices to press; and out of it.
#[tauri::command(async)]
fn menu_choose(app: AppHandle, name: String, question: Question, index: usize, once: bool) -> Result<(), String> {
    let _one = keyboard(&name);
    let before = chat::live_screen(&name).unwrap_or_default();
    chat::choose(&question, index, once, || chat::live_screen(&name), |k, a| typed(&name, k, a)).map_err(|e| format!("{e:#}"))?;
    put_back(&app, &name, &before);
    Ok(())
}

/// Gemini's /rewind puts the old message back into its prompt, where the next one would be added to it: out of there, and
/// into the message box.
fn put_back(app: &AppHandle, name: &str, before: &str) {
    if !before.contains("Rewind Conversation") {
        return;
    }
    let text = desk::take_out_of_prompt(|| chat::live_screen(name), |k| input(name.into(), k.into(), false, None).map_err(anyhow::Error::msg));
    if let Some(text) = text {
        let _ = app.emit("draft", serde_json::json!({ "session": name, "text": text }));
    }
}

#[tauri::command(async)]
fn menu_key(app: AppHandle, name: String, key: String, hint: String) -> Result<Option<chat::Menu>, String> {
    let keys = match key.as_str() {
        "up" => "\x1b[A",
        "down" => "\x1b[B",
        "right" => "\x1b[C",
        "left" => "\x1b[D",
        "enter" => "\r",
        "space" => " ",
        "tab" => "\t",
        // A letter only if the menu says what it does: "s to use this session only".
        k if k.len() == 1 && k.as_bytes()[0].is_ascii_lowercase() && hint.split(" · ").any(|p| p.starts_with(&format!("{k} to "))) => k,
        _ => return Err(format!("no such key: {key}")),
    };
    if hint.trim().is_empty() {
        return Err("no menu".into());
    }
    let look = || chat::live_screen(&name).map_err(|e| format!("{e:#}"));
    // What only `agy_elsewhere` reads has its last line as its hint.
    let was = look()?;
    let odd = chat::menu(&was).is_none() && is_gemini(&name);
    let open = || look().map(|s| if odd { chat::agy_elsewhere(&s).or_else(|| chat::menu(&s)) } else { chat::menu(&s) });
    let before = open()?;
    typed(&name, keys, &hint).map_err(|e| format!("{e:#}"))?;
    // What it looks like now, at once: the next look at the screen is half a second away.
    for _ in 0..12 {
        std::thread::sleep(Duration::from_millis(30));
        let now = open()?;
        if now != before {
            if now.is_none() {
                put_back(&app, &name, &was);
            }
            return Ok(now);
        }
    }
    Ok(before)
}

#[tauri::command(async)]
fn menu_close(name: String) -> Result<(), String> {
    let _one = keyboard(&name);
    if is_gemini(&name) && let Some(m) = chat::live_screen(&name).ok().and_then(|s| chat::agy_elsewhere(&s)) {
        return typed(&name, "\x1b", &m.hint).map_err(|e| format!("{e:#}"));
    }
    chat::close_menu(|| chat::live_screen(&name), |k, a| typed(&name, k, a)).map_err(|e| format!("{e:#}"))
}

/// Keys, only while `anchor` is on the screen.
fn typed(name: &str, keys: &str, anchor: &str) -> anyhow::Result<()> {
    input(name.into(), keys.into(), false, Some(anchor.into())).map_err(anyhow::Error::msg)
}

/// To this permission mode, or (None) to the next one: Shift+Tab, as in the terminal.
#[tauri::command(async)]
fn set_mode(app: AppHandle, name: String, to: Option<String>) -> Result<mode::Turned, String> {
    let _one = keyboard(&name);
    to_session(&name)?;
    let turned = mode::turn(to.as_deref(), || chat::live_screen(&name), |k, under| typed(&name, k, under)).map_err(|e| format!("{e:#}"))?;
    let _ = app.emit("mode", serde_json::json!({ "session": name, "mode": turned.mode }));
    Ok(turned)
}

/// What a stopped session hadn't begun to answer: into its message box.
/// `to`: the window that stopped it.
fn give_back(app: &AppHandle, to: &str, name: &str, on_screen: Option<String>) {
    let Some(shown) = on_screen else { return };
    let file = {
        let db = app.state::<Db>();
        let db = db.lock().unwrap();
        db.sessions.iter().find(|s| s.name == name).and_then(|s| chat_file(s, &db.records))
    };
    let _ = app.emit_to(to, "back", serde_json::json!({ "session": name, "back": chat::given_back(shown, file.as_deref()) }));
}

/// Esc: what stops Claude in the terminal.
#[tauri::command(async)]
fn interrupt(app: AppHandle, window: tauri::WebviewWindow, name: String) -> Result<(), String> {
    let _one = keyboard(&name);
    to_session(&name)?; // with a subagent in front Esc would stop that one
    let back = chat::stop(|| chat::live_screen(&name), |k, a| input(name.clone(), k.into(), false, a.map(Into::into)).map_err(anyhow::Error::msg)).map_err(|e| format!("{e:#}"))?;
    if back.is_some() {
        live::note_stop(&name);
    }
    give_back(&app, window.label(), &name, back);
    Ok(())
}

#[tauri::command(async)]
fn screen(name: String) -> Result<String, String> {
    screen_text(&name).map_err(|e| format!("{e:#}"))
}

/// A test run never opens anything on the person's screen.
fn test_run() -> bool {
    std::env::var_os("MARIGOLD_TEST").is_some()
}

#[tauri::command]
fn open_link(app: AppHandle, url: String) -> Result<(), String> {
    if !["https://", "http://", "mailto:"].iter().any(|s| url.starts_with(s)) {
        return Err("Only web and mail links open from here.".into());
    }
    if test_run() {
        return Err(format!("test run, not opened: {url}"));
    }
    app.opener().open_url(url, None::<&str>).map_err(|e| e.to_string())
}

/// A file named in the conversation, for the panel beside the chat.
#[tauri::command(async)]
fn show_file(served: State<'_, Served>, path: String, cwd: String) -> Result<Shown, String> {
    served.show(&path, &cwd).map_err(|e| format!("{e:#}"))
}

#[tauri::command(async)]
fn file_stamp(path: String) -> Option<String> {
    files::stamp(&path).ok()
}

/// Open a shown file in its own program, or show it in its folder when it is of
/// a kind that could run.
#[tauri::command(async)]
fn open_outside(app: AppHandle, path: String) -> Result<(), String> {
    let file = files::local(&path);
    if !file.exists() {
        return Err(format!("{path} is not there any more"));
    }
    if test_run() {
        return Err(format!("test run, not opened: {path}"));
    }
    let r = if files::safe_outside(&path) { app.opener().open_path(file.to_string_lossy(), None::<&str>) } else { app.opener().reveal_item_in_dir(&file) };
    r.map_err(|e| e.to_string())
}

/// The session itself in the system's terminal.
#[tauri::command(async)]
fn open_terminal(name: String) -> Result<(), String> {
    if test_run() {
        return Err(format!("test run, not opened: {name}"));
    }
    marigold_host::term::outside(&name).map_err(|e| format!("Could not open a terminal: {e}"))
}

/// Your own shell in `cwd`. Output comes as raw bytes, the exit code as a number.
#[tauri::command(async)]
fn term_open(terms: State<'_, Terms>, cwd: String, cols: u16, rows: u16, out: Channel<InvokeResponseBody>) -> Result<u32, String> {
    let send = move |e| {
        let _ = out.send(match e {
            Event::Data(d) => InvokeResponseBody::Raw(d),
            Event::Exit(code) => InvokeResponseBody::Json(code.to_string()),
        });
    };
    terms.open(term::shell(&cwd), cols, rows, send).map_err(|e| format!("{e:#}"))
}

#[tauri::command]
fn term_input(terms: State<'_, Terms>, id: u32, text: String) {
    terms.input(id, text.into_bytes());
}

#[tauri::command(async)]
fn term_resize(terms: State<'_, Terms>, id: u32, cols: u16, rows: u16) {
    terms.resize(id, cols, rows);
}

#[tauri::command]
fn term_drawn(terms: State<'_, Terms>, id: u32, bytes: usize) {
    terms.drawn(id, bytes);
}

#[tauri::command(async)]
fn term_close(terms: State<'_, Terms>, id: u32) {
    terms.close(id);
}

/// The window's own buttons (it has no Windows title bar).
#[tauri::command]
fn window(w: WebviewWindow, what: &str) {
    let _ = match what {
        "minimize" => w.minimize(),
        "maximize" if w.is_maximized().unwrap_or(false) => w.unmaximize(),
        "maximize" => w.maximize(),
        "close" => w.close(),
        _ => Ok(()),
    };
}

/// What a new session can start from: the folders of your last conversations.
#[tauri::command(async)]
fn folders() -> Folders {
    desk::folders()
}

/// Past conversations, newest first, for "Resume".
#[tauri::command(async)]
fn past(db: State<'_, Db>) -> Vec<Past> {
    let sessions = client::request(&Request::List).map(|r| r.sessions).unwrap_or_default();
    let records = db.lock().unwrap().records.clone();
    let running: Vec<(String, String)> = sessions
        .iter()
        .filter(|s| s.exit_code.is_none())
        .filter_map(|s| Some((live::record_for(&records, s)?.session_id.clone()?, s.name.clone())))
        .collect();
    desk::past(&desk::conversations(), &sessions, &running, marigold_core::usage::now_secs() as u64)
}

#[tauri::command(async)]
fn made() -> Result<serde_json::Value, String> {
    desk::made().map_err(|e| format!("{e:#}"))
}

/// What the sessions said to each other, with a stamp; nothing when that is still `have`.
#[tauri::command(async)]
fn talks(have: Option<String>) -> Option<(String, Vec<marigold_core::talks::Talk>)> {
    let stamp = marigold_core::talks::stamp();
    (have.as_ref() != Some(&stamp)).then(|| (stamp, marigold_core::talks::read(400)))
}

/// From the group chat: a person's message to these, or "everybody stop"; all at the same time, and what became of it for each.
#[tauri::command(async)]
fn group_say(app: AppHandle, names: Vec<String>, text: String, stop: bool) -> Vec<group::Got> {
    let at = live::now_ms();
    let to: Vec<group::Got> = std::thread::scope(|s| {
        let all: Vec<_> = names
            .iter()
            .map(|n| {
                let text = &text;
                s.spawn(move || {
                    let _one = keyboard(n);
                    if stop { group::stop(n) } else { group::tell(n, text) }
                })
            })
            .collect();
        all.into_iter().zip(&names).map(|(t, n)| t.join().unwrap_or(group::Got { name: n.clone(), how: group::How::Lost, why: None, back: None })).collect()
    });
    for g in &to {
        give_back(&app, "main", &g.name, g.back.clone());
    }
    let _ = group::keep(&group::Said { at, text, stop, to: to.clone() });
    to
}

/// A folder as it was typed (`~/x`), in full; an error when there is none like it.
#[tauri::command(async)]
fn expand_folder(folder: String) -> Result<String, String> {
    let full = desk::expand(&folder);
    if marigold_core::paths::local(&full).is_dir() { Ok(full) } else { Err(format!("Folder not found: {folder}. Choose another folder.")) }
}

/// The folders in one, for "Browse…"; and a new one.
#[tauri::command(async)]
fn browse(folder: String) -> Result<desk::Listing, String> {
    desk::browse(&folder).map_err(|e| format!("{e:#}"))
}

#[tauri::command(async)]
fn make_folder(path: String) -> Result<String, String> {
    desk::make_folder(&path).map_err(|e| format!("{e:#}"))
}

#[tauri::command(async)]
fn suggest_name(folder: String) -> String {
    desk::suggest_name(&desk::expand(&folder))
}

/// Start a session: new, or resuming conversation `resume`, or (`latest`) the newest one in `folder`.
#[tauri::command(async)]
fn start_session(name: String, folder: String, agent: String, resume: Option<String>, latest: bool) -> Result<String, String> {
    let agent = Agent::named(&agent).ok_or_else(|| format!("Marigold doesn't know {agent}"))?;
    desk::start(&name, &folder, agent, resume, latest).map_err(|e| format!("{e:#}"))
}

/// A picture pasted into the message box, as raw bytes: saved where Claude (in WSL) can open it; gives back its Linux path.
#[tauri::command(async)]
fn save_picture(request: tauri::ipc::Request<'_>) -> Result<String, String> {
    match request.body() {
        tauri::ipc::InvokeBody::Raw(bytes) => desk::save_picture(bytes).map_err(|e| format!("Could not keep the picture: {e:#}")),
        _ => Err("Could not keep the picture: it didn't arrive as bytes".into()),
    }
}

/// One subagent's conversation for its panel; None when it's gone from the session.
#[tauri::command(async)]
fn agent_chat(db: State<'_, Db>, session: String, agent: String, fresh: bool) -> Option<desk::AgentChat> {
    let s = db.lock().unwrap().sessions.iter().find(|s| s.name == session)?.clone();
    desk::agent_chat(&s, &agent, fresh)
}

/// A message to one running subagent, and Stop for one thing that runs in the background.
#[tauri::command(async)]
fn helper_say(db: State<'_, Db>, session: String, id: String, text: String) -> Result<(), String> {
    let s = known(&db, &session)?;
    let _one = keyboard(&session);
    work::say(&s, &id, &text).map_err(|e| format!("{e:#}"))
}

#[tauri::command(async)]
fn work_stop(db: State<'_, Db>, session: String, which: work::Which) -> Result<(), String> {
    let s = known(&db, &session)?;
    let _one = keyboard(&session);
    work::stop(&s, &which).map_err(|e| format!("{e:#}"))
}

/// What a command in the background has printed so far.
#[tauri::command(async)]
fn job_output(db: State<'_, Db>, session: String, id: String) -> Option<work::Printed> {
    work::printed(&known(&db, &session).ok()?, &id)
}

/// The terminal may be showing one of its subagents: what is meant for the session goes to the session.
fn to_session(name: &str) -> Result<(), String> {
    marigold_core::helpers::to_session(&mut marigold_core::helpers::Live(name)).map_err(|e| format!("{e:#}"))
}

fn known(db: &Db, session: &str) -> Result<SessionInfo, String> {
    db.lock().unwrap().sessions.iter().find(|s| s.name == session).cloned().ok_or_else(|| format!("{session} is not in the list any more"))
}

/// One at a time in a session's terminal: a message that landed between two keys of [`work::say`] would go to the wrong one.
fn keyboard(session: &str) -> std::sync::MutexGuard<'static, ()> {
    keyboard_of(session).lock().unwrap_or_else(|e| e.into_inner())
}

fn keyboard_of(session: &str) -> &'static Mutex<()> {
    static ALL: Mutex<Option<HashMap<String, &'static Mutex<()>>>> = Mutex::new(None);
    ALL.lock().unwrap().get_or_insert_default().entry(session.into()).or_insert_with(|| Box::leak(Box::default()))
}

/// Ask the other agent: what the dialog starts with (None: nobody to ask), and sending it ([target name, what happened]).
#[tauri::command(async)]
fn ask_plan(source: String) -> Result<Option<desk::AskPlan>, String> {
    desk::ask_plan(&source).map_err(|e| format!("{e:#}"))
}

#[tauri::command(async)]
fn ask_send(source: String, agent: String, target: Option<String>, text: String) -> Result<(String, String), String> {
    desk::ask_send(&source, &agent, target.as_deref(), &text, |new| stays_private(&source, new).map_err(anyhow::Error::msg)).map_err(|e| format!("{e:#}"))
}

/// The work of a session to a new one of another agent ([new name, what happened]).
#[tauri::command(async)]
fn hand_over(source: String, agent: String, next: String) -> Result<(String, String), String> {
    desk::hand_over(&source, &agent, &next, |new| stays_private(&source, new).map_err(anyhow::Error::msg)).map_err(|e| format!("{e:#}"))
}

/// Before a session has the name `to`: when `name` is private, that one is never seen either. What is shared stands in Linux, so it is changed there.
fn stays_private(name: &str, to: &str) -> Result<(), String> {
    if !marigold_core::paths::config_dir().join("remote/shares.json").is_file() { return Ok(()) }
    remote::remote_ctl(serde_json::json!({ "do": "renamed", "name": name, "to": to })).map(drop)
}

/// The session menu. Rename gives back the new name.
#[tauri::command(async)]
fn rename_session(name: String, to: String) -> Result<String, String> {
    if name != to.trim() { stays_private(&name, to.trim())?; }
    desk::rename(&name, &to).map_err(|e| format!("{e:#}"))
}

#[tauri::command(async)]
fn stop_session(name: String) -> Result<(), String> {
    desk::stop(&name).map_err(|e| format!("Could not stop {name}: {e:#}"))
}

#[tauri::command(async)]
fn restart_session(name: String, plan: bool) -> Result<(), String> {
    desk::restart(&name, plan).map_err(|e| format!("Could not restart {name}: {e:#}"))
}

/// Open again what ran before the restart. Gives back what could not be, a line each.
#[tauri::command(async)]
fn restore_sessions() -> Result<Option<String>, String> {
    client::request(&Request::Restore).map(|r| r.text).map_err(|e| format!("{e:#}"))
}

#[tauri::command(async)]
fn let_go() -> Result<(), String> {
    client::request(&Request::LetGo).map(|_| ()).map_err(|e| format!("{e:#}"))
}

#[tauri::command(async)]
fn remove_session(name: String) -> Result<(), String> {
    desk::remove(&name).map_err(|e| format!("Could not remove {name}: {e:#}"))
}

/// Every skill Claude Code can load, grouped (Settings > Skills).
#[tauri::command(async)]
fn skills_list() -> skills::Skills {
    skills::list()
}

#[tauri::command(async)]
fn set_skill(name: String, on: bool) -> Result<(), String> {
    skills::set(skills::Change::Skill(&name, on)).map_err(|e| format!("{e:#}"))
}

#[tauri::command(async)]
fn set_plugin(id: String, on: bool) -> Result<(), String> {
    skills::set(skills::Change::Plugin(&id, on)).map_err(|e| format!("{e:#}"))
}

#[tauri::command(async)]
fn limits() -> Limits {
    desk::limits()
}

/// This window's version, and the newer one that is installed and waits for it to open again. `get`: look for one now.
#[tauri::command(async)]
fn update(get: bool) -> Result<serde_json::Value, String> {
    let own = env!("CARGO_PKG_VERSION");
    let ready = marigold_host::update::update(own, get && !test_run()).map_err(|e| format!("{e:#}"))?;
    Ok(serde_json::json!({ "own": own, "ready": ready }))
}

/// The window closes and opens again, as the program that is there now. The sessions are the keeper's and go on.
#[tauri::command]
fn reopen(app: AppHandle) {
    app.state::<Terms>().close_all();
    app.state::<Voice>().whisper.stop();
    app.request_restart();
}

/// What is missing on this machine, if anything. It starts a program in Linux: not on the window's thread.
#[tauri::command(async)]
fn setup() -> desk::Setup {
    desk::setup()
}

#[tauri::command(async)]
fn set_hooks(on: bool) -> Result<String, String> {
    desk::set_hooks(on).map_err(|e| format!("{e:#}"))
}

/// Talking: the microphone while it records, Whisper, and the bar's key.
#[derive(Default)]
struct Voice {
    whisper: Whisper,
    talk: Mutex<Option<Talk>>,
    key: Mutex<Key>,
}

/// Ctrl+Alt+Space: a tap shows or hides the bar, holding it talks.
#[derive(Default)]
struct Key {
    held: bool,
    talking: bool,
    /// The bar was already open when the key went down (a tap then closes it).
    was_open: bool,
    presses: u64,
}

/// Held this long, the key talks instead of showing or hiding the bar.
const HOLD: Duration = Duration::from_millis(300);

/// Somebody talks, in the window `who`. Its thread writes the words down as they come.
struct Talk {
    who: String,
    /// `true`: that was all, finish it. `false`, or this being dropped: throw it away.
    end: std::sync::mpsc::Sender<bool>,
    text: std::sync::mpsc::Receiver<Result<String, String>>,
}

/// Start recording, and write down what is said while it is said (`voice-words`). `words`: names Whisper should know;
/// `language`: two letters.
#[tauri::command(async)]
fn voice_start(window: tauri::WebviewWindow, voice: State<'_, Voice>, words: String, language: String) -> Result<(), String> {
    let mut slot = voice.talk.lock().unwrap();
    // One microphone, two windows that can listen: this one, or the bar on Ctrl+Alt+Space.
    match &*slot {
        // The page was loaded again while it listened: that talk is nobody's any more, and ends with this.
        Some(t) if t.who == window.label() => *slot = None,
        Some(_) => return Err("The other window is listening already.".into()),
        None => {}
    }
    let who = window.label().to_string();
    let meter = window.clone();
    let recording = Recording::start(move |level| drop(meter.emit_to(meter.label(), "voice-level", level))).map_err(|e| format!("{e:#}"))?;
    let (end, ended) = std::sync::mpsc::channel();
    let (done, text) = std::sync::mpsc::channel();
    let whisper = voice.whisper.clone();
    let language = std::env::var("MARIGOLD_WHISPER_LANGUAGE").unwrap_or(language);
    std::thread::Builder::new().name("talk".into()).spawn(move || drop(done.send(write_down(&window, &whisper, &recording, &ended, &words, &language)))).map_err(|e| e.to_string())?;
    *slot = Some(Talk { who, end, text });
    Ok(())
}

/// The words, sent to the window as they come, until `ended` says how it ends. All of them at the end.
fn write_down(window: &tauri::WebviewWindow, whisper: &Whisper, recording: &Recording, ended: &std::sync::mpsc::Receiver<bool>, words: &str, language: &str) -> Result<String, String> {
    use std::sync::mpsc::RecvTimeoutError::{Disconnected, Timeout};
    let to = window.label();
    if !whisper.running() {
        let _ = window.emit_to(to, "voice-warming", true);
        // It records meanwhile. When it can't start, better to hear it now than after a long speech.
        if let Err(e) = whisper.ready() {
            recording.stop();
            let e = format!("{e:#}");
            let _ = window.emit_to(to, "voice-trouble", &e);
            return Err(e);
        }
    }
    let mut script = voice::Script::default();
    let (mut told, mut wait) = (String::new(), voice::FRESH);
    loop {
        let last = match ended.recv_timeout(wait) {
            Ok(false) | Err(Disconnected) => return Ok(String::new()), // dropping the recording stops it
            Ok(true) => true,
            Err(Timeout) => false,
        };
        if last {
            recording.stop();
        }
        let (sound, device, gone) = {
            let mut clip = recording.clip.lock().unwrap();
            let gone = clip.gone;
            (clip.take(last || gone), clip.device.clone(), gone)
        };
        script.add(sound);
        let started = Instant::now();
        let text = script.write(|sound, before| whisper.transcribe(sound, &voice::hint(words, before), language)).map_err(|e| format!("{e:#}"));
        if last {
            return text.and_then(|t| if t.is_empty() { Err(voice::nothing(script.sound, &device)) } else { Ok(t) });
        }
        if gone {
            // What was heard until then first, then why there is no more.
            if let Ok(text) = text { let _ = window.emit_to(to, "voice-words", &text); }
            let e = format!("{device} went away. What was heard until then is in the box.");
            let _ = window.emit_to(to, "voice-trouble", &e);
            return Err(e);
        }
        // One that failed is tried again with the next; the last one says so. A slow computer gets longer pauses.
        wait = voice::FRESH.max(started.elapsed() / 2);
        if let Ok(text) = text {
            if text != told {
                let _ = window.emit_to(to, "voice-words", &text);
                told = text;
            }
        }
    }
}

/// Stop recording; with `keep`, what was said as text (empty: nothing to write down).
#[tauri::command(async)]
fn voice_stop(window: tauri::WebviewWindow, voice: State<'_, Voice>, keep: bool) -> Result<String, String> {
    let Some(talk) = voice.talk.lock().unwrap().take_if(|t| t.who == window.label()) else { return Ok(String::new()) };
    let _ = talk.end.send(keep);
    if !keep {
        return Ok(String::new());
    }
    talk.text.recv().map_err(|_| "Writing it down stopped by itself. What is in the box is what was heard.".to_string())?
}

fn bar_key_down(app: &AppHandle) {
    let Some(w) = app.get_webview_window("bar") else { return };
    let voice = app.state::<Voice>();
    let mut k = voice.key.lock().unwrap();
    if k.held {
        return;
    }
    k.held = true;
    k.presses += 1;
    k.was_open = w.is_visible().unwrap_or(false);
    let (press, open) = (k.presses, k.was_open);
    drop(k);
    if !open {
        show_bar(app);
    }
    let app = app.clone();
    std::thread::spawn(move || {
        std::thread::sleep(HOLD);
        let voice = app.state::<Voice>();
        let mut k = voice.key.lock().unwrap();
        if k.held && k.presses == press {
            k.talking = true;
            drop(k);
            let _ = app.emit_to("bar", "talk", true);
        }
    });
}

fn bar_key_up(app: &AppHandle) {
    let voice = app.state::<Voice>();
    let mut k = voice.key.lock().unwrap();
    if !std::mem::take(&mut k.held) {
        return;
    }
    if std::mem::take(&mut k.talking) {
        drop(k);
        let _ = app.emit_to("bar", "talk", false);
    } else if k.was_open {
        drop(k);
        hide_bar(app.clone());
    }
}

#[tauri::command]
fn hide_bar(app: AppHandle) {
    if let Some(w) = app.get_webview_window("bar") {
        let _ = w.hide();
        let _ = w.emit_to("bar", "bar", false);
    }
}

/// Show the bar at the bottom of the monitor it is on.
fn show_bar(app: &AppHandle) {
    let Some(w) = app.get_webview_window("bar") else { return };
    let _ = w.emit_to("bar", "bar", true);
    if let (Ok(Some(m)), Ok(size)) = (w.current_monitor(), w.outer_size()) {
        let (p, s) = (m.position(), m.size());
        let x = p.x + (s.width.saturating_sub(size.width) / 2) as i32;
        let y = p.y + s.height as i32 - size.height as i32 - (72.0 * m.scale_factor()) as i32;
        let _ = w.set_position(tauri::PhysicalPosition::new(x, y));
    }
    let _ = w.show();
    let _ = w.set_focus();
}

/// The page takes the next one for every file it opens: pages of one origin share a
/// process, and one stuck in an endless loop would hold up the next.
const SCHEMES: [&str; 4] = ["artifact0", "artifact1", "artifact2", "artifact3"];

/// Answer the page in the side panel (its own origin, see [`files`]).
fn serve(served: &Served, scheme: &str, path: &str) -> tauri::http::Response<Vec<u8>> {
    let a = served.serve(path);
    let origin = if cfg!(windows) { format!("http://{scheme}.localhost") } else { format!("{scheme}:") };
    tauri::http::Response::builder()
        .status(a.status)
        .header("Content-Type", a.mime)
        .header("Content-Security-Policy", files::policy(&origin))
        .header("X-Content-Type-Options", "nosniff")
        .header("Referrer-Policy", "no-referrer")
        // A shown page has no origin of its own, so its own data, fonts and modules count as foreign.
        .header("Access-Control-Allow-Origin", "*")
        .header("Cache-Control", "no-store")
        .body(a.body)
        .unwrap_or_default()
}

/// The main window. For test runs (`MARIGOLD_TEST`) it sits off every screen and
/// never takes the focus.
fn open_window(app: &tauri::App, show: bool) -> tauri::Result<()> {
    let test = test_run();
    // The same for every window, or WebView2 refuses the second one. They name the only
    // hosts this program can find at all (see `files::policy`).
    let args = app.config().app.windows[0].additional_browser_args.clone().unwrap_or_default();
    let b = WebviewWindowBuilder::new(app, "main", WebviewUrl::default())
        .additional_browser_args(&args)
        .title("Marigold")
        .inner_size(1180.0, 780.0)
        .min_inner_size(520.0, 420.0)
        .decorations(false)
        .shadow(true)
        .zoom_hotkeys_enabled(true)
        .initialization_script_for_all_frames(files::NO_CALLS)
        // Loaded again (F5 in a PDF, say), the page no longer knows its shells.
        .on_page_load(|w, e| {
            if e.event() == PageLoadEvent::Started {
                w.state::<Terms>().close_all();
                // Nor does a page that isn't there any more listen.
                drop(w.state::<Voice>().talk.lock().unwrap().take_if(|t| t.who == w.label()));
                // Nor the line to somebody else: one who went back to their own sessions isn't there any more.
                remote::remote_leave(w.state());
            }
        })
        .background_color(tauri::window::Color(0x07, 0x08, 0x06, 0xff))
        .visible(false);
    let w = if test { b.position(-20000.0, 100.0).focused(false).skip_taskbar(true).build()? } else { b.build()? };
    if show {
        w.show()?;
    }
    Ok(())
}

/// `--voice-smoke <speech.wav> <out.txt>`: write the file down through WSL's Whisper as if somebody said it, three seconds
/// at a time, with no window and no microphone. `--mic-smoke <device name> <out.txt>`: record 1.5 s from that device
/// and say what came (for a virtual one: never the room).
fn smoke_voice(args: &[String]) -> Option<()> {
    let at = args.iter().position(|a| a == "--voice-smoke" || a == "--mic-smoke")?;
    let (what, input, out) = (args[at].as_str(), args.get(at + 1)?.clone(), args.get(at + 2)?.clone());
    let report = (|| -> anyhow::Result<String> {
        if what == "--mic-smoke" {
            // SAFETY: set before any other thread reads the environment.
            unsafe { std::env::set_var("MARIGOLD_VOICE_DEVICE", &input) };
            let levels = std::sync::Arc::new(Mutex::new(Vec::new()));
            let l = levels.clone();
            let r = Recording::start(move |x| l.lock().unwrap().push(x))?;
            std::thread::sleep(Duration::from_millis(1500));
            r.stop();
            let mut clip = r.clip.lock().unwrap();
            let (n, samples, sound) = (levels.lock().unwrap().len(), clip.samples.len(), clip.take(true));
            return Ok(format!("device={} channels={} rate={} samples={samples} meter_updates={n} said={}", clip.device, clip.channels, clip.rate, voice::said_something(&sound)));
        }
        let (samples, channels, rate) = voice::read_wav(&std::fs::read(&input)?)?;
        let w = Whisper::default();
        let t = Instant::now();
        w.ready()?;
        let ready = t.elapsed();
        let (mut script, mut text, mut slowest, mut n) = (voice::Script::default(), String::new(), Duration::ZERO, 0);
        for part in samples.chunks(3 * rate as usize * channels as usize) {
            script.add(voice::to_whisper(part, channels, rate));
            let t = Instant::now();
            text = script.write(|sound, before| w.transcribe(sound, &voice::hint("Marigold, Claude Code", before), "en"))?;
            slowest = slowest.max(t.elapsed());
            n += 1;
        }
        w.stop();
        Ok(format!("ready={:.1}s updates={n} slowest={:.2}s\n{text}", ready.as_secs_f32(), slowest.as_secs_f32()))
    })();
    let _ = std::fs::write(out, report.unwrap_or_else(|e| format!("error: {e:#}")));
    Some(())
}

/// `--desk-smoke <out>`: read the limits, folders, and past conversations, with timings. Starts nothing.
fn smoke_desk(args: &[String]) -> Option<()> {
    let at = args.iter().position(|a| a == "--desk-smoke")?;
    let out = args.get(at + 1)?.clone();
    let time = |what: &str, f: &mut dyn FnMut() -> String| {
        let t = Instant::now();
        let r = f();
        format!("{what} ({} ms): {r}\n", t.elapsed().as_millis())
    };
    let mut report = String::new();
    report += &time("made in all sessions", &mut || desk::made().map_or_else(|e| format!("{e:#}"), |v| format!("{} things", v.as_array().map_or(0, Vec::len))));
    report += &time("limits", &mut || format!("{:?}", desk::limits()));
    report += &time("scan", &mut || format!("{} conversations", desk::conversations().len()));
    report += &time("scan again", &mut || format!("{} conversations", desk::conversations().len()));
    report += &time("folders", &mut || format!("{:?}", desk::folders()));
    report += &time("picture (saved, then deleted)", &mut || {
        let png = b"\x89PNG\r\n\x1a\nmarigold-smoke".to_vec();
        match desk::save_picture(&png) {
            Ok(linux) => {
                let local = marigold_core::paths::local(&linux);
                let back = std::fs::read(&local).map(|b| b == png).unwrap_or(false);
                let _ = std::fs::remove_file(&local);
                format!("{linux}: read back {back}, deleted {}", !local.exists())
            }
            Err(e) => format!("{e:#}"),
        }
    });
    report += &time("ask (read only, sends nothing)", &mut || match desk::ask_plan("marigold") {
        Ok(Some(p)) => format!("marigold -> {}: targets {:?}, picked {:?}, new {}, quote {} chars", p.agent, p.choices.iter().flat_map(|c| &c.targets).map(|t| &t.name).collect::<Vec<_>>(), p.choices.len(), p.new_name, p.text.chars().count()),
        Ok(None) => "nobody to ask (no session called marigold, or it isn't running)".into(),
        Err(e) => format!("{e:#}"),
    });
    report += &time("your order (read only)", &mut || desk::prefs().order.join(", "));
    report += &time("restart (read only)", &mut || match desk::restart_plans() { Ok(l) => format!("{} sessions\n  {}", l.len(), l.join("\n  ")), Err(e) => format!("{e:#}") });
    report += &time("subagent (read only)", &mut || {
        let Ok(r) = marigold_core::client::request(&marigold_core::proto::Request::List) else { return "no keeper".into() };
        let mut sessions = r.sessions;
        live::apply_from_disk(&mut sessions);
        let found = sessions.iter().find_map(|s| s.all_agents().filter_map(|a| a.id.clone()).last().map(|id| (s, id)));
        let Some((s, id)) = found else { return "no subagent with an id in any session".into() };
        match desk::agent_chat(s, &id, true) {
            Some(c) => format!("{} / {}: missing {}, running {}, {} items", s.name, c.desc, c.missing, c.running, c.update.map_or(0, |u| u.items.len())),
            None => "listed, then not found".into(),
        }
    });
    report += &time("skills", &mut || { let s = skills::list(); format!("{} groups, {} skills, problem {:?}", s.groups.len(), s.groups.iter().map(|g| g.skills.len()).sum::<usize>(), s.problem) });
    report += &time("name", &mut || desk::suggest_name(&desk::expand("~")));
    report += &time("setup", &mut || format!("{:?}", desk::setup()));
    report += &time("sessions", &mut || match client::request(&Request::List) {
        Ok(r) => r.sessions.iter().map(|s| s.name.as_str()).collect::<Vec<_>>().join(", "),
        Err(e) => format!("{e:#}"),
    });
    let _ = std::fs::write(out, report);
    Some(())
}

fn main() {
    let args = std::env::args().collect::<Vec<_>>();
    if smoke_voice(&args).is_some() || smoke_desk(&args).is_some() {
        return;
    }
    let bar = Shortcut::new(Some(Modifiers::CONTROL | Modifiers::ALT), Code::Space);
    let mut app = tauri::Builder::default();
    for scheme in SCHEMES {
        app = app.register_asynchronous_uri_scheme_protocol(scheme, move |ctx, request, answer| {
            let app = ctx.app_handle().clone();
            // Its own thread: reading from WSL must not hold up the window.
            std::thread::spawn(move || answer.respond(serve(&app.state::<Served>(), scheme, request.uri().path())));
        });
    }
    app.plugin(tauri_plugin_opener::init())
        .plugin(
            tauri_plugin_global_shortcut::Builder::new()
                .with_handler(move |app, key, event| {
                    if *key == bar {
                        match event.state() {
                            ShortcutState::Pressed => bar_key_down(app),
                            ShortcutState::Released => bar_key_up(app),
                        }
                    }
                })
                .build(),
        )
        .plugin(
            tauri_plugin_window_state::Builder::new()
                .with_state_flags(StateFlags::SIZE | StateFlags::POSITION | StateFlags::MAXIMIZED)
                .with_filter(|label| label == "main" && !test_run())
                .build(),
        )
        .manage(Db::default())
        .manage(Notes::default())
        .manage(Read::default())
        .manage(Served::default())
        .manage(Terms::default())
        .manage(Voice::default())
        .manage(remote::Joined::default())
        .invoke_handler(tauri::generate_handler![
            sessions, select, send, send_now, arrange, let_be, notify, notes, note_size, note_open, expand_folder, browse, make_folder, menu_choose, menu_key, menu_close, answer, answer_text, interrupt, set_mode, screen, open_link, hide_bar, show_file, file_stamp, open_outside, open_terminal, term_open, term_input, term_resize,
            term_drawn, term_close, window, voice_start, voice_stop, folders, past, made, talks, group_say, suggest_name, start_session, limits, update, reopen, setup, set_hooks, skills_list, set_skill, set_plugin, rename_session, stop_session, restart_session, restore_sessions, let_go, remove_session, save_picture, ask_plan, ask_send, hand_over, agent_chat, helper_say, work_stop, job_output,
            remote::remote_ctl, remote::remote_glance, remote::remote_join, remote::remote_ask, remote::remote_page, remote::remote_save, remote::remote_files, remote::remote_lend, remote::remote_leave
        ])
        .setup(move |app| {
            // Taken by another program: the bar is then simply not on a key.
            let _ = app.global_shortcut().register(bar);
            // `--smoke <file>`: stay hidden and write what the page got, for a test run.
            let smoke = std::env::args().skip_while(|a| a != "--smoke").nth(1);
            open_window(app, smoke.is_none())?;
            if let Some(file) = smoke {
                let handle = app.handle().clone();
                app.listen("chat", move |e| {
                    let v: serde_json::Value = serde_json::from_str(e.payload()).unwrap_or_default();
                    let rows = handle.state::<Db>().lock().unwrap().sessions.len();
                    let items = v["update"]["items"].as_array().map_or(0, Vec::len);
                    let _ = std::fs::write(&file, format!("sessions={rows} items={items} missing={}\n", v["missing"]));
                });
            }
            // Past conversations take seconds to read from Windows: read them now, so Resume opens at once.
            if !test_run() {
                std::thread::Builder::new().name("past".into()).spawn(|| drop(desk::conversations()))?;
            }
            // Gemini's and ChatGPT's numbers, also when no session of Marigold's has said them lately.
            if !test_run() {
                std::thread::Builder::new().name("ask limits".into()).spawn(|| loop {
                    desk::refresh_limits();
                    std::thread::sleep(Duration::from_secs(600));
                })?;
            }
            // The limits files change about once a minute.
            let to = app.handle().clone();
            std::thread::Builder::new().name("limits".into()).spawn(move || {
                let mut last = None;
                loop {
                    let now = desk::limits();
                    if last.as_ref() != Some(&now) {
                        let _ = to.emit("limits", &now);
                        last = Some(now);
                    }
                    std::thread::sleep(Duration::from_secs(30));
                }
            })?;
            // Whisper holds graphics memory: not longer than it is used.
            let whisper = app.state::<Voice>().whisper.clone();
            std::thread::Builder::new().name("whisper".into()).spawn(move || loop {
                std::thread::sleep(Duration::from_secs(30));
                whisper.stop_if_idle(voice::IDLE);
            })?;
            for (name, run) in [("sessions", follow_sessions as fn(AppHandle)), ("chat", follow_chat), ("read ahead", read_ahead)] {
                let handle = app.handle().clone();
                std::thread::Builder::new().name(name.into()).spawn(move || run(handle))?;
            }
            Ok(())
        })
        .on_window_event(|w, e| {
            // Another window taken: the bar goes away, like a menu (not while its key is held).
            if w.label() == "bar" {
                if let WindowEvent::Focused(false) = e {
                    let held = w.state::<Voice>().key.lock().unwrap().held;
                    if !held && w.is_visible().unwrap_or(false) {
                        hide_bar(w.app_handle().clone());
                    }
                }
                return;
            }
            // The hidden bar must not keep the program alive.
            if w.label() != "main" {
                return;
            }
            match e {
                WindowEvent::Focused(on) => IN_FRONT.store(*on, std::sync::atomic::Ordering::Relaxed),
                WindowEvent::Destroyed => {
                    w.state::<Terms>().close_all();
                    w.state::<Voice>().whisper.stop();
                    w.app_handle().exit(0);
                }
                WindowEvent::Resized(_) => drop(w.emit("maximized", w.is_maximized().unwrap_or(false))),
                _ => {}
            }
        })
        .run(tauri::generate_context!())
        .expect("Marigold could not start");
}
