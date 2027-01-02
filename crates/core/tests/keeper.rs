//! End-to-end tests: a real keeper on a private socket, running fake programs
//! (bash one-liners) instead of claude.

use marigold_core::client;
use marigold_core::proto::{self, Request, Status};
use std::sync::OnceLock;
use std::time::{Duration, Instant};

fn keeper() {
    static INIT: OnceLock<()> = OnceLock::new();
    INIT.get_or_init(|| {
        let dir = std::env::temp_dir().join(format!("marigold-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let sock = dir.join("keeper.sock");
        // SAFETY: set once, before any test talks to the keeper.
        unsafe { std::env::set_var("MARIGOLD_SOCKET", &sock) };
        unsafe { std::env::set_var("MARIGOLD_SLICE", "marigoldtest.slice") };
        // Hook status files and the hub log of these tests stay in the temp dir.
        unsafe { std::env::set_var("MARIGOLD_STATUS_DIR", dir.join("status")) };
        unsafe { std::env::set_var("XDG_STATE_HOME", dir.join("state")) };
        std::thread::spawn(move || marigold_core::keeper::run(&sock).unwrap());
        let deadline = Instant::now() + Duration::from_secs(5);
        while client::connect_existing().is_err() {
            assert!(Instant::now() < deadline, "keeper did not start");
            std::thread::sleep(Duration::from_millis(20));
        }
    });
}

fn create(name: &str, script: &str) {
    client::request(&Request::Create {
        name: name.into(),
        cwd: "/tmp".into(),
        argv: vec!["bash".into(), "-c".into(), script.into()],
        resume: None,
        cols: 80,
        rows: 24,
    })
    .unwrap();
}

/// Read output frames until `pred` holds for everything read so far.
fn read_until(conn: &mut client::Attached, pred: impl Fn(&str) -> bool) -> (String, Option<i32>) {
    let mut seen = String::new();
    loop {
        let (kind, data) = proto::read_frame(&mut conn.reader).expect("connection closed early");
        match kind {
            proto::OUTPUT => seen.push_str(&String::from_utf8_lossy(&data)),
            proto::EXIT => return (seen, Some(i32::from_be_bytes(data.try_into().unwrap()))),
            _ => {}
        }
        if pred(&seen) {
            return (seen, None);
        }
    }
}

fn wait_for(mut cond: impl FnMut() -> bool) {
    let deadline = Instant::now() + Duration::from_secs(5);
    while !cond() {
        assert!(Instant::now() < deadline, "timed out");
        std::thread::sleep(Duration::from_millis(30));
    }
}

fn info(name: &str) -> Option<proto::SessionInfo> {
    client::request(&Request::List).unwrap().sessions.into_iter().find(|s| s.name == name)
}

#[test]
fn session_survives_detach_and_takes_input() {
    keeper();
    create("survivor", "echo hello-from-fake; read x; echo got-$x; read y");

    // First client: see the greeting, then just drop the connection (like closing a terminal).
    {
        let mut conn = client::attach("survivor", 80, 24).unwrap();
        read_until(&mut conn, |s| s.contains("hello-from-fake"));
    }
    std::thread::sleep(Duration::from_millis(100));
    let s = info("survivor").expect("session should still exist");
    assert_eq!(s.status, Status::Idle);
    assert_eq!(s.exit_code, None);

    // Second client: the redraw shows the old output; input reaches the program.
    let mut conn = client::attach("survivor", 80, 24).unwrap();
    read_until(&mut conn, |s| s.contains("hello-from-fake"));
    conn.send_input(b"42\r").unwrap();
    read_until(&mut conn, |s| s.contains("got-42"));
    conn.send_input(b"\r").unwrap();
    let (_, code) = read_until(&mut conn, |_| false);
    assert_eq!(code, Some(0));

    wait_for(|| info("survivor").map(|s| s.status) == Some(Status::Exited));
    client::request(&Request::Forget { name: "survivor".into() }).unwrap();
    assert!(info("survivor").is_none());
}

#[test]
fn kill_stops_the_program() {
    keeper();
    create("victim", "echo $$ > /tmp/marigold-test-victim.pid; sleep 1000");
    wait_for(|| std::fs::read_to_string("/tmp/marigold-test-victim.pid").map(|s| !s.trim().is_empty()).unwrap_or(false));
    let pid: i32 = std::fs::read_to_string("/tmp/marigold-test-victim.pid").unwrap().trim().parse().unwrap();
    client::request(&Request::Kill { name: "victim".into() }).unwrap();
    assert!(info("victim").is_none());
    wait_for(|| unsafe { libc::kill(pid, 0) } != 0);
    let _ = std::fs::remove_file("/tmp/marigold-test-victim.pid");
}

/// Restart asks this before it takes a session off the list.
#[test]
fn a_taken_name_is_said_only_when_the_rest_is_there() {
    keeper();
    create("taken", "sleep 1000");
    let ask = |cwd: &str, program: &str| {
        let r = Request::Create { name: "taken".into(), cwd: cwd.into(), argv: vec![program.into()], resume: None, cols: 80, rows: 24 };
        client::request(&r).unwrap_err().to_string()
    };
    assert!(ask("/no/such/folder", "bash").starts_with("folder does not exist"));
    assert!(ask("/tmp", "no-such-program-here").starts_with("program not found"));
    assert!(ask("/tmp", "bash").starts_with("a session called"));
    assert!(info("taken").is_some());
    client::request(&Request::Kill { name: "taken".into() }).unwrap();
}

#[test]
fn status_heuristics_from_screen() {
    keeper();
    create("busy", "printf '✻ Thinking… (3s · esc to interrupt)\\n'; sleep 1000");
    wait_for(|| info("busy").map(|s| s.status) == Some(Status::Working));
    assert_eq!(info("busy").unwrap().activity, "Thinking… (3s)");

    create("asking", "printf 'Do you want to proceed?\\n❯ 1. Yes\\n  2. No\\n'; sleep 1000");
    wait_for(|| info("asking").map(|s| s.status) == Some(Status::Waiting));

    client::request(&Request::Kill { name: "busy".into() }).unwrap();
    client::request(&Request::Kill { name: "asking".into() }).unwrap();
}

#[test]
fn bad_requests_are_refused() {
    keeper();
    create("dup", "sleep 1000");
    let again = client::request(&Request::Create {
        name: "dup".into(),
        cwd: "/tmp".into(),
        argv: vec!["true".into()],
        resume: None,
        cols: 80,
        rows: 24,
    });
    assert!(again.unwrap_err().to_string().contains("already exists"));
    let bad_dir = client::request(&Request::Create {
        name: "nodir".into(),
        cwd: "/definitely/not/here".into(),
        argv: vec!["true".into()],
        resume: None,
        cols: 80,
        rows: 24,
    });
    assert!(bad_dir.unwrap_err().to_string().contains("folder does not exist"));
    assert!(client::attach("nope", 80, 24).is_err());
    client::request(&Request::Kill { name: "dup".into() }).unwrap();
}

#[test]
fn resize_reaches_the_program() {
    keeper();
    create("sizer", "read x; stty size; read y");
    let mut conn = client::attach("sizer", 80, 24).unwrap();
    std::thread::sleep(Duration::from_millis(200)); // let the attach nudge finish
    conn.resize(100, 30).unwrap();
    std::thread::sleep(Duration::from_millis(100));
    conn.send_input(b"\r").unwrap();
    read_until(&mut conn, |s| s.contains("30 100"));
    client::request(&Request::Kill { name: "sizer".into() }).unwrap();
}

#[test]
fn resize_right_after_attach_survives_the_nudge() {
    // The GUI attaches with a default size and sends its real size at once; the
    // keeper's redraw nudge must not put the old attach size back (13 Nov bug).
    keeper();
    // It looks when the nudge is long over: in the middle of it the size is another for a moment.
    create("sizer2", "read x; sleep 1; stty size; read y");
    let mut conn = client::attach("sizer2", 80, 24).unwrap();
    conn.resize(150, 40).unwrap(); // no wait: races the nudge on purpose
    std::thread::sleep(Duration::from_millis(300));
    conn.send_input(b"\r").unwrap();
    read_until(&mut conn, |s| s.contains("40 150"));
    client::request(&Request::Kill { name: "sizer2".into() }).unwrap();
}

#[test]
fn rename_keeps_the_session_running() {
    keeper();
    create("old-name", "read x");
    client::request(&Request::Rename { name: "old-name".into(), to: "new-name".into() }).unwrap();
    assert!(client::request(&Request::Status { name: "old-name".into() }).is_err());
    let st = client::request(&Request::Status { name: "new-name".into() }).unwrap();
    assert_eq!(st.session.unwrap().name, "new-name");
    // Bad and taken names are refused.
    assert!(client::request(&Request::Rename { name: "new-name".into(), to: "has space".into() }).is_err());
    create("other", "read x");
    assert!(client::request(&Request::Rename { name: "new-name".into(), to: "other".into() }).is_err());
    client::request(&Request::Kill { name: "new-name".into() }).unwrap();
    client::request(&Request::Kill { name: "other".into() }).unwrap();
}

#[test]
fn attach_replays_history_and_the_mouse_and_alt_screen_modes() {
    keeper();
    // 500 lines: everything but the last screenful is history, replayed as text.
    create("lines500", "for i in $(seq 1 500); do echo line-$i; done; read x");
    wait_for(|| client::request(&Request::Peek { name: "lines500".into() }).unwrap().text.unwrap().contains("line-500"));
    let mut conn = client::attach("lines500", 80, 24).unwrap();
    let (seen, _) = read_until(&mut conn, |s| s.contains("line-500"));
    assert!(seen.contains("line-1\r\n"), "old lines come back as scrollback");
    drop(conn);

    // A full-screen program with SGR mouse reporting (like Claude Code's
    // fullscreen renderer): the redraw must restore all three modes.
    create("mousey", r"printf '\e[?1049h\e[?1000h\e[?1006hFULLSCREEN'; read x");
    wait_for(|| client::request(&Request::Peek { name: "mousey".into() }).unwrap().text.unwrap().contains("FULLSCREEN"));
    let mut conn = client::attach("mousey", 80, 24).unwrap();
    let (seen, _) = read_until(&mut conn, |s| s.contains("FULLSCREEN") && s.contains("\x1b[?1006h"));
    assert!(seen.contains("\x1b[?1049h"), "alternate screen restored");
    assert!(seen.contains("\x1b[?1000h"), "mouse reporting restored");
    drop(conn);
    client::request(&Request::Kill { name: "lines500".into() }).unwrap();
    client::request(&Request::Kill { name: "mousey".into() }).unwrap();
}

/// Marigold hub: a message waits while the target isn't confirmed idle by its hooks,
/// then is typed in (bracketed paste + Enter), and the hub log says so.
#[test]
fn hub_message_waits_for_idle_then_is_typed_in() {
    keeper();
    create("hub-target", "sleep 60");
    create("hub-sender", "sleep 60");
    let send = |text: &str| client::request(&Request::Send { name: "hub-target".into(), from: "hub-sender".into(), text: text.into() });
    // No hook record yet: a screen guess is not enough, so it queues.
    assert_eq!(send("hello\x1b[Z there").unwrap().text.as_deref(), Some("queued"));
    std::thread::sleep(Duration::from_millis(2500));
    let screen = || client::request(&Request::Peek { name: "hub-target".into() }).unwrap().text.unwrap_or_default();
    assert!(!screen().contains("Marigold hub"), "not typed while unconfirmed: {}", screen());
    // The hooks say it stopped (idle): the pump types it within a few seconds.
    let pid = client::request(&Request::Status { name: "hub-target".into() }).unwrap().session.unwrap().pid.unwrap();
    let dir = marigold_core::live::status_dir();
    std::fs::create_dir_all(&dir).unwrap();
    let rec = serde_json::json!({"event": "Stop", "ts": marigold_core::live::now_ms(), "pids": [pid]});
    std::fs::write(dir.join("hub-target.json"), rec.to_string()).unwrap();
    let deadline = Instant::now() + Duration::from_secs(8);
    while !screen().contains("message from the Program session \"hub-sender\"") {
        assert!(Instant::now() < deadline, "never delivered: {}", screen());
        std::thread::sleep(Duration::from_millis(100));
    }
    assert!(screen().contains("hello[Z there"), "control bytes stripped: {}", screen());
    // Idle now, so the next one goes straight in; then the limit stops a flood.
    std::thread::sleep(Duration::from_millis(500));
    assert_eq!(send("two").unwrap().text.as_deref(), Some("delivered"));
    let mut refused = None;
    for _ in 0..10 {
        if let Err(e) = send("again") {
            refused = Some(format!("{e:#}"));
            break;
        }
    }
    assert!(refused.unwrap().contains("rate limit"));
    assert!(send("x").is_err(), "still refused");
    assert!(client::request(&Request::Send { name: "hub-target".into(), from: "hub-target".into(), text: "me".into() }).is_err(), "not to itself");
    let log = std::fs::read_to_string(marigold_core::hub::log_path()).unwrap();
    assert!(log.contains("hub-sender -> hub-target: queued") && log.contains("delivered (from queue)") && log.contains("refused (rate limit)"), "{log}");
    client::request(&Request::Kill { name: "hub-target".into() }).ok();
    client::request(&Request::Kill { name: "hub-sender".into() }).ok();
}

/// Mark a session idle the way its hooks would (a Stop record with its pid).
fn mark_idle(name: &str) {
    let pid = client::request(&Request::Status { name: name.into() }).unwrap().session.unwrap().pid.unwrap();
    let dir = marigold_core::live::status_dir();
    std::fs::create_dir_all(&dir).unwrap();
    let rec = serde_json::json!({"event": "Stop", "ts": marigold_core::live::now_ms(), "pids": [pid]});
    std::fs::write(dir.join(format!("{name}.json")), rec.to_string()).unwrap();
}

/// A message from the window can open a menu: mail right behind it would press Enter in that.
#[test]
fn mail_waits_a_moment_behind_a_persons_message() {
    keeper();
    create("beh-target", "sleep 60");
    create("beh-sender", "sleep 60");
    mark_idle("beh-target");
    input("beh-target", "/model", true, None).unwrap();
    let sent = client::request(&Request::Send { name: "beh-target".into(), from: "beh-sender".into(), text: "done".into() }).unwrap();
    assert_eq!(sent.text.as_deref(), Some("queued"));
    let deadline = Instant::now() + Duration::from_secs(10);
    while !screen("beh-target").contains("Marigold hub") {
        assert!(Instant::now() < deadline, "it never came");
        std::thread::sleep(Duration::from_millis(50));
    }
}

#[test]
fn hub_never_types_over_a_person_typing() {
    keeper();
    create("typ-target", "sleep 60");
    create("typ-sender", "sleep 60");
    mark_idle("typ-target");
    let screen = || client::request(&Request::Peek { name: "typ-target".into() }).unwrap().text.unwrap_or_default();
    let mut conn = client::attach("typ-target", 100, 30).unwrap();
    // A focus report alone is not typing.
    conn.send_input(b"\x1b[I").unwrap();
    // the user has half a message in the prompt line.
    conn.send_input(b"ok its downloading").unwrap();
    // It comes over another connection than the message below: on a slow computer it can still be on its way.
    let deadline = Instant::now() + Duration::from_secs(5);
    while !screen().contains("ok its downloading") {
        assert!(Instant::now() < deadline, "what was typed never showed: {}", screen());
        std::thread::sleep(Duration::from_millis(20));
    }
    let send = || client::request(&Request::Send { name: "typ-target".into(), from: "typ-sender".into(), text: "done".into() });
    assert_eq!(send().unwrap().text.as_deref(), Some("queued"), "held, not typed");
    std::thread::sleep(Duration::from_millis(4500));
    assert!(!screen().contains("Marigold hub"), "typed over the user: {}", screen());
    // He sends his line; a few quiet seconds later the message goes in.
    conn.send_input(b"\r").unwrap();
    let deadline = Instant::now() + Duration::from_secs(10);
    while !screen().contains("Marigold hub") {
        assert!(Instant::now() < deadline, "never delivered after he sent: {}", screen());
        std::thread::sleep(Duration::from_millis(100));
    }
    let log = std::fs::read_to_string(marigold_core::hub::log_path()).unwrap();
    assert!(log.contains("typ-sender -> typ-target: queued (the user is typing there)"), "{log}");
    conn.detach();
    client::request(&Request::Kill { name: "typ-target".into() }).ok();
    client::request(&Request::Kill { name: "typ-sender".into() }).ok();
}

#[test]
fn a_renamed_session_still_sends_and_gets_its_mail_by_its_first_name() {
    keeper();
    create("first-name", "sleep 60");
    create("ren-peer", "sleep 60");
    client::request(&Request::Rename { name: "first-name".into(), to: "Renamed-X".into() }).unwrap();
    // Its MARIGOLD_SESSION is still "first-name": sending as it is sending as Renamed-X.
    let r = client::request(&Request::Send { name: "ren-peer".into(), from: "first-name".into(), text: "hi".into() }).unwrap();
    assert_eq!(r.text.as_deref(), Some("queued"));
    // Mail for Renamed-X (not idle-confirmed, so queued) is taken by its hook under the old name.
    client::request(&Request::Send { name: "Renamed-X".into(), from: "ren-peer".into(), text: "for you".into() }).unwrap();
    let mail = client::request(&Request::TakeMail { name: "first-name".into() }).unwrap().text.unwrap_or_default();
    assert!(mail.contains("for you") && mail.contains("\"ren-peer\""), "{mail}");
    let log = std::fs::read_to_string(marigold_core::hub::log_path()).unwrap();
    assert!(log.contains("Renamed-X -> ren-peer: queued"), "sender shown by its current name: {log}");
    // What waited for it already goes with it, also when it is renamed twice; and one that is too long is refused, not cut.
    for to in ["peer-2", "peer-3"] {
        client::request(&Request::Rename { name: if to == "peer-2" { "ren-peer" } else { "peer-2" }.into(), to: to.into() }).unwrap();
        std::thread::sleep(Duration::from_millis(2300)); // The keeper has looked at what waits.
    }
    // Restarted: gone, and there again under the name it has now.
    client::request(&Request::Kill { name: "peer-3".into() }).unwrap();
    std::thread::sleep(Duration::from_millis(2300)); // Also when the keeper looks in between.
    create("peer-3", "sleep 60");
    let mail = client::request(&Request::TakeMail { name: "peer-3".into() }).unwrap().text.unwrap_or_default();
    assert!(mail.contains("hi"), "{mail}");
    let long = client::request(&Request::Send { name: "peer-3".into(), from: "first-name".into(), text: "x".repeat(8001) }).unwrap_err().to_string();
    assert!(long.contains("8001") && long.contains("8000"), "{long}");
    client::request(&Request::Rename { name: "peer-3".into(), to: "ren-peer".into() }).unwrap();
    // Nobody else may take the old name.
    assert!(client::request(&Request::Rename { name: "ren-peer".into(), to: "first-name".into() }).is_err());
    client::request(&Request::Kill { name: "Renamed-X".into() }).ok();
    client::request(&Request::Kill { name: "ren-peer".into() }).ok();
}

fn input(name: &str, text: &str, enter: bool, expect: Option<&str>) -> anyhow::Result<()> {
    client::request(&Request::Input { name: name.into(), text: text.into(), enter, expect: expect.map(Into::into) }).map(|_| ())
}

fn screen(name: &str) -> String {
    client::request(&Request::Peek { name: name.into() }).unwrap().text.unwrap_or_default()
}

/// The chat window types without attaching: the message is sent, the size stays.
#[test]
fn input_from_the_chat_window_sends_a_message_without_resizing() {
    keeper();
    create("chat", "trap 'echo RESIZED' WINCH; read x; echo \"got:${x//[^a-z ]/}\"; stty size; sleep 30");
    input("chat", "hello there", true, None).unwrap();
    wait_for(|| screen("chat").contains("got:") && screen("chat").contains("24 80"));
    assert!(screen("chat").contains("hello there"));
    assert!(!screen("chat").contains("RESIZED"));
}

/// Keys answer the question the person saw, or nothing at all.
#[test]
fn an_answer_is_refused_when_the_question_changed() {
    keeper();
    create("menu", "echo 'Run rm notes.txt?'; read -rsn1 k; clear; echo \"answered:$k\"; echo 'Push to main?'; read -rsn1 k; echo \"second:$k\"; sleep 30");
    wait_for(|| screen("menu").contains("Run rm notes.txt?"));
    input("menu", "1", false, Some("Run rm notes.txt?")).unwrap();
    wait_for(|| screen("menu").contains("Push to main?"));
    let e = input("menu", "1", false, Some("Run rm notes.txt?")).unwrap_err();
    assert!(format!("{e:#}").contains("changed"), "{e:#}");
    std::thread::sleep(Duration::from_millis(200));
    assert!(!screen("menu").contains("second:"), "nothing was typed");
}

/// A message never joins a draft someone left in the terminal's prompt.
#[test]
fn a_chat_message_is_refused_over_an_unsent_draft() {
    keeper();
    create("draft", "read x; echo \"got:$x\"; sleep 30");
    let mut c = client::attach("draft", 80, 24).unwrap();
    c.send_input(b"half a thought").unwrap();
    wait_for(|| screen("draft").contains("half a thought"));
    let e = input("draft", "hello", true, None).unwrap_err();
    assert!(format!("{e:#}").contains("unsent text"), "{e:#}");
    assert!(!screen("draft").contains("got:"));
}

/// What stands in the prompt of the Claude Code that is installed: its grey words are none, yours are, and after deleting them none again.
#[test]
#[ignore = "needs Claude Code and a trusted folder"]
fn real_claude_prompt_text() {
    keeper();
    let claude = marigold_core::paths::find_program("claude").expect("claude").to_string_lossy().to_string();
    let argv = [&claude, "--model", "haiku", "--setting-sources", "project", "--name", "cmdtest"].map(String::from).to_vec();
    client::request(&Request::Create { name: "field".into(), cwd: std::env::var("CLAUDE_FOLDER").unwrap(), argv, resume: None, cols: 120, rows: 40 }).unwrap();
    wait_for(|| screen("field").contains("❯") && screen("field").contains("auto mode"));
    std::thread::sleep(Duration::from_millis(1500));
    println!("{}", screen("field"));
    let mut c = client::attach("field", 120, 40).unwrap();
    c.send_input(b"old words").unwrap();
    wait_for(|| screen("field").contains("old words"));
    std::thread::sleep(Duration::from_millis(1700));
    assert!(input("field", "hello", true, None).unwrap_err().to_string().contains("unsent text"));
    c.send_input(&[0x7f; 9]).unwrap();
    wait_for(|| !screen("field").contains("old words"));
    std::thread::sleep(Duration::from_millis(1700));
    // Its own command: it costs nothing, and it goes in although letters were typed last.
    input("field", "/model", true, None).unwrap();
    wait_for(|| marigold_core::chat::menu(&screen("field")).is_some());
    client::request(&Request::Kill { name: "field".into() }).unwrap();
}

/// The menus and commands of the Claude Code that is installed, through a real keeper: opened, read, left, and the ticked
/// choice taken for this session only, so no setting changes. Needs a folder that Claude trusts:
/// `CLAUDE_FOLDER=~/Projects/x cargo test -p marigold-core --test keeper -- --ignored real_claude_commands --nocapture`
#[test]
#[ignore = "needs Claude Code and a trusted folder"]
fn real_claude_commands() {
    use marigold_core::chat;
    keeper();
    let claude = marigold_core::paths::find_program("claude").expect("claude").to_string_lossy().to_string();
    let argv = [&claude, "--model", "haiku", "--setting-sources", "project", "--name", "cmdtest"].map(String::from).to_vec();
    client::request(&Request::Create { name: "cmd".into(), cwd: std::env::var("CLAUDE_FOLDER").unwrap(), argv, resume: None, cols: 120, rows: 40 }).unwrap();
    let see = || chat::live_screen("cmd");
    let keys = |k: &str, a: &str| input("cmd", k, false, Some(a)).map(drop);
    let until = |what: &str, f: &dyn Fn(&str) -> bool| {
        let deadline = Instant::now() + Duration::from_secs(12);
        while !f(&screen("cmd")) {
            assert!(Instant::now() < deadline, "{what}:\n{}", screen("cmd"));
            std::thread::sleep(Duration::from_millis(40));
        }
    };
    until("prompt", &|s| s.contains("❯") && s.contains("auto mode"));
    let open = |c: &str| {
        input("cmd", c, true, None).unwrap();
        until(c, &|s| chat::menu(s).is_some());
        std::thread::sleep(Duration::from_millis(400));
        let m = chat::menu(&screen("cmd")).unwrap();
        println!("== {c}: {} choices, keys: {}\n{}\n", m.question.as_ref().map_or(0, |q| q.choices.len()), m.hint, m.text);
        assert!(input("cmd", "hello", true, None).unwrap_err().to_string().contains("menu open"), "no message into a menu");
        m
    };
    for c in ["/usage", "/config", "/status", "/help", "/effort", "/advisor", "/mcp", "/permissions"] {
        open(c);
        chat::close_menu(see, keys).unwrap();
        until("prompt again", &|s| chat::in_the_way("cmd", s).is_none() && s.contains("❯"));
    }
    let q = open("/model").question.expect("numbered");
    // Up one and back again, then the ticked one with "s": for this session, where it is already so.
    keys("\x1b[A", &q.anchor).unwrap();
    until("moved", &|s| chat::menu(s).and_then(|m| m.question).is_some_and(|n| n.pointer + 1 == q.pointer));
    chat::choose(&q, q.pointer, true, see, keys).unwrap();
    until("model", &|s| chat::menu(s).is_none() && s.to_lowercase().contains("model"));
    println!("{}", screen("cmd"));
    input("cmd", "! sleep 30", true, None).unwrap();
    until("running", &|s| s.contains("Running…"));
    chat::stop(see, |k, a| input("cmd", k, false, a).map(drop)).unwrap();
    until("clean prompt", &|s| chat::in_the_way("cmd", s).is_none() && !s.contains("Running…"));
    println!("{}", screen("cmd"));
    assert!(!screen("cmd").lines().rev().take(6).any(|l| l.contains("sleep")));
    client::request(&Request::Kill { name: "cmd".into() }).unwrap();
}

/// Two real subagents and a command (Haiku, about a minute): a message to one of them, one stopped, the command stopped, and
/// the terminal at its own prompt after each.
/// `CLAUDE_FOLDER=~/Projects/x cargo test -p marigold-core --test keeper -- --ignored real_claude_helpers --nocapture`
#[test]
#[ignore = "needs Claude Code and a trusted folder; uses a few tokens"]
fn real_claude_helpers() {
    use marigold_core::{chat, helpers};
    keeper();
    let claude = marigold_core::paths::find_program("claude").expect("claude").to_string_lossy().to_string();
    let argv = [&claude, "--model", "haiku", "--setting-sources", "project", "--strict-mcp-config", "--name", "cmdtest", "--allowedTools", "Bash(sleep *)", "Agent"].map(String::from).to_vec();
    client::request(&Request::Create { name: "help".into(), cwd: std::env::var("CLAUDE_FOLDER").unwrap(), argv, resume: None, cols: 120, rows: 40 }).unwrap();
    let until = |what: &str, secs: u64, f: &dyn Fn(&str) -> bool| {
        let deadline = Instant::now() + Duration::from_secs(secs);
        while !f(&screen("help")) {
            assert!(Instant::now() < deadline, "{what}:\n{}", screen("help"));
            std::thread::sleep(Duration::from_millis(100));
        }
    };
    until("prompt", 15, &|s| s.contains("❯") && s.contains("auto mode"));
    input("help", "Do three things at once. 1: a background subagent (general-purpose, run_in_background true), description \"Counts slowly\", prompt \"Run the Bash command `sleep 12` five times, one after the other, in the foreground\". 2: another one like it, description \"Waits a while\", prompt \"Run the Bash command `sleep 12` five times, one after the other, in the foreground. If the user writes to you, answer in one line, then go on.\" 3: run the Bash command `sleep 200` yourself, in the background. Then say only OK.", true, None).unwrap();
    until("both run", 45, &|s| s.contains("Waiting for 2"));
    let at_rest = |s: &str| chat::in_the_way("help", s).is_none() && s.contains("❯");
    let took = Instant::now();
    // A word of this run only: older conversations are in the same folder.
    let word = format!("PELICAN{}", std::process::id());
    helpers::say(&mut helpers::Live("help"), "Waits a while", &format!("What is your task? Start your answer with the word {word}.")).unwrap();
    println!("a message took {:?}\n{}", took.elapsed(), screen("help"));
    until("its own prompt", 1, &at_rest);
    assert!(format!("{:#}", helpers::say(&mut helpers::Live("help"), "Nobody", "hello").unwrap_err()).contains("any more"));
    until("its own prompt", 1, &at_rest);
    for name in ["sleep 200", "Counts slowly"] {
        helpers::stop(&mut helpers::Live("help"), name).unwrap();
        println!("stopped {name}\n{}", screen("help"));
        until("its own prompt", 1, &at_rest);
    }
    // It was the other one that got the message: its own file has it.
    let project = marigold_core::paths::home().join(".claude/projects").join(std::env::var("CLAUDE_FOLDER").unwrap().replace(['/', '.'], "-"));
    let asked = || std::process::Command::new("grep").args(["-rlE", "--include=agent-*.jsonl", "-m1", &format!(r#""text":"{word}"#)]).arg(&project).output().is_ok_and(|o| !o.stdout.is_empty());
    let deadline = Instant::now() + Duration::from_secs(12);
    while !asked() {
        assert!(Instant::now() < deadline, "no answer:\n{}", screen("help"));
        std::thread::sleep(Duration::from_millis(500));
    }
    client::request(&Request::Kill { name: "help".into() }).unwrap();
}

/// With the real Claude Code and its "trust this folder?" menu (no tokens, and the
/// folder is not trusted: it answers "No, exit"). Run after a Claude Code update:
/// `cargo test -p marigold-core --test keeper -- --ignored real_claude`
#[test]
#[ignore = "needs Claude Code"]
fn real_claude_menu_is_read_and_answered() {
    use marigold_core::chat;
    keeper();
    let dir = std::env::temp_dir().join(format!("marigold-untrusted-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let claude = marigold_core::paths::find_program("claude").expect("claude");
    client::request(&Request::Create { name: "real".into(), cwd: dir.to_string_lossy().into(), argv: vec![claude.to_string_lossy().into()], resume: None, cols: 100, rows: 32 }).unwrap();
    let menu = || chat::question(&screen("real"));
    let deadline = Instant::now() + Duration::from_secs(30);
    while menu().is_none() {
        assert!(Instant::now() < deadline, "no menu on:\n{}", screen("real"));
        std::thread::sleep(Duration::from_millis(50));
    }
    let seen = menu().unwrap();
    let no = seen.choices.iter().position(|c| c.label.starts_with("No")).unwrap();
    // Put the pointer on the other choice first, so the answer has to move it back.
    let other = if seen.pointer == no { "\x1b[B" } else { "" };
    input("real", other, false, Some(&seen.anchor)).unwrap();
    wait_for(|| menu().is_some_and(|q| q.pointer != no));
    let mut typed = Vec::new();
    // Like a person: click again when told the answer was not taken.
    let mut clicks = 0;
    while let Err(e) = chat::answer(&seen, no, || chat::live_screen("real"), |k, anchor| {
        typed.push(k.to_string());
        input("real", k, false, Some(anchor))
    }) {
        clicks += 1;
        assert!(clicks < 5 && e.to_string().contains("try again"), "{e:#}");
    }
    assert_eq!(typed[..2], ["\x1b[A", "\r"]);
    assert!(typed[2..].iter().all(|k| k == "\r"));
    let deadline = Instant::now() + Duration::from_secs(15);
    while info("real").is_some_and(|i| i.exit_code.is_none()) {
        assert!(Instant::now() < deadline, "still running:\n{}", screen("real"));
        std::thread::sleep(Duration::from_millis(50));
    }
    std::fs::remove_dir_all(&dir).unwrap();
}

/// What Esc does to Claude Code at work with a message in its queue, and that "everybody stop" holds.
/// `CLAUDE_FOLDER=~/Projects/x cargo test -p marigold-core --test keeper -- --ignored real_claude_stops --nocapture`
#[test]
#[ignore = "needs Claude Code and a trusted folder; uses a few tokens"]
fn real_claude_stops() {
    use marigold_core::group::{self, How};
    keeper();
    let claude = marigold_core::paths::find_program("claude").expect("claude").to_string_lossy().to_string();
    let argv = [&claude, "--model", "haiku", "--setting-sources", "project", "--strict-mcp-config", "--name", "stoptest", "--allowedTools", "Bash(sleep *)", "Agent"].map(String::from).to_vec();
    client::request(&Request::Create { name: "stp".into(), cwd: std::env::var("CLAUDE_FOLDER").unwrap(), argv, resume: None, cols: 120, rows: 40 }).unwrap();
    let until = |what: &str, secs: u64, f: &dyn Fn(&str) -> bool| {
        let deadline = Instant::now() + Duration::from_secs(secs);
        while !f(&screen("stp")) {
            assert!(Instant::now() < deadline, "{what}:\n{}", screen("stp"));
            std::thread::sleep(Duration::from_millis(100));
        }
    };
    until("prompt", 20, &|s| s.contains("❯") && s.contains("auto mode"));
    assert_eq!(group::stop("stp").how, How::Rests, "nothing is typed into one that rests");
    input("stp", "Run the Bash command `sleep 90` in the foreground, then say DONE.", true, None).unwrap();
    until("it works", 40, &|s| s.contains("sleep 90") && s.contains("Running"));
    input("stp", "When you read this, run the Bash command `sleep 91` in the foreground.", true, None).unwrap();
    std::thread::sleep(Duration::from_secs(1));
    println!("== before\n{}", screen("stp"));
    let took = Instant::now();
    let got = group::stop("stp");
    println!("== {got:?} after {:?}\n{}", took.elapsed(), screen("stp"));
    for i in 1..=4 {
        std::thread::sleep(Duration::from_secs(4));
        println!("== {} s later\n{}", i * 4, screen("stp"));
    }
    assert_eq!(got.how, How::Stopped);
    client::request(&Request::Kill { name: "stp".into() }).unwrap();
}

/// Stopped before it answers: the message comes out of the prompt again, and the next one goes in alone. Settings as above.
#[test]
#[ignore = "needs Claude Code and a trusted folder; uses a few tokens"]
fn real_claude_gives_a_message_back() {
    use marigold_core::{chat, live, transcript};
    keeper();
    let claude = marigold_core::paths::find_program("claude").expect("claude").to_string_lossy().to_string();
    let id = "5f0c1c1e-7a51-4a55-9d0e-".to_string() + &format!("{:012x}", live::now_ms());
    let argv = [&claude, "--model", "haiku", "--setting-sources", "project", "--strict-mcp-config", "--session-id", &id].map(String::from).to_vec();
    let cwd = std::env::var("CLAUDE_FOLDER").unwrap();
    client::request(&Request::Create { name: "back".into(), cwd: cwd.clone(), argv, resume: None, cols: 120, rows: 40 }).unwrap();
    wait_for(|| screen("back").contains("mode on"));
    std::thread::sleep(Duration::from_secs(1));
    let file = transcript::session_file(&cwd, &id);
    for text in ["Write a poem of 60 lines\nabout boats.", "Write a poem.\n\nIt has 60 lines.\nIt is about bridges.\nIt rhymes."] {
        // Now and then it has begun to answer by then: the message stays in the conversation, and that is right.
        let back = (0..4).find_map(|n| {
            // Each its own words: the conversation has the one before.
            let text = format!("{text} ({n})");
            chat::say("back", &text).unwrap();
            std::thread::sleep(Duration::from_millis(900));
            let at = Instant::now();
            let back = chat::stop(|| Ok(screen("back")), |k, a| input("back", k, false, a).map(drop)).unwrap();
            println!("== stop took {:?}", at.elapsed());
            println!("== {back:?}\n{}", screen("back"));
            assert!(back.is_some() || screen("back").contains("Interrupted"));
            Some((back?, text))
        });
        let (back, text) = back.expect("it answered every time");
        assert_eq!(chat::given_back(back, Some(&file)).text, text);
    }
    chat::say("back", "Say only: hi").unwrap();
    std::thread::sleep(Duration::from_secs(4));
    let all = std::fs::read_to_string(&file).unwrap();
    println!("{}", screen("back"));
    assert!(all.contains("\"Say only: hi\"") && !all.contains("boats.Say") && !all.contains("rhymes.Say"));
    client::request(&Request::Kill { name: "back".into() }).unwrap();
}

/// Everything Marigold reads from Claude Code's screen in a working day, on the Claude Code that is installed: run it after an update of
/// that one. The mode, a question about a command, Claude's own question, the queue. Settings as above.
#[test]
#[ignore = "needs Claude Code and a trusted folder; uses a few tokens"]
fn real_claude_screen_words() {
    use marigold_core::{chat, mode, proto::Status, status};
    keeper();
    let claude = marigold_core::paths::find_program("claude").expect("claude").to_string_lossy().to_string();
    let argv = [&claude, "--model", "haiku", "--setting-sources", "project", "--strict-mcp-config", "--permission-mode", "default"].map(String::from).to_vec();
    client::request(&Request::Create { name: "words".into(), cwd: std::env::var("CLAUDE_FOLDER").unwrap(), argv, resume: None, cols: 120, rows: 40 }).unwrap();
    let see = || Ok(screen("words"));
    let keys = |k: &str, a: &str| input("words", k, false, Some(a)).map(drop);
    let until = |what: &str, f: &dyn Fn(&str) -> bool| {
        let end = Instant::now() + Duration::from_secs(12);
        while !f(&screen("words")) {
            assert!(Instant::now() < end, "{what}:\n{}", screen("words"));
            std::thread::sleep(Duration::from_millis(80));
        }
    };
    until("a mode", &|s| mode::read(s).is_some());
    std::thread::sleep(Duration::from_secs(1));
    let mut modes = vec![mode::read(&screen("words")).unwrap()];
    for _ in 0..5 {
        modes.push(mode::turn(None, see, keys).unwrap().mode);
    }
    println!("== modes {modes:?}");
    assert!(modes.contains(&"edits") && modes.contains(&"plan"));
    assert!(mode::turn(Some("manual"), see, keys).unwrap().found);

    // The first question after a change of mode, answered with the choice that its pointer is on already.
    chat::say("words", "Run exactly this Bash command: touch /tmp/marigold-words-yes").unwrap();
    until("asks for a yes", &|s| chat::question(s).is_some());
    let q = chat::question(&screen("words")).unwrap();
    assert!(q.pointer == 0 && q.choices[0].label.starts_with("Yes"));
    // As long as a person needs to read it: in its first moment Claude Code can drop an Enter, and then "try again" is said.
    std::thread::sleep(Duration::from_millis(800));
    let at = Instant::now();
    chat::answer(&q, 0, see, keys).unwrap();
    println!("== yes, after {:?}", at.elapsed());
    until("done", &|s| status::classify(s).0 == Status::Idle);
    assert!(std::fs::remove_file("/tmp/marigold-words-yes").is_ok());
    assert!(mode::turn(Some("plan"), see, keys).unwrap().found && mode::turn(Some("manual"), see, keys).unwrap().found);

    chat::say("words", "Run exactly this Bash command: touch /tmp/marigold-words-test").unwrap();
    until("asks about the command", &|s| chat::question(s).is_some());
    let q = chat::question(&screen("words")).unwrap();
    println!("== {q:#?}\n{}", screen("words"));
    assert_eq!(status::classify(&screen("words")).0, Status::Waiting);
    assert!(q.text.contains("touch /tmp/marigold-words-test") && q.choices.len() >= 2 && chat::in_the_way("words", &screen("words")).is_some());
    let no = q.choices.iter().position(|c| c.label.starts_with("No")).expect("a No");
    chat::answer(&q, no, see, keys).unwrap();
    until("told no", &|s| status::classify(s).1 == "Interrupted");
    println!("== told no\n{}", screen("words"));

    chat::say("words", "Use the AskUserQuestion tool now: ask me which fruit I like, with the options Apple and Pear, each with a short description. Then say only the fruit.").unwrap();
    until("its own question", &|s| chat::question(s).is_some_and(|q| q.choices.iter().any(|c| c.label.contains("Pear"))));
    let q = chat::question(&screen("words")).unwrap();
    println!("== {q:#?}\n{}", screen("words"));
    assert_eq!(status::classify(&screen("words")).0, Status::Waiting);
    assert!(q.choices.iter().all(|c| !c.label.is_empty()) && q.choices.iter().find(|c| c.label.contains("Pear")).is_some_and(|c| !c.detail.is_empty()));
    chat::answer(&q, q.choices.iter().position(|c| c.label.contains("Pear")).unwrap(), see, keys).unwrap();
    until("answered", &|s| status::classify(s).0 != Status::Waiting);

    until("at rest", &|s| status::classify(s).0 == Status::Idle);
    // Own words: in a list to tick (it stays, with a button to go on), and under a plan.
    chat::say("words", "Use the AskUserQuestion tool with one question, multiSelect true: which fruits, options Apple and Pear. Then say only what I answered.").unwrap();
    until("a list to tick", &|s| chat::question(s).is_some_and(|q| q.choices.iter().any(|c| c.label.starts_with("[ ] Type"))));
    let q = chat::question(&screen("words")).unwrap();
    assert_eq!(status::classify(&screen("words")).0, Status::Waiting);
    chat::write_choice(&q, q.choices.iter().position(|c| chat::own_words(&c.label)).unwrap(), "2 red plums", see, keys).unwrap();
    until("ticked", &|s| s.contains("[✔] 2 red plums"));
    let q = chat::question(&screen("words")).unwrap();
    println!("== {q:#?}");
    chat::answer(&q, q.choices.iter().position(|c| c.label == "Submit").unwrap(), see, keys).unwrap();
    until("read", &|s| s.contains("→ 2 red plums") && status::classify(s).0 == Status::Idle);
    assert!(mode::turn(Some("plan"), see, keys).unwrap().found);
    chat::say("words", "Without looking at any file: plan to add a line to notes.txt. Two lines of plan, then call ExitPlanMode.").unwrap();
    until("the plan", &|s| chat::question(s).is_some_and(|q| q.choices.iter().any(|c| chat::own_words(&c.label))));
    let q = chat::question(&screen("words")).unwrap();
    println!("== {q:#?}");
    chat::write_choice(&q, q.choices.iter().position(|c| chat::own_words(&c.label)).unwrap(), "3 lines, and say the word marmalade", see, keys).unwrap();
    until("the plan again", &|s| status::classify(s).0 == Status::Working || chat::question(s).is_some_and(|q| q.text.contains("marmalade")) || s.contains("Rejected"));
    input("words", "\x1b", false, None).unwrap();
    std::thread::sleep(Duration::from_secs(1));
    if chat::question(&screen("words")).is_some() {
        input("words", "\x1b", false, None).unwrap();
    }
    until("at rest", &|s| status::classify(s).0 == Status::Idle && mode::read(s).is_some());
    chat::say("words", "Write a poem of 80 lines about boats.").unwrap();
    until("works", &|s| status::classify(s).0 == Status::Working);
    chat::say("words", "And then say hi.").unwrap();
    std::thread::sleep(Duration::from_millis(600));
    println!("== queue {:?}\n{}", chat::queued_on_screen(&screen("words")), screen("words"));
    assert_eq!(status::classify(&screen("words")).0, Status::Working);
    client::request(&Request::Kill { name: "words".into() }).unwrap();
}

/// A whole day with ChatGPT on the Codex that is installed, against a stand-in for OpenAI's server (`CODEX_STANDIN`, its address): the
/// hooks are allowed on its screen, then a message, a question about a command, one of its own, its modes, the queue, a message from
/// another session, and the same conversation again after an end. In a Codex home of its own; nothing is signed in, nothing is used up.
#[test]
#[ignore = "needs Codex and a stand-in for its server"]
fn real_codex_works_like_the_others() {
    use marigold_core::{again, chat, codex, live, mode, status, transcript};
    let base = std::env::var("CODEX_STANDIN").expect("CODEX_STANDIN");
    let home = std::env::temp_dir().join(format!("marigold-codex-{}", std::process::id()));
    let work = home.join("work");
    std::fs::create_dir_all(&work).unwrap();
    let cwd = work.to_string_lossy().to_string();
    std::fs::write(home.join("config.toml"), format!("model = \"gpt-6.1-sol\"\nmodel_provider = \"mock\"\ncheck_for_update_on_startup = false\n[model_providers.mock]\nname = \"Mock\"\nbase_url = \"{base}\"\nwire_api = \"responses\"\nrequires_openai_auth = false\n[analytics]\nenabled = false\n[projects.\"{cwd}\"]\ntrust_level = \"trusted\"\n")).unwrap();
    // SAFETY: this test runs alone (it is ignored).
    unsafe { std::env::set_var("CODEX_HOME", &home) };
    keeper();
    // The real program writes its hooks, and only for Codex: the other two files are in the home of this test.
    let me = env!("CARGO_BIN_EXE_marigold");
    let events = ["SessionStart", "UserPromptSubmit", "PreToolUse", "PermissionRequest", "PostToolUse", "Stop", "Interrupt", "SessionEnd"];
    let group = serde_json::json!([{ "hooks": [{ "type": "command", "command": format!("{me} hook --codex"), "timeout": 10 }] }]);
    let hooks: serde_json::Map<_, _> = events.iter().map(|e| (e.to_string(), group.clone())).collect();
    std::fs::write(home.join("hooks.json"), serde_json::json!({ "hooks": hooks }).to_string()).unwrap();
    assert!(!marigold_core::setup::codex_trusted());

    let program = marigold_core::paths::find_program("codex").expect("codex").to_string_lossy().to_string();
    let start = |argv: Vec<String>| client::request(&Request::Create { name: "day".into(), cwd: cwd.clone(), argv, resume: None, cols: 120, rows: 40 }).unwrap();
    let see = || Ok(screen("day"));
    let keys = |k: &str, a: &str| input("day", k, false, Some(a)).map(drop);
    let until = |what: &str, f: &dyn Fn(&str) -> bool| {
        let end = Instant::now() + Duration::from_secs(12);
        while !f(&screen("day")) {
            assert!(Instant::now() < end, "{what}:\n{}", screen("day"));
            std::thread::sleep(Duration::from_millis(80));
        }
    };
    let now = || {
        let mut all = client::request(&Request::List).unwrap().sessions;
        let records = live::apply_from_disk(&mut all);
        let s = all.into_iter().find(|s| s.name == "day").unwrap();
        let rec = live::record_for(&records, &s).cloned();
        (s, rec)
    };
    let is = |what: &str, f: &dyn Fn(&proto::SessionInfo) -> bool| {
        let end = Instant::now() + Duration::from_secs(12);
        while !f(&now().0) {
            assert!(Instant::now() < end, "{what}: {:#?}\n{}", now().0, screen("day"));
            std::thread::sleep(Duration::from_millis(80));
        }
        now().0
    };

    start(vec![program, "--no-daemon".into()]);
    until("the hooks are asked about", &|s| chat::question(s).is_some_and(|q| q.choices.iter().any(|c| c.label.starts_with("Trust all"))));
    let q = chat::question(&screen("day")).unwrap();
    chat::answer(&q, q.choices.iter().position(|c| c.label.starts_with("Trust all")).unwrap(), see, keys).unwrap_or_else(|e| panic!("{e}: {q:#?}\n{}", screen("day")));
    until("at rest", &|s| mode::read(s).is_some() && status::classify(s).0 == Status::Idle);
    assert!(marigold_core::setup::codex_trusted(), "what was said there is read from its file");

    chat::say("day", "Say hello").unwrap();
    let s = is("its first answer, from the hooks", &|s| s.live && s.status == Status::Idle && s.note.contains("Hello"));
    println!("== answered: {s:#?}");
    let id = now().1.expect("a record").session_id.expect("its id");
    let file = codex::file(&id).expect("its conversation");

    chat::say("day", "OUT touch made-by-codex.txt").unwrap();
    let s = is("it needs you", &|s| s.status == Status::Waiting);
    println!("== asks: {} | {}\n{}", s.activity, s.note, screen("day"));
    until("its question", &|s| chat::question(s).is_some());
    let q = chat::question(&screen("day")).unwrap();
    assert!(q.text.contains("touch made-by-codex.txt"), "{q:#?}");
    chat::answer(&q, 0, see, keys).unwrap();
    is("it went on", &|s| s.status == Status::Idle);
    assert!(work.join("made-by-codex.txt").is_file());

    std::fs::write(work.join("a.txt"), "hello\n").unwrap();
    chat::say("day", "PATCH it").unwrap();
    is("a file changed", &|s| s.status == Status::Idle && s.since_ms.is_some() && work.join("made.txt").is_file());

    assert!(mode::turn(Some("plan"), see, keys).unwrap_or_else(|e| panic!("{e}\n{}", screen("day"))).found);
    chat::say("day", "ASK me").unwrap();
    let s = is("its own question", &|s| s.status == Status::Waiting);
    println!("== own question: {}\n{}", s.activity, screen("day"));
    until("the colours", &|s| chat::question(s).is_some_and(|q| q.choices.iter().any(|c| c.label.contains("Blue"))));
    let q = chat::question(&screen("day")).unwrap();
    chat::answer(&q, q.choices.iter().position(|c| c.label.contains("Blue")).unwrap(), see, keys).unwrap();
    is("answered", &|s| s.status == Status::Idle);
    assert!(mode::turn(Some("default"), see, keys).unwrap().found);

    // Its own lists are buttons, and close again.
    chat::say("day", "/model").unwrap();
    until("its models", &|s| chat::menu(s).is_some_and(|m| m.text.contains("GPT-6.1 Sol")));
    input("day", "\x1b", false, None).unwrap();
    until("closed", &|s| mode::read(s).is_some());

    // Stopped at work: at rest at once, without a Stop from it.
    chat::say("day", "SLOW one").unwrap();
    is("at work", &|s| s.status == Status::Working);
    until("says so itself", &|s| status::classify(s).0 == Status::Working);
    chat::stop(see, |k, a| input("day", k, false, a).map(drop)).unwrap();
    is("stopped", &|s| s.status == Status::Idle);

    // A message from another session, while it rests.
    client::request(&Request::Send { name: "day".into(), from: "notes".into(), text: "RUN echo from-the-other".into() }).unwrap();
    // It waits a moment behind what a person sent.
    until("the mail", &|s| s.contains("Marigold hub: message"));
    std::thread::sleep(Duration::from_secs(2));
    is("the message was read", &|s| s.status == Status::Idle);
    println!("== after the mail\n{}", screen("day"));
    assert!(screen("day").contains("Marigold hub: message"));

    let mut t = transcript::Transcript::default();
    for line in std::fs::read_to_string(&file).unwrap().lines() { t.push_line(line); }
    let said = format!("{t:#?}");
    for what in ["Say hello", "Hello, that is done.", "touch made-by-codex.txt", "made.txt", "Which colour", "from-the-other"] {
        assert!(said.contains(what), "{what} isn't in the chat:\n{said}");
    }

    // It ends, and comes back in the same conversation.
    let (s, rec) = now();
    let left = again::note(&[s], &rec.into_iter().map(|r| ("day".to_string(), r)).collect(), &[]);
    client::request(&Request::Kill { name: "day".into() }).unwrap();
    wait_for(|| info("day").is_none_or(|s| s.status == Status::Exited));
    let argv = again::plan(&left).remove(0).1.expect("a way back");
    println!("== again: {argv:?}");
    assert!(argv.contains(&id) && argv.contains(&"--no-daemon".to_string()));
    start(argv);
    until("back", &|s| mode::read(s).is_some());
    chat::say("day", "QUESTION now").unwrap();
    let s = is("it asks in its last words", &|s| s.live && s.note == "Shall I go on?");
    assert!(live::asks(&s));
    assert_eq!(now().1.unwrap().session_id, Some(id));

    // Its work goes to another one, which is told where to read.
    use marigold_core::handover;
    let old = now().0;
    let w = handover::write(&old).unwrap();
    let text = std::fs::read_to_string(&w.read).unwrap();
    for what in ["Say hello", "QUESTION now", "Shall I go on?"] { assert!(text.contains(what), "{what}:\n{text}"); }
    assert!(!text.contains("from-the-other") && std::fs::read_to_string(&w.chat).unwrap().contains("from-the-other"), "another session's words aren't the person's");
    client::request(&Request::Create { name: "heir".into(), cwd: cwd.clone(), argv: handover::argv(marigold_core::agent::Agent::ChatGPT, &w.folder), resume: None, cols: 120, rows: 50 }).unwrap();
    client::request(&Request::Send { name: "heir".into(), from: marigold_core::agent::HANDED.into(), text: handover::message(&old, &w, "Say hello") }).unwrap();
    let end = Instant::now() + Duration::from_secs(12);
    while !info("heir").is_some_and(|s| { let mut l = [s]; live::apply_from_disk(&mut l); l[0].live && l[0].status == Status::Idle }) {
        assert!(Instant::now() < end, "{:?}\n{}", info("heir"), screen("heir"));
        std::thread::sleep(Duration::from_millis(100));
    }
    assert!(screen("heir").contains("hands work over"));
    client::request(&Request::Kill { name: "heir".into() }).unwrap();
    client::request(&Request::Kill { name: "day".into() }).unwrap();
    let _ = std::fs::remove_dir_all(&home);
}

/// "Stop everybody" for Gemini (agy): at rest, at work, and with its question on the screen. Uses a few tokens of the account it is signed in with.
#[test]
#[ignore = "needs agy, signed in"]
fn real_gemini_stops() {
    use marigold_core::{chat, group::{self, How}, proto::Status, status};
    keeper();
    let agy = marigold_core::paths::find_program("agy").expect("agy").to_string_lossy().to_string();
    // A folder of the test's own: only that one is said to be trusted.
    let own = std::env::temp_dir().join("marigold-gemini-test");
    std::fs::create_dir_all(&own).unwrap();
    client::request(&Request::Create { name: "gem".into(), cwd: own.to_string_lossy().into(), argv: vec![agy, "--mode".into(), "accept-edits".into()], resume: None, cols: 120, rows: 40 }).unwrap();
    let is = |s: &str| status::classify(s).0;
    let until = |what: &str, secs: u64, f: &dyn Fn(&str) -> bool| {
        let end = Instant::now() + Duration::from_secs(secs);
        while !f(&screen("gem")) {
            assert!(Instant::now() < end, "{what}: {:?}\n{}", is(&screen("gem")), screen("gem"));
            std::thread::sleep(Duration::from_millis(100));
        }
    };
    until("start", 30, &|s| s.contains("Do you trust") || is(s) == Status::Idle && s.contains('>'));
    if screen("gem").contains("Do you trust") {
        assert!(screen("gem").contains("marigold-gemini-test") && screen("gem").contains("> Yes, I trust"));
        input("gem", "\r", false, None).unwrap();
    }
    until("prompt", 30, &|s| is(s) == Status::Idle && s.lines().any(|l| l.trim_start().starts_with('>')));
    std::thread::sleep(Duration::from_secs(2));
    assert_eq!(group::stop("gem").how, How::Rests);
    chat::say("gem", "Write a poem of 60 lines about a bridge. No tools.").unwrap();
    until("it works", 20, &|s| is(s) == Status::Working);
    std::thread::sleep(Duration::from_secs(2));
    let at = Instant::now();
    let got = group::stop("gem");
    println!("== {got:?} after {:?}\n{}", at.elapsed(), screen("gem"));
    assert_eq!(got.how, How::Stopped);
    until("it rests", 40, &|s| is(s) == Status::Idle);
    println!("== rests\n{}", screen("gem"));
    chat::say("gem", "Run exactly this shell command: touch made-by-the-test").unwrap();
    until("it asks", 40, &|s| chat::question(s).is_some());
    let before = chat::question(&screen("gem"));
    assert_eq!(group::stop("gem").how, How::Asks);
    std::thread::sleep(Duration::from_millis(500));
    assert_eq!(chat::question(&screen("gem")), before);
    input("gem", "\x1b", false, None).unwrap();
    client::request(&Request::Kill { name: "gem".into() }).unwrap();
}

/// "Stop everybody" with hooks, as it is for a person: while its question waits, with a subagent at work and it itself at rest, and
/// with both at work. Settings as above.
#[test]
#[ignore = "needs Claude Code and a trusted folder; uses some tokens"]
fn real_claude_stops_its_subagents() {
    use marigold_core::{chat, group::{self, How}, live, proto::Status, status};
    keeper();
    let claude = marigold_core::paths::find_program("claude").expect("claude").to_string_lossy().to_string();
    let hook = serde_json::json!([{ "hooks": [{ "type": "command", "command": format!("{} hook", env!("CARGO_BIN_EXE_marigold")) }] }]);
    let all: serde_json::Map<String, serde_json::Value> = marigold_core::setup::EVENTS.iter().map(|e| (e.to_string(), hook.clone())).collect();
    let settings = serde_json::json!({ "hooks": all }).to_string();
    let argv = [&claude, "--model", "haiku", "--setting-sources", "project", "--strict-mcp-config", "--settings", &settings, "--permission-mode", "default", "--allowedTools", "Bash(sleep *)", "Agent"].map(String::from).to_vec();
    client::request(&Request::Create { name: "subs".into(), cwd: std::env::var("CLAUDE_FOLDER").unwrap(), argv, resume: None, cols: 120, rows: 40 }).unwrap();
    let now = || {
        let mut l: Vec<_> = client::request(&Request::List).unwrap().sessions.into_iter().filter(|s| s.name == "subs").collect();
        live::apply_from_disk(&mut l);
        l.pop().unwrap()
    };
    let running = || now().all_agents().filter(|a| a.ended.is_none()).count();
    let until = |what: &str, secs: u64, f: &dyn Fn() -> bool| {
        let end = Instant::now() + Duration::from_secs(secs);
        while !f() {
            assert!(Instant::now() < end, "{what}: {:?} {}\n{}", now().status, running(), screen("subs"));
            std::thread::sleep(Duration::from_millis(100));
        }
    };
    until("prompt", 20, &|| screen("subs").contains("mode on"));
    std::thread::sleep(Duration::from_secs(1));
    chat::say("subs", "Run exactly this Bash command: touch /tmp/marigold-subs-test").unwrap();
    until("asks", 20, &|| chat::question(&screen("subs")).is_some());
    let before = chat::question(&screen("subs"));
    assert_eq!(group::stop("subs").how, How::Asks);
    std::thread::sleep(Duration::from_millis(500));
    assert_eq!(chat::question(&screen("subs")), before, "its question stands as it was");
    input("subs", "\x1b", false, None).unwrap();
    until("at rest", 10, &|| now().status == Status::Idle);

    let ask = "Start ONE subagent with the Agent tool in the background (run_in_background true); its only task: run the Bash command `sleep 50` in the foreground and then say FINISHED. When it is started, say only: started.";
    // Stopped with the button in Marigold, which is no tool of Claude's.
    chat::say("subs", ask).unwrap();
    until("a subagent at work", 30, &|| running() > 0);
    until("rests", 20, &|| now().status != Status::Working || screen("subs").contains("started"));
    let s = now();
    let one = s.all_agents().find(|a| a.ended.is_none()).unwrap().desc.clone();
    marigold_core::helpers::stop(&mut marigold_core::helpers::Live("subs"), &one).unwrap();
    until("stopped by a person, it ends in the list", 20, &|| running() == 0);
    until("it rests", 30, &|| now().status == Status::Idle);

    for busy in [false, true] {
        chat::say("subs", ask).unwrap();
        until("a subagent at work", 30, &|| running() > 0);
        if busy {
            until("rests", 20, &|| now().status == Status::Idle);
            chat::say("subs", "Now run the Bash command `sleep 40` yourself, in the foreground.").unwrap();
            until("both", 20, &|| screen("subs").contains("sleep 40") && status::classify(&screen("subs")).0 == Status::Working);
            std::thread::sleep(Duration::from_secs(1));
        } else {
            until("rests", 20, &|| now().status != Status::Working || screen("subs").contains("started"));
        }
        let at = Instant::now();
        let got = group::stop("subs");
        println!("== busy {busy}: {got:?} after {:?}", at.elapsed());
        until("the subagent ends too", 25, &|| running() == 0);
        println!("== none left after {:?}\n{}", at.elapsed(), screen("subs"));
        until("it rests", 15, &|| now().status == Status::Idle);
        assert_eq!(got.how, How::Stopped, "at rest, but its subagent worked");
    }
    client::request(&Request::Kill { name: "subs".into() }).unwrap();
}

#[test]
fn everybody_stop_presses_esc_only_where_something_works() {
    use marigold_core::group::{self, How};
    keeper();
    let line = "─".repeat(40);
    let boxed = |above: &str| format!("clear; printf '%s\\n' '{above}' '' '{line}' '❯ ' '{line}' '  auto mode on'");
    // At work until Esc; then it shows what is typed, with every key visible.
    create("st-works", &format!("stty -echo -icanon; {}; k=$(head -c1 | od -An -tx1); {}; echo got$k; cat -v", boxed("✢ Nucleating… (2s · ↓ 91 tokens)"), boxed("⎿ Interrupted")));
    create("st-asks", "stty -echo -icanon; printf '%s\\n' 'Do you want to proceed?' '❯ 1. Yes' '  2. No'; cat -v");
    create("st-rests", &format!("stty -echo -icanon; {}; cat -v", boxed("● Done.")));
    wait_for(|| screen("st-works").contains("auto mode on") && screen("st-asks").contains("2. No") && screen("st-rests").contains("auto mode on"));
    assert_eq!(group::stop("st-works").how, How::Stopped);
    wait_for(|| screen("st-works").contains("got 1b") && screen("st-works").contains("Stop. I stopped you"));
    // (A message goes in as a paste, which has two marks of its own.)
    assert!(!screen("st-works").replace("^[[200~", "").replace("^[[201~", "").contains("^["), "Esc once: {}", screen("st-works"));
    let (asks, rests) = (screen("st-asks"), screen("st-rests"));
    assert_eq!((group::stop("st-asks").how, group::stop("st-rests").how), (How::Asks, How::Rests));
    std::thread::sleep(Duration::from_millis(300));
    assert_eq!((screen("st-asks"), screen("st-rests")), (asks, rests), "nothing was typed there");
    // A message: in, or with the reason why not.
    assert_eq!(group::tell("st-rests", "hello all").how, How::Told);
    wait_for(|| screen("st-rests").contains("hello all"));
    assert_eq!(group::tell("st-asks", "hello all").how, How::Lost);
    let gone = group::tell("nobody", "x");
    assert!(gone.how == How::Lost && gone.why.unwrap().contains("nobody"));
    for n in ["st-works", "st-asks", "st-rests"] { client::request(&Request::Kill { name: n.into() }).ok(); }
}
