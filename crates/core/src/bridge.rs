//! Relays that let a window outside Linux (Marigold on Windows) reach the keeper.
//!
//! A native Windows window can't open the keeper's Unix socket, but it can start
//! `wsl.exe -d DISTRO -- marigold <relay>` and talk over that process's stdin/stdout:
//!
//! - `marigold bridge`: one long-lived process for short requests. Each line on stdin
//!   is one request (`{"cmd":"list"}`); it opens a fresh keeper connection, sends
//!   the line, and prints the keeper's one-line answer. Requests are answered in
//!   order. While it runs it also keeps the WSL distro (and so the sessions) alive.
//! - `marigold pipe`: one process per attached terminal. Copies bytes both ways
//!   between stdio and one keeper connection, so the attach handshake and the
//!   binary frames pass through unchanged.
//!
//! Both start the keeper if it isn't running.

use anyhow::Result;
use std::io::{BufRead, BufReader, Read, Write};

/// Answer request lines from `input` one by one. `connect` opens a new keeper
/// connection (a `(reader, writer)` pair) for each line.
pub fn serve_lines<C, R, W>(input: impl BufRead, mut output: impl Write, mut connect: C) -> Result<()>
where
    C: FnMut() -> Result<(R, W)>,
    R: Read,
    W: Write,
{
    for line in input.lines() {
        let line = line?;
        if line.trim().is_empty() {
            continue;
        }
        let answer = match ask(&line, &mut connect) {
            Ok(a) if !a.trim().is_empty() => a.trim_end().to_string(),
            Ok(_) => error_line("keeper closed the connection"),
            Err(e) => error_line(&format!("{e:#}")),
        };
        output.write_all(answer.as_bytes())?;
        output.write_all(b"\n")?;
        output.flush()?;
    }
    Ok(())
}

fn ask<C, R, W>(line: &str, connect: &mut C) -> Result<String>
where
    C: FnMut() -> Result<(R, W)>,
    R: Read,
    W: Write,
{
    let (reader, mut writer) = connect()?;
    writer.write_all(line.as_bytes())?;
    writer.write_all(b"\n")?;
    writer.flush()?;
    let mut answer = String::new();
    BufReader::new(reader).read_line(&mut answer)?;
    Ok(answer)
}

/// A keeper-style error answer, so the window shows the reason instead of hanging.
fn error_line(msg: &str) -> String {
    serde_json::json!({ "ok": false, "error": format!("bridge: {msg}") }).to_string()
}

/// `marigold bridge`
pub fn run_bridge() -> Result<()> {
    let stdin = std::io::stdin();
    serve_lines(stdin.lock(), std::io::stdout(), || {
        let s = crate::client::connect()?;
        Ok((s.try_clone()?, s))
    })
}

/// `marigold pipe`: stdin -> keeper on a second thread, keeper -> stdout here. Ends
/// when the keeper closes the connection (detach, session exit) or stdin closes.
pub fn run_pipe() -> Result<()> {
    let sock = crate::client::connect()?;
    let mut to_keeper = sock.try_clone()?;
    std::thread::spawn(move || {
        let _ = std::io::copy(&mut std::io::stdin().lock(), &mut to_keeper);
        let _ = to_keeper.shutdown(std::net::Shutdown::Write);
    });
    copy_flushing(sock, std::io::stdout())?;
    Ok(())
}

/// Like `io::copy`, but flushes after every read so terminal output isn't held back.
fn copy_flushing(mut from: impl Read, mut to: impl Write) -> std::io::Result<()> {
    let mut buf = [0u8; 16 * 1024];
    loop {
        let n = match from.read(&mut buf) {
            Ok(0) => return Ok(()),
            Ok(n) => n,
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(e) => return Err(e),
        };
        to.write_all(&buf[..n])?;
        to.flush()?;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;
    use std::os::unix::net::{UnixListener, UnixStream};

    /// A fake keeper on a temp socket: answers each connection's one line with `reply(line)`.
    struct TempDir(std::path::PathBuf);
    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn fake_keeper(reply: fn(&str) -> String) -> (std::path::PathBuf, TempDir) {
        use std::sync::atomic::{AtomicU32, Ordering};
        static N: AtomicU32 = AtomicU32::new(0);
        let dir = std::env::temp_dir().join(format!("marigold-bridge-test-{}-{}", std::process::id(), N.fetch_add(1, Ordering::Relaxed)));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("k.sock");
        let dir = TempDir(dir);
        let l = UnixListener::bind(&path).unwrap();
        std::thread::spawn(move || {
            for s in l.incoming() {
                let s = s.unwrap();
                let mut line = String::new();
                BufReader::new(s.try_clone().unwrap()).read_line(&mut line).unwrap();
                let mut w = s;
                let _ = w.write_all(format!("{}\n", reply(line.trim())).as_bytes());
            }
        });
        (path, dir)
    }

    #[test]
    fn each_line_gets_its_answer_in_order() {
        let (path, _d) = fake_keeper(|l| format!("{{\"ok\":true,\"echo\":{l}}}"));
        let mut out = Vec::new();
        serve_lines(Cursor::new("{\"cmd\":\"list\"}\n\n{\"cmd\":\"kill\"}\n"), &mut out, || {
            let s = UnixStream::connect(&path)?;
            Ok((s.try_clone()?, s))
        })
        .unwrap();
        let out = String::from_utf8(out).unwrap();
        let lines: Vec<&str> = out.lines().collect();
        assert_eq!(lines.len(), 2, "blank lines are skipped: {out}");
        assert!(lines[0].contains("\"list\"") && lines[1].contains("\"kill\""), "{out}");
    }

    #[test]
    fn a_missing_keeper_becomes_an_error_answer_not_a_hang() {
        let mut out = Vec::new();
        serve_lines(Cursor::new("{\"cmd\":\"list\"}\n"), &mut out, || -> Result<(UnixStream, UnixStream)> {
            anyhow::bail!("marigold-keeper is not running")
        })
        .unwrap();
        let v: serde_json::Value = serde_json::from_slice(&out).unwrap();
        assert_eq!(v["ok"], false);
        assert!(v["error"].as_str().unwrap().contains("not running"));
    }

    #[test]
    fn a_keeper_that_hangs_up_without_answering_is_reported() {
        let (path, _d) = fake_keeper(|_| String::new());
        let mut out = Vec::new();
        serve_lines(Cursor::new("{\"cmd\":\"list\"}\n"), &mut out, || {
            let s = UnixStream::connect(&path)?;
            Ok((s.try_clone()?, s))
        })
        .unwrap();
        assert!(String::from_utf8(out).unwrap().contains("keeper closed the connection"));
    }

    #[test]
    fn pipe_copy_passes_binary_frames_untouched() {
        let frames: Vec<u8> = (0..=255u8).cycle().take(40_000).collect();
        let mut out = Vec::new();
        copy_flushing(Cursor::new(frames.clone()), &mut out).unwrap();
        assert_eq!(out, frames);
    }
}
