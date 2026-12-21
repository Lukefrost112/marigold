//! The sessions share a limit on memory, so that one hungry command can't take all of Linux down.
//!
//! In WSL everything that was started from Windows is in one group, `init.scope`, and when the kernel has to kill something in
//! there for want of memory, systemd stops the whole group: every session, the keeper, and WSL with them. So each session is
//! started by `systemd-run` in a scope of its own, all under `marigold.slice`, which may use most of the memory but not all.
//! When it is full, the kernel ends the biggest command in it, and the rest goes on.
//!
//! Your own limit counts: `systemctl --user set-property marigold.slice MemoryMax=8G`. Where there is no systemd for the user,
//! the sessions are started as they are.

use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

/// Tests have one of their own (`MARIGOLD_SLICE`), so that nothing they do is felt by the sessions that run.
fn slice() -> String {
    std::env::var("MARIGOLD_SLICE").unwrap_or_else(|_| "marigold.slice".into())
}

/// What goes before a session's program, or nothing where that doesn't work.
pub fn before() -> Vec<String> {
    let Some(run) = crate::paths::find_program("systemd-run") else { return Vec::new() };
    set();
    // Older ones don't know the switch (before 254) or the policy for a scope (before 253: they don't stop one for this).
    // It is tried with words that systemd would like to fill in: a session's own must arrive as they are.
    let (as_is, go_on) = ("--expand-environment=no", "--property=OOMPolicy=continue");
    [&[as_is, go_on][..], &[go_on], &[]]
        .into_iter()
        .map(|more| words(&run, more))
        .find(|w| quick(Command::new(&w[0]).args(&w[1..]).args(["echo", "$$ ${HOME} %n"])).as_deref() == Some("$$ ${HOME} %n\n"))
        .unwrap_or_default()
}

fn words(run: &std::path::Path, more: &[&str]) -> Vec<String> {
    let slice = format!("--slice={}", slice());
    let mut w = vec![run.to_string_lossy().into_owned()];
    w.extend(["--user", "--scope", "--quiet", "--collect", &slice].into_iter().chain(more.iter().copied()).chain(["--"]).map(String::from));
    w
}

/// The limit until the next restart, unless one is there already.
fn set() {
    let Some(ctl) = crate::paths::find_program("systemctl") else { return };
    let slice = &slice();
    let has = quick(Command::new(&ctl).args(["--user", "show", "--value", "-p", "MemoryMax", slice]));
    if has.as_deref().map(str::trim) != Some("infinity") {
        return;
    }
    if let Some((memory, swap)) = std::fs::read_to_string("/proc/meminfo").ok().and_then(|m| shares(&m)) {
        quick(Command::new(&ctl).args(["--user", "set-property", "--runtime", slice]).arg(format!("MemoryMax={memory}")).arg(format!("MemorySwapMax={swap}")));
    }
}

/// Four fifths of the memory and half of the swap, in bytes. Less swap also means that it is over sooner: before it kills
/// anything, Linux moves memory to the disk, and nothing answers while it does.
fn shares(meminfo: &str) -> Option<(u64, u64)> {
    let kb = |name: &str| meminfo.lines().find_map(|l| l.strip_prefix(name)?.split_whitespace().next()?.parse::<u64>().ok());
    Some((kb("MemTotal:")? * 1024 / 5 * 4, kb("SwapTotal:")? * 1024 / 2))
}

/// What it said, if it went well within three seconds: a systemd that hangs must not hold a session up.
fn quick(cmd: &mut Command) -> Option<String> {
    let mut child = cmd.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().ok()?;
    let until = Instant::now() + Duration::from_secs(3);
    loop {
        match child.try_wait() {
            Ok(Some(how)) => return how.success().then(|| child.stdout.take().and_then(|o| std::io::read_to_string(o).ok()).unwrap_or_default()),
            Ok(None) if Instant::now() < until => std::thread::sleep(Duration::from_millis(5)),
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return None;
            }
        }
    }
}

/// The program and what goes with it, inside the limit.
pub fn inside(program: PathBuf, args: &[String]) -> (PathBuf, Vec<String>) {
    let mut words = before().into_iter();
    match words.next() {
        Some(run) => (run.into(), words.chain([program.to_string_lossy().into_owned()]).chain(args.iter().cloned()).collect()),
        None => (program, args.to_vec()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn most_of_the_memory_and_half_of_the_swap() {
        assert_eq!(shares("MemTotal:       1000 kB\nMemFree: 5 kB\nSwapTotal:      500 kB\n"), Some((819_200, 256_000)));
        assert_eq!(shares("nothing"), None);
    }

    #[test]
    fn what_hangs_is_let_go() {
        assert_eq!(quick(Command::new("echo").arg("yes")).as_deref(), Some("yes\n"));
        assert_eq!(quick(&mut Command::new("false")), None);
        let from = Instant::now();
        assert_eq!(quick(Command::new("sleep").arg("20")), None);
        assert!(from.elapsed() < Duration::from_secs(6));
    }
}
