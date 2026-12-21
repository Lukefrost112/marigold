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
