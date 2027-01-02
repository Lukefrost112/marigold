//! Where things live on disk.

use std::path::PathBuf;

/// Folder for the socket: `$XDG_RUNTIME_DIR/marigold` (a tmpfs that is private to the user).
/// On Windows: the same folder inside WSL, read through `\\wsl.localhost`.
#[cfg(unix)]
pub fn runtime_dir() -> PathBuf {
    crate::before::runtime(&runtime_base())
}

/// Codex starts the programs of its tools without `XDG_RUNTIME_DIR`. Where that is missing and a keeper listens at the usual place, it is that one.
#[cfg(unix)]
fn runtime_base() -> PathBuf {
    let uid = unsafe { libc::getuid() };
    runtime_from(std::env::var_os("XDG_RUNTIME_DIR").map(PathBuf::from), format!("/run/user/{uid}").into(), format!("/tmp/marigold-{uid}").into())
}

#[cfg(unix)]
fn runtime_from(said: Option<PathBuf>, usual: PathBuf, without: PathBuf) -> PathBuf {
    said.unwrap_or_else(|| if crate::before::runtime(&usual).join("keeper.sock").exists() { usual } else { without })
}
#[cfg(not(unix))]
pub fn runtime_dir() -> PathBuf {
    let noted = std::env::var("MARIGOLD_WSL_UID").map(|uid| format!("/run/user/{uid}/marigold")).unwrap_or_else(|_| place().runtime);
    crate::before::folder(&local(crate::before::noted_runtime(&noted)))
}

// ---------------------------------------------------------------------------
// Linux paths vs the paths this process can open. On Linux they are the same.
// On Windows (Marigold's native window) the files live inside WSL: `/home/ana/x`
// is opened as `\\wsl.localhost\Debian\home\ana\x`, but anything sent
// to the keeper (a session's folder) stays a Linux path.
// ---------------------------------------------------------------------------

/// Where Linux is, as Windows needs to know it.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Place {
    pub distro: String,
    pub home: String,
    /// The folder of the keeper's socket and the live status files.
    pub runtime: String,
}

/// What a line of `marigold where` (or of place.json) says. None: it is something else, like an error of WSL.
pub fn read_place(json: &str) -> Option<Place> {
    let p: Place = serde_json::from_str(json.trim()).ok()?;
    (!p.distro.is_empty() && p.home.starts_with('/') && p.runtime.starts_with('/')).then_some(p)
}

/// The one Marigold works with: `place.json` next to the program (the installer writes it), else the default distro,
/// asked. Kept once known; an answer that didn't come is asked for again after a few seconds.
#[cfg(not(unix))]
pub fn place() -> Place {
    use std::sync::Mutex;
    use std::time::{Duration, Instant};
    static KNOWN: Mutex<(Option<Place>, Option<Instant>)> = Mutex::new((None, None));
    let mut known = KNOWN.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(p) = &known.0 {
        return p.clone();
    }
    if known.1.is_none_or(|t| t.elapsed() > Duration::from_secs(5)) {
        let written = std::env::current_exe().ok().and_then(|e| std::fs::read_to_string(e.with_file_name("place.json")).ok());
        known.0 = written.as_deref().and_then(read_place).or_else(|| ask_wsl(std::env::var("MARIGOLD_WSL_DISTRO").ok().as_deref()));
        known.1 = Some(Instant::now());
        if let Some(p) = &known.0 {
            return p.clone();
        }
    }
    Place { distro: "Linux".into(), home: format!("/home/{}", std::env::var("USERNAME").unwrap_or_default().to_lowercase()), runtime: "/run/user/1000/marigold".into() }
}

/// Ask the distro (None: the default one) for its name, its home folder and its runtime folder. None: it has no answer.
#[cfg(not(unix))]
pub fn ask_wsl(distro: Option<&str>) -> Option<Place> {
    use std::os::windows::process::CommandExt;
    let mut c = std::process::Command::new("wsl.exe");
    if let Some(d) = distro {
        c.args(["-d", d]);
    }
    c.args(["--exec", "sh", "-c", r#"printf '{"distro":"%s","home":"%s","runtime":"%s/marigold"}\n' "$WSL_DISTRO_NAME" "$HOME" "${XDG_RUNTIME_DIR:-/tmp/marigold-$(id -u)}""#]);
    let out = c.creation_flags(0x0800_0000).stdin(std::process::Stdio::null()).output().ok()?;
    read_place(&String::from_utf8_lossy(&out.stdout))
}

/// The WSL distro Marigold talks to (`MARIGOLD_WSL_DISTRO` overrides it).
#[cfg(not(unix))]
pub fn wsl_distro() -> String {
    std::env::var("MARIGOLD_WSL_DISTRO").unwrap_or_else(|_| place().distro)
}

/// The home folder as Linux (and the keeper) sees it, e.g. `/home/ana` (`MARIGOLD_LINUX_HOME` overrides it).
pub fn linux_home() -> String {
    #[cfg(unix)]
    {
        std::env::var("HOME").unwrap_or_else(|_| "/".into())
    }
    #[cfg(not(unix))]
    {
        std::env::var("MARIGOLD_LINUX_HOME").unwrap_or_else(|_| place().home)
    }
}

/// A Linux path as this process can open it (identity on Linux).
pub fn local(linux_path: &str) -> PathBuf {
    #[cfg(unix)]
    {
        PathBuf::from(linux_path)
    }
    #[cfg(not(unix))]
    {
        local_on_windows(&wsl_distro(), linux_path)
    }
}

/// `\\wsl.localhost\<distro>` + the path with backslashes (pure, so it is testable on Linux). A Windows drive goes by its letter: Windows
/// may not look into /mnt/c through WSL.
pub fn local_on_windows(distro: &str, linux_path: &str) -> PathBuf {
    if let Some(rest) = linux_path.strip_prefix("/mnt/")
        && let (Some(drive @ 'a'..='z'), true) = (rest.chars().next(), rest.len() == 1 || rest.as_bytes().get(1) == Some(&b'/'))
    {
        return PathBuf::from(format!("{}:\\{}", drive.to_ascii_uppercase(), rest.get(2..).unwrap_or("").replace('/', "\\")));
    }
    PathBuf::from(format!("\\\\wsl.localhost\\{distro}{}", linux_path.replace('/', "\\")))
}

/// The home folder as this process can open it.
pub fn home() -> PathBuf {
    local(&linux_home())
}

/// A command that runs a Linux program: itself on Linux, through
/// `wsl.exe -d <distro> --exec` (no login shell, no console window) on Windows.
pub fn linux_command(program: &str) -> std::process::Command {
    #[cfg(unix)]
    {
        std::process::Command::new(program)
    }
    #[cfg(not(unix))]
    {
        use std::os::windows::process::CommandExt;
        let mut c = std::process::Command::new("wsl.exe");
        // --exec, not --: with `--` WSL hands the line to the login shell,
        // which re-parses it and breaks on sh syntax like ${d#/proc/} when that isn't sh.
        c.args(["-d", &wsl_distro(), "--exec", program]).creation_flags(0x0800_0000);
        c
    }
}

/// The keeper's socket. `MARIGOLD_SOCKET` overrides it (tests use this).
pub fn socket_path() -> PathBuf {
    match std::env::var_os("MARIGOLD_SOCKET") {
        Some(p) => PathBuf::from(p),
        None => runtime_dir().join("keeper.sock"),
    }
}

/// Log file used when the keeper is started automatically by `marigold`.
pub fn log_path() -> PathBuf {
    crate::before::folder(&state_base()).join("keeper.log")
}

fn config_base() -> PathBuf {
    std::env::var_os("XDG_CONFIG_HOME").map(PathBuf::from).unwrap_or_else(|| home().join(".config"))
}

fn state_base() -> PathBuf {
    std::env::var_os("XDG_STATE_HOME").map(PathBuf::from).unwrap_or_else(|| home().join(".local/state"))
}

/// `~/.config/marigold`: how the sessions are arranged, `pace`, `feed`.
pub fn config_dir() -> PathBuf {
    crate::before::folder(&config_base())
}

/// Where Marigold has a folder of its own that stays.
pub fn bases() -> [PathBuf; 2] {
    [config_base(), state_base()]
}

/// Where a keeper listens that isn't told otherwise, whatever runs from before.
#[cfg(unix)]
pub fn own_socket() -> PathBuf {
    runtime_base().join("marigold/keeper.sock")
}

/// Find a program the way a login shell would, also looking in `~/.local/bin` and
/// `~/.cargo/bin` (systemd user services often start with a short PATH, and
/// `claude` lives in `~/.local/bin`).
pub fn find_program(name: &str) -> Option<PathBuf> {
    if name.contains('/') {
        return Some(PathBuf::from(name));
    }
    let mut dirs: Vec<PathBuf> = std::env::var_os("PATH")
        .map(|p| std::env::split_paths(&p).collect())
        .unwrap_or_default();
    if let Some(home) = std::env::var_os("HOME") {
        let home = PathBuf::from(home);
        dirs.push(home.join(".local/bin"));
        dirs.push(home.join(".cargo/bin"));
    }
    dirs.push("/usr/local/bin".into());
    dirs.push("/usr/bin".into());
    dirs.into_iter().map(|d| d.join(name)).find(|p| is_executable(p))
}

/// The PATH your own shell sets up when you open a terminal. Programs that nvm, mise and the like put there are not in the
/// PATH of what Windows starts. Asked once; None: the shell didn't say within 5 seconds.
#[cfg(unix)]
pub fn login_path() -> Option<&'static str> {
    use std::io::Read;
    static PATH: std::sync::OnceLock<Option<String>> = std::sync::OnceLock::new();
    PATH.get_or_init(|| {
        let shell = std::env::var("SHELL").ok().filter(|s| !s.is_empty()).unwrap_or_else(|| "/bin/sh".into());
        let mut child = std::process::Command::new(shell)
            .args(["-l", "-i", "-c", r#"printf '<<%s>>' "$PATH""#])
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::null())
            .spawn()
            .ok()?;
        let mut out = child.stdout.take()?;
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let mut s = String::new();
            let _ = out.read_to_string(&mut s);
            let _ = tx.send(s);
        });
        let said = rx.recv_timeout(std::time::Duration::from_secs(5)).ok();
        let _ = child.kill();
        let _ = child.wait();
        // A greeting may stand around it.
        said?.rsplit_once("<<")?.1.split_once(">>").map(|(p, _)| p.to_string()).filter(|p| !p.is_empty())
    })
    .as_deref()
}

/// [`find_program`], and else where [`login_path`] has it. The second part: that PATH, which the program needs too.
#[cfg(unix)]
pub fn find_program_as_you(name: &str) -> Option<(PathBuf, Option<&'static str>)> {
    if let Some(p) = find_program(name) {
        return Some((p, None));
    }
    let path = login_path()?;
    std::env::split_paths(path).map(|d| d.join(name)).find(|p| is_executable(p)).map(|p| (p, Some(path)))
}

#[cfg(not(unix))]
fn is_executable(p: &std::path::Path) -> bool {
    p.is_file()
}

#[cfg(unix)]
fn is_executable(p: &std::path::Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    std::fs::metadata(p).map(|m| m.is_file() && m.permissions().mode() & 0o111 != 0).unwrap_or(false)
}

/// A sibling binary of the running executable (e.g. `marigold-keeper` next to `marigold`),
/// falling back to PATH.
pub fn sibling_binary(name: &str) -> Option<PathBuf> {
    if let Ok(exe) = std::env::current_exe() {
        // `cargo test` puts test binaries in target/debug/deps; look one level up too.
        for dir in exe.ancestors().skip(1).take(2) {
            let p = dir.join(name);
            if is_executable(&p) {
                return Some(p);
            }
        }
    }
    find_program(name)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(unix)]
    #[test]
    fn without_the_runtime_folder_it_finds_the_keeper_that_listens() {
        let d = std::env::temp_dir().join(format!("marigold-runtime-{}", std::process::id()));
        let (usual, without) = (d.join("run"), d.join("tmp"));
        let of = |said: Option<&str>| runtime_from(said.map(Into::into), usual.clone(), without.clone());
        assert_eq!((of(Some("/mine")), of(None)), ("/mine".into(), without.clone()));
        std::fs::create_dir_all(usual.join("marigold")).unwrap();
        std::fs::write(usual.join("marigold/keeper.sock"), "").unwrap();
        assert_eq!((of(Some("/mine")), of(None)), ("/mine".into(), usual.clone()));
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn linux_paths_map_to_wsl_localhost_on_windows() {
        assert_eq!(
            local_on_windows("Debian", "/home/ana/.claude/projects"),
            PathBuf::from(r"\\wsl.localhost\Debian\home\ana\.claude\projects")
        );
        for (linux, windows) in [("/mnt/c/Users/a", "C:\\Users\\a"), ("/mnt/d", "D:\\"), ("/mnt/data/x", "\\\\wsl.localhost\\Debian\\mnt\\data\\x"), ("/mnt/wsl", "\\\\wsl.localhost\\Debian\\mnt\\wsl")] {
            assert_eq!(local_on_windows("Debian", linux), PathBuf::from(windows));
        }
    }

    #[test]
    fn only_a_place_is_a_place() {
        let p = read_place("{\"distro\":\"Debian\",\"home\":\"/home/ana\",\"runtime\":\"/run/user/1000/marigold\",\"more\":1}\n").unwrap();
        assert_eq!((p.distro.as_str(), p.home.as_str()), ("Debian", "/home/ana"));
        for bad in ["", "There is no distribution with the supplied name.", "{\"distro\":\"\",\"home\":\"/home/ana\",\"runtime\":\"/x\"}", "{\"distro\":\"D\",\"home\":\"\",\"runtime\":\"/x\"}"] {
            assert_eq!(read_place(bad), None, "{bad}");
        }
    }

    #[cfg(unix)]
    #[test]
    fn on_linux_local_is_the_same_path() {
        assert_eq!(local("/home/x/y"), PathBuf::from("/home/x/y"));
    }
}
