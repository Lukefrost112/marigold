//! `marigold hook` as Claude Code runs it: the real binary, JSON on stdin.
//! Every test writes into its own temp status dir (MARIGOLD_STATUS_DIR), never the real one.

use marigold_core::live::HookRecord;
use std::io::Write;
use std::path::PathBuf;
use std::process::{Command, Output, Stdio};
use std::time::{Duration, Instant};

fn tmp(tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("marigold-hook-test-{}-{tag}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    d
}

fn run(session: Option<&str>, dir: &PathBuf, stdin: &str) -> (Output, Duration) {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_marigold"));
    cmd.arg("hook").env("MARIGOLD_STATUS_DIR", dir).env_remove("MARIGOLD_SESSION").env_remove(marigold_core::before::SESSION);
    if let Some(s) = session {
        cmd.env("MARIGOLD_SESSION", s);
    }
    let t = Instant::now();
    let mut child = cmd.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap();
    // Like Claude Code: write and close. A hook that exits early may close the pipe first.
    let _ = child.stdin.take().unwrap().write_all(stdin.as_bytes());
    let out = child.wait_with_output().unwrap();
    (out, t.elapsed())
}

#[test]
fn outside_a_session_it_is_a_silent_no_op() {
    let dir = tmp("noop");
    let (out, took) = run(None, &dir, r#"{"hook_event_name":"UserPromptSubmit","prompt":"hi"}"#);
    assert!(out.status.success());
    assert!(out.stdout.is_empty(), "stdout must stay empty");
    assert!(out.stderr.is_empty());
    assert!(!dir.exists(), "nothing written");
    eprintln!("no-op hook took {took:?}");
}

#[test]
fn writes_the_status_file_silently() {
    let dir = tmp("write");
    let input = r#"{"session_id":"s1","hook_event_name":"PreToolUse","tool_name":"Bash",
        "tool_input":{"command":"cargo test","description":"Run the tests"},"cwd":"/tmp"}"#;
    let (out, took) = run(Some("beam"), &dir, input);
    assert!(out.status.success());
    assert!(out.stdout.is_empty(), "stdout must stay empty");
    let rec: HookRecord = serde_json::from_slice(&std::fs::read(dir.join("beam.json")).unwrap()).unwrap();
    assert_eq!(rec.event, "PreToolUse");
    assert_eq!(rec.tool.as_deref(), Some("Bash"));
    assert_eq!(rec.detail, "Run the tests");
    assert!(rec.pids.contains(&std::process::id()), "our pid is an ancestor of the hook: {:?}", rec.pids);
    // No temp files left behind (the per-session lock file stays, by design).
    let names: Vec<_> = std::fs::read_dir(&dir).unwrap().flatten().map(|e| e.file_name()).filter(|n| !n.to_string_lossy().ends_with(".lock")).collect();
    assert_eq!(names.len(), 1, "{names:?}");
    eprintln!("writing hook took {took:?}");

    // Stop with the last reply.
    let (out, _) = run(Some("beam"), &dir, r#"{"hook_event_name":"Stop","last_assistant_message":"All 12 tests pass.\n\nDetails"}"#);
    assert!(out.stdout.is_empty());
    let rec: HookRecord = serde_json::from_slice(&std::fs::read(dir.join("beam.json")).unwrap()).unwrap();
    assert_eq!((rec.event.as_str(), rec.reply.as_deref()), ("Stop", Some("All 12 tests pass.")));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn bad_input_and_bad_names_still_exit_zero() {
    let dir = tmp("bad");
    for (session, input) in [(Some("beam"), "not json"), (Some("beam"), ""), (Some("../evil"), r#"{"hook_event_name":"Stop"}"#)] {
        let (out, _) = run(session, &dir, input);
        assert!(out.status.success());
        assert!(out.stdout.is_empty());
    }
    assert!(!dir.exists(), "nothing written for bad input or an unsafe name");
}

#[test]
fn hook_is_fast() {
    // The release binary is what Claude runs; the debug one is slower, so this
    // only guards against something silly (a network call, a big scan).
    let dir = tmp("fast");
    let mut best = Duration::MAX;
    for _ in 0..5 {
        let (_, took) = run(Some("fast"), &dir, r#"{"hook_event_name":"PostToolUse","tool_name":"Read","tool_input":{"file_path":"/a/b.rs"}}"#);
        best = best.min(took);
    }
    eprintln!("best hook run: {best:?}");
    assert!(best < Duration::from_millis(100), "hook took {best:?}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_session_says_what_it_is_doing() {
    let dir = tmp("doing");
    let exe = env!("CARGO_BIN_EXE_marigold");
    let said = |out: Output| String::from_utf8(out.stdout).unwrap();
    let doing = || serde_json::from_slice::<HookRecord>(&std::fs::read(dir.join("beam.json")).unwrap()).unwrap().doing;
    let set = |text: &str| Command::new(exe).args(["doing", text]).env("MARIGOLD_STATUS_DIR", &dir).env("MARIGOLD_SESSION", "beam").output().unwrap();
    assert!(!set("Too early").status.success(), "no conversation yet");
    let prompt = r#"{"session_id":"s1","hook_event_name":"UserPromptSubmit","prompt":"fix the login page"}"#;
    assert!(said(run(Some("beam"), &dir, prompt).0).contains(" doing "), "a prompt asks for it");
    // Claude Code asks before it runs that command, and gets a yes for exactly it.
    let ask = |command: String| said(run(Some("beam"), &dir, &serde_json::json!({"session_id":"s1","hook_event_name":"PreToolUse","tool_name":"Bash","tool_input":{"command":command}}).to_string()).0);
    assert!(ask(format!("{exe} doing \"Fixing the login page\"")).contains("\"allow\""));
    assert_eq!(ask(format!("{exe} doing \"x\"; ls")), "");
    assert!(set("Fixing the login page.").status.success());
    assert_eq!(doing().as_deref(), Some("Fixing the login page"));
    // It stays through the turn, is named in the next prompt, and goes with the conversation.
    run(Some("beam"), &dir, r#"{"session_id":"s1","hook_event_name":"Stop"}"#);
    assert_eq!(doing().as_deref(), Some("Fixing the login page"));
    assert!(said(run(Some("beam"), &dir, prompt).0).contains("Fixing the login page"));
    run(Some("beam"), &dir, r#"{"session_id":"s2","hook_event_name":"SessionStart","source":"clear"}"#);
    assert_eq!(doing(), None);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_subagent_that_goes_on_keeps_its_name() {
    let dir = tmp("name");
    std::fs::create_dir_all(dir.join("p/s1/subagents")).unwrap();
    std::fs::write(dir.join("p/s1/subagents/agent-a1.meta.json"), r#"{"agentType":"general-purpose","description":"Check the plot"}"#).unwrap();
    let hook = serde_json::json!({"session_id":"s1","transcript_path":dir.join("p/s1.jsonl"),"hook_event_name":"SubagentStart","agent_id":"a1","agent_type":"general-purpose"});
    run(Some("beam"), &dir, &hook.to_string());
    let rec: HookRecord = serde_json::from_slice(&std::fs::read(dir.join("beam.json")).unwrap()).unwrap();
    assert_eq!(rec.agents[0].desc, "Check the plot");
    let _ = std::fs::remove_dir_all(&dir);
}

/// /clear in a private session: that the new conversation is private too has to be said before the hook knows it as the one it is in.
/// Its hook is held at exactly that place and ended, or can't write; the next hook says it.
#[test]
fn a_hook_that_is_ended_leaves_a_private_one_private() {
    for ended in [true, false] {
        let t = std::env::temp_dir().join(format!("marigold-untold-{}-{ended}", std::process::id()));
        let (status, remote) = (t.join("status"), t.join("config/marigold/remote"));
        std::fs::create_dir_all(&status).unwrap();
        std::fs::create_dir_all(&remote).unwrap();
        let shares = remote.join("shares.json");
        std::fs::write(&shares, r#"{"private":["hid"],"talks":{"old":"hid"}}"#).unwrap();
        let hook = |event: &str, id: &str| {
            let mut c = Command::new(env!("CARGO_BIN_EXE_marigold"));
            c.arg("hook").env("MARIGOLD_STATUS_DIR", &status).env("MARIGOLD_SESSION", "hid").env_remove(marigold_core::before::SESSION).env("XDG_CONFIG_HOME", t.join("config")).env("HOME", &t);
            let mut c = c.stdin(Stdio::piped()).stdout(Stdio::null()).stderr(Stdio::null()).spawn().unwrap();
            c.stdin.take().unwrap().write_all(format!(r#"{{"hook_event_name":"{event}","session_id":"{id}","prompt":"x"}}"#).as_bytes()).unwrap();
            c
        };
        let told = || serde_json::from_slice::<serde_json::Value>(&std::fs::read(&shares).unwrap()).unwrap()["talks"]["new"] == "hid";
        assert!(hook("SessionStart", "old").wait().unwrap().success());
        if ended {
            let lock = std::fs::File::create(remote.join("edit.lock")).unwrap();
            lock.lock().unwrap();
            let mut c = hook("SessionStart", "new");
            std::thread::sleep(std::time::Duration::from_millis(700));
            assert!(c.try_wait().unwrap().is_none(), "it waits at that place");
            c.kill().unwrap();
            c.wait().unwrap();
        } else {
            std::fs::create_dir(remote.join("shares.part")).unwrap();
            assert!(hook("SessionStart", "new").wait().unwrap().success());
            std::fs::remove_dir(remote.join("shares.part")).unwrap();
        }
        assert!(!told());
        assert!(hook("UserPromptSubmit", "new").wait().unwrap().success());
        assert!(told(), "ended: {ended}: {}", std::fs::read_to_string(&shares).unwrap());
        std::fs::remove_dir_all(&t).unwrap();
    }
}
