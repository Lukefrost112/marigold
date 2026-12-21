//! Stopping a keeper removes its own socket and nothing else (21 Dec 2026: a
//! test keeper's stop deleted the real keeper's socket, so nothing could reach
//! the real sessions any more).

use std::path::Path;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

fn wait_for(what: &str, mut cond: impl FnMut() -> bool) {
    let deadline = Instant::now() + Duration::from_secs(5);
    while !cond() {
        assert!(Instant::now() < deadline, "timed out waiting for {what}");
        std::thread::sleep(Duration::from_millis(20));
    }
}

#[test]
fn stop_removes_only_the_keepers_own_socket() {
    let dir = std::env::temp_dir().join(format!("marigold-shutdown-{}", std::process::id()));
    let own = dir.join("own.sock");
    // What paths::socket_path() gives a keeper without MARIGOLD_SOCKET: here a stand-in
    // file for the real keeper's socket.
    let default = dir.join("run/marigold/keeper.sock");
    std::fs::create_dir_all(default.parent().unwrap()).unwrap();
    std::fs::write(&default, b"the real keeper's socket").unwrap();

    let mut child = Command::new(env!("CARGO_BIN_EXE_marigold-keeper"))
        .arg("--socket")
        .arg(&own)
        .env("MARIGOLD_SLICE", "marigoldtest.slice")
        .env_remove("MARIGOLD_SOCKET") // the way `marigold` starts it
        .env("XDG_RUNTIME_DIR", dir.join("run"))
        .env("XDG_STATE_HOME", dir.join("state"))
        .env("MARIGOLD_STATUS_DIR", dir.join("status"))
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    wait_for("the keeper's socket", || Path::new(&own).exists());

    // SAFETY: this test binary has one test; nothing else reads the variable.
    unsafe { std::env::set_var("MARIGOLD_SOCKET", &own) };
    marigold_core::client::request(&marigold_core::proto::Request::Shutdown).unwrap();
    wait_for("the keeper to exit", || child.try_wait().unwrap().is_some());

    assert!(!own.exists(), "the keeper's own socket is removed");
    assert!(default.exists(), "another keeper's socket is left alone");
    let _ = std::fs::remove_dir_all(&dir);
}
