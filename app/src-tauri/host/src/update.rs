//! Marigold gets its own newest release. This does as little as it can, because a mistake in it can only be mended by hand:
//! ask GitHub which release is the newest, and if that is a higher one, run the installer everybody installs with.
//! The keeper and the sessions in it are left alone.
use anyhow::{Context, Result, bail};
use std::io::Write;
use std::process::Stdio;
use std::sync::Mutex;

/// What was installed since this window started.
static READY: Mutex<Option<String>> = Mutex::new(None);

/// Where the newest release is, from the page that leads to it: no account, nothing about this computer.
const LOOK: &str = "curl -fsS --max-time 30 -o /dev/null -w '%{redirect_url}' https://github.com/Lukefrost112/marigold/releases/latest";
/// The whole installer first, then run. One at a time; the lock isn't handed on, or a program it starts would keep it.
const GET: &str = r#"set -eu
d=$HOME/.local/state/marigold; mkdir -p "$d"
exec 9>"$d/update.lock"; flock -n 9 || { echo "another update is running" >&2; exit 1; }
s=$(curl -fsSL --max-time 60 "${1:-https://lukefrost112.github.io/marigold/install.sh}")
printf '%s\n' "$s" | MARIGOLD_HOOKS=keep timeout 900 sh 9>&-"#;

/// `https://github.com/…/releases/tag/v0.1.40` → `0.1.40`, if it is a higher version than `own`. Anything else is no update.
fn newer(url: &str, own: &str) -> Option<String> {
    let numbers = |v: &str| -> Option<Vec<u32>> {
        let n: Vec<u32> = v.split('.').map(|p| if p.bytes().all(|b| b.is_ascii_digit()) { p.parse().ok() } else { None }).collect::<Option<_>>()?;
        (n.len() == 3).then_some(n)
    };
    let v = url.trim().strip_prefix("https://github.com/")?.split_once("/releases/tag/v")?.1;
    (numbers(v)? > numbers(own)?).then(|| v.to_string())
}

fn run(script: &str) -> Result<String> {
    // Through its input: on the way through wsl.exe, quotes and lines would have to survive two command lines.
    let mut sh = marigold_core::paths::linux_command("sh").arg("-s").stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn()?;
    sh.stdin.take().context("no way in")?.write_all(script.as_bytes())?;
    let out = sh.wait_with_output()?;
    if !out.status.success() {
        let said = String::from_utf8_lossy(&out.stderr);
        bail!("{}", said.lines().rev().find(|l| !l.trim().is_empty()).unwrap_or("Linux isn't answering").trim());
    }
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

/// What is installed and waits for the window to open again (`own`: this window's version). With `get`: look for a newer release first, and install it.
pub fn update(own: &str, get: bool) -> Result<Option<String>> {
    if !get {
        // Not behind one that is being installed.
        return Ok(READY.try_lock().ok().and_then(|r| r.clone()));
    }
    let mut ready = READY.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(v) = newer(&run(LOOK)?, ready.as_deref().unwrap_or(own)) {
        run(GET)?;
        *ready = Some(v);
    }
    Ok(ready.clone())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_higher_release_is_an_update() {
        let at = |v: &str| format!("https://github.com/Lukefrost112/marigold/releases/tag/{v}");
        assert_eq!(newer(&at("v0.1.38"), "0.1.37").as_deref(), Some("0.1.38"));
        assert_eq!(newer(&at("v0.1.100\n"), "0.1.37").as_deref(), Some("0.1.100"));
        assert_eq!(newer(&at("v1.0.0"), "0.9.9").as_deref(), Some("1.0.0"));
        for v in ["v0.1.37", "v0.1.36", "v0.0.99", "0.1.38", "v0.1", "v0.1.38-beta", "v0.1.+38", "v0.1.38/x", "v0.1.", "v"] {
            assert_eq!(newer(&at(v), "0.1.37"), None, "{v}");
        }
        for u in ["", "https://github.com/login", "https://example.com/a/b/releases/tag/v9.9.9", "http://github.com/a/b/releases/tag/v9.9.9"] {
            assert_eq!(newer(u, "0.1.37"), None, "{u}");
        }
    }

    /// With an installer of its own (`file://`), in a home of its own: it runs whole, once, and a failure is said.
    #[test]
    #[cfg(unix)]
    fn the_installer_is_run_whole_or_not_at_all() {
        let home = std::env::temp_dir().join(format!("marigold-update-{}", std::process::id()));
        std::fs::create_dir_all(&home).unwrap();
        let get = |text: Option<&str>| {
            let f = home.join("install.sh");
            let _ = std::fs::remove_file(&f);
            if let Some(t) = text { std::fs::write(&f, t).unwrap(); }
            let mut sh = std::process::Command::new("sh").args(["-s", &format!("file://{}", f.display())]).env("HOME", &home).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap();
            sh.stdin.take().unwrap().write_all(GET.as_bytes()).unwrap();
            sh.wait_with_output().unwrap()
        };
        let ok = get(Some("echo \"hooks $MARIGOLD_HOOKS\"; [ -e /proc/self/fd/9 ] && echo lock handed on; exit 0"));
        assert!(ok.status.success());
        assert_eq!(String::from_utf8_lossy(&ok.stdout), "hooks keep\n");
        assert!(!get(Some("exit 3")).status.success());
        assert!(!get(None).status.success(), "nothing came: nothing is run");
        std::fs::remove_dir_all(&home).unwrap();
    }
}
