//! What runs comes back after the keeper was cut short: the real programs, with a stand-in for claude, in a home of their own.

use marigold_core::proto::{Request, Response};
use std::io::{BufRead, BufReader, Write};
use std::os::unix::{fs::PermissionsExt, net::UnixStream};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::Duration;

struct Home(PathBuf);
impl Drop for Home {
    fn drop(&mut self) {
        let _ = self.run(&["keeper", "stop"]);
        let _ = std::fs::remove_dir_all(&self.0);
    }
}
impl Home {
    fn command(&self, program: &str) -> Command {
        let mut c = Command::new(program);
        c.env_clear().env("HOME", &self.0).env("XDG_RUNTIME_DIR", self.0.join("run")).env("SHELL", "/bin/sh").env("PATH", format!("{}:/usr/bin:/bin", self.0.join("bin").display()));
        c.stdin(Stdio::null());
        c
    }
    fn run(&self, args: &[&str]) -> String {
        let o = self.command(env!("CARGO_BIN_EXE_marigold")).args(args).output().unwrap();
        String::from_utf8_lossy(&[o.stdout, o.stderr].concat()).into_owned()
    }
    fn ask(&self, r: &Request) -> Option<Response> {
        let mut s = UnixStream::connect(self.0.join("run/marigold/keeper.sock")).ok()?;
        s.write_all(format!("{}\n", serde_json::to_string(r).unwrap()).as_bytes()).ok()?;
        let mut line = String::new();
        BufReader::new(s).read_line(&mut line).ok()?;
        serde_json::from_str(&line).ok()
    }
    fn keeper(&self) -> Child {
        let k = self.command(env!("CARGO_BIN_EXE_marigold-keeper")).stdout(Stdio::null()).stderr(Stdio::null()).spawn().unwrap();
        until("the keeper answers", || self.ask(&Request::List).is_some());
        k
    }
    fn noted(&self) -> Vec<String> {
        marigold_core::again::load(&self.0.join(".local/state/marigold/sessions.json")).into_iter().map(|l| l.name).collect()
    }
    fn start(&self, name: &str) {
        let r = self.ask(&Request::Create { name: name.into(), cwd: self.0.join("work").display().to_string(), argv: vec![], resume: None, cols: 80, rows: 24 }).unwrap();
        assert!(r.ok, "{r:?}");
    }
}

fn until(what: &str, mut f: impl FnMut() -> bool) {
    for _ in 0..150 {
        if f() {
            return;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    panic!("never: {what}");
}

fn executable(p: &Path, text: &str) {
    std::fs::write(p, text).unwrap();
    std::fs::set_permissions(p, std::fs::Permissions::from_mode(0o755)).unwrap();
}

#[test]
fn sessions_come_back_after_a_power_cut_and_after_a_restart() {
    let h = Home(std::env::temp_dir().join(format!("mg-again-{}", std::process::id())));
    for d in ["run", "bin", "work"] {
        std::fs::create_dir_all(h.0.join(d)).unwrap();
    }
    // `off` ends by itself, as after /exit. The others stay.
    executable(&h.0.join("bin/claude"), "#!/bin/sh\ncase \"$*\" in *off*) exit 0;; esac\nexec sleep 600\n");
    let mut k = h.keeper();
    ["one", "two", "off"].iter().for_each(|n| h.start(n));
    // Its conversation, as the hook says it.
    let slug = h.0.join("work").display().to_string().replace(|c: char| !c.is_ascii_alphanumeric(), "-");
    let talks = h.0.join(".claude/projects").join(slug);
    std::fs::create_dir_all(&talks).unwrap();
    std::fs::write(talks.join("c-one.jsonl"), "{}\n").unwrap();
    let pid = h.ask(&Request::Status { name: "one".into() }).unwrap().session.unwrap().pid.unwrap();
    std::fs::create_dir_all(h.0.join("run/marigold/status")).unwrap();
    std::fs::write(h.0.join("run/marigold/status/one.json"), format!(r#"{{"event":"Stop","ts":{},"session_id":"c-one","pids":[{pid}]}}"#, marigold_core::live::now_ms())).unwrap();
    until("noted with its conversation", || std::fs::read_to_string(h.0.join(".local/state/marigold/sessions.json")).is_ok_and(|t| t.contains("c-one") && t.contains("two")));

    // The power goes: nobody gets to say goodbye.
    k.kill().unwrap();
    k.wait().unwrap();
    let mut k = h.keeper();
    let r = h.ask(&Request::List).unwrap();
    assert!(r.sessions.is_empty());
    assert!(["one", "two"].iter().all(|n| r.left.iter().any(|l| l.name == *n)), "{:?}", r.left);
    // Another one started first takes nothing away.
    h.start("new");
    std::thread::sleep(Duration::from_secs(4));
    assert!(h.noted().contains(&"one".to_string()) && h.noted().contains(&"new".to_string()), "{:?}", h.noted());
    let said = h.ask(&Request::Restore).unwrap();
    assert_eq!(said.text, None);
    let r = h.ask(&Request::List).unwrap();
    assert!(r.left.is_empty());
    let one = r.sessions.iter().find(|s| s.name == "one").unwrap();
    assert_eq!(one.argv.join(" "), "claude --name one --resume c-one");
    let two = r.sessions.iter().find(|s| s.name == "two").unwrap();
    assert_eq!(two.argv.join(" "), "claude --name two", "two in this folder, so whose the newest conversation is can't be known");
    // One you stop is off the list.
    h.ask(&Request::Kill { name: "two".into() });
    until("two is off", || !h.noted().contains(&"two".to_string()));

    // The restart, from a terminal.
    let said = h.run(&["keeper", "restart", "--yes"]);
    k.wait().unwrap();
    assert!(said.contains("opened again"), "{said}");
    let r = h.ask(&Request::List).unwrap();
    let mut names: Vec<_> = r.sessions.iter().map(|s| s.name.as_str()).filter(|n| *n != "off").collect();
    names.sort();
    assert_eq!(names, ["new", "one"]);
    assert!(r.sessions.iter().any(|s| s.argv.join(" ") == "claude --name one --resume c-one"));

    // Stopped by hand: the next one has them too.
    let said = h.run(&["keeper", "stop"]);
    assert!(said.contains("marigold restore"), "{said}");
    let said = h.run(&["restore"]);
    assert!(said.contains("opened again"), "{said}");
    assert!(h.ask(&Request::List).unwrap().sessions.iter().any(|s| s.name == "one"));
}

/// Its log can be on a full disk. A program that ends then must not take the list of all sessions with it.
#[test]
fn a_full_disk_ends_no_keeper() {
    let home = Home(std::env::temp_dir().join(format!("marigold-full-{}", std::process::id())));
    std::fs::create_dir_all(home.0.join("bin")).unwrap();
    let full = std::fs::OpenOptions::new().write(true).open("/dev/full").unwrap();
    let mut keeper = home.command(env!("CARGO_BIN_EXE_marigold-keeper")).stderr(full).spawn().unwrap();
    let list = || home.ask(&Request::List);
    let end = std::time::Instant::now() + Duration::from_secs(5);
    while list().is_none() && std::time::Instant::now() < end { std::thread::sleep(Duration::from_millis(30)) }
    let made = home.ask(&Request::Create { name: "short".into(), cwd: "/tmp".into(), argv: vec!["sh".into(), "-c".into(), "exit 0".into()], resume: None, cols: 80, rows: 24 });
    assert!(made.is_some_and(|r| r.error.is_none()));
    std::thread::sleep(Duration::from_millis(800));
    assert_eq!(list().expect("it still answers").sessions.len(), 1);
    let _ = (keeper.kill(), keeper.wait());
}
