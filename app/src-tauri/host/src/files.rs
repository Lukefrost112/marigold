//! Files shown beside the chat. Text goes to the page as text; pages, pictures
//! and PDFs are served from their own origin (`artifact://`), each under a number
//! nobody can guess, so one page can't read another's folder.

use anyhow::{Context, Result, bail};
use serde::Serialize;
use std::collections::HashMap;
use std::hash::{BuildHasher, Hasher, RandomState};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

/// Longest text shown; the rest is cut.
const TEXT: u64 = 1024 * 1024;
/// Largest file served.
const SERVE: u64 = 128 * 1024 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Page,
    Markdown,
    Image,
    Pdf,
    Text,
    /// Nothing to show (a program, an archive, …).
    Other,
}

#[derive(Debug, Serialize)]
pub struct Shown {
    /// The file as Linux names it.
    pub path: String,
    pub name: String,
    pub kind: Kind,
    /// Its text, for everything that has one.
    pub text: Option<String>,
    pub cut: bool,
    /// Under the artifact origin, for a page, picture or PDF: `<number>/<name>`.
    pub served: Option<String>,
    pub stamp: String,
}

fn extension(p: &str) -> String {
    Path::new(p).extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase()
}

/// Types a page may load from its own folder, and how they are announced.
fn mime(ext: &str) -> Option<&'static str> {
    Some(match ext {
        "html" | "htm" => "text/html; charset=utf-8",
        "css" => "text/css; charset=utf-8",
        "js" | "mjs" => "text/javascript; charset=utf-8",
        "json" | "map" => "application/json",
        "svg" => "image/svg+xml",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "avif" => "image/avif",
        "bmp" => "image/bmp",
        "ico" => "image/x-icon",
        "pdf" => "application/pdf",
        "woff2" => "font/woff2",
        "woff" => "font/woff",
        "ttf" => "font/ttf",
        "otf" => "font/otf",
        "wasm" => "application/wasm",
        "mp4" => "video/mp4",
        "webm" => "video/webm",
        "mp3" => "audio/mpeg",
        "wav" => "audio/wav",
        "csv" | "txt" => "text/plain; charset=utf-8",
        _ => return None,
    })
}

pub fn kind(path: &str) -> Kind {
    match extension(path).as_str() {
        "html" | "htm" => Kind::Page,
        "md" | "markdown" => Kind::Markdown,
        "png" | "jpg" | "jpeg" | "gif" | "webp" | "avif" | "bmp" | "ico" | "svg" => Kind::Image,
        "pdf" => Kind::Pdf,
        "exe" | "dll" | "zip" | "gz" | "xz" | "zst" | "7z" | "rar" | "tar" | "docx" | "xlsx" | "pptx" | "ttf" | "otf" | "woff" | "woff2" | "mp3" | "mp4" | "wav" | "webm" | "wasm" => Kind::Other,
        _ => Kind::Text,
    }
}

/// May the system's own program open it? Never anything that could run.
pub fn safe_outside(path: &str) -> bool {
    matches!(kind(path), Kind::Page | Kind::Markdown | Kind::Image | Kind::Pdf)
        || matches!(extension(path).as_str(), "txt" | "csv" | "log" | "docx" | "xlsx" | "pptx" | "mp3" | "mp4" | "wav" | "webm")
}

/// A path as it stands in a conversation → absolute, as Linux names it.
/// `~`, relative to the session's folder, `file://`, and a `:12` or `#L12` at the end.
pub fn absolute(path: &str, cwd: &str) -> String {
    let mut p = path.trim().strip_prefix("file://").unwrap_or(path.trim()).to_string();
    if let Some((head, tail)) = p.split_once("#L")
        && tail.starts_with(|c: char| c.is_ascii_digit())
    {
        p = head.to_string();
    }
    for _ in 0..2 {
        if let Some((head, tail)) = p.rsplit_once(':')
            && !head.is_empty()
            && !tail.is_empty()
            && tail.bytes().all(|b| b.is_ascii_digit())
        {
            p = head.to_string();
        }
    }
    // C:\x → /mnt/c/x
    let b = p.as_bytes();
    if b.len() > 2 && b[0].is_ascii_alphabetic() && b[1] == b':' && (b[2] == b'\\' || b[2] == b'/') {
        p = format!("/mnt/{}/{}", (b[0] as char).to_ascii_lowercase(), p[3..].replace('\\', "/"));
    }
    if p == "~" || p.starts_with("~/") {
        p = format!("{}{}", marigold_core::paths::linux_home(), &p[1..]);
    } else if !p.starts_with('/') {
        p = format!("{}/{p}", cwd.trim_end_matches('/'));
    }
    let mut parts: Vec<&str> = Vec::new();
    for x in p.split('/') {
        match x {
            "" | "." => {}
            ".." => drop(parts.pop()),
            x => parts.push(x),
        }
    }
    format!("/{}", parts.join("/"))
}

/// As this program can open it.
pub fn local(linux: &str) -> PathBuf {
    #[cfg(windows)]
    if let Some(rest) = linux.strip_prefix("/mnt/")
        && let (Some(drive), true) = (rest.chars().next(), rest.len() == 1 || rest.as_bytes().get(1) == Some(&b'/'))
    {
        return PathBuf::from(format!("{}:\\{}", drive.to_ascii_uppercase(), rest.get(2..).unwrap_or("").replace('/', "\\")));
    }
    marigold_core::paths::local(linux)
}

/// Where a path through links leads. Windows does not follow links inside WSL,
/// so Linux is asked, and only when the plain path did not work.
fn follow(linux: &str) -> Option<String> {
    #[cfg(windows)]
    {
        let out = marigold_core::paths::linux_command("realpath").args(["-ez", "--", linux]).output().ok()?;
        let p = String::from_utf8(out.stdout).ok()?;
        return Some(p.trim_end_matches('\0').to_string()).filter(|p| !p.is_empty());
    }
    #[cfg(not(windows))]
    std::fs::canonicalize(linux).ok().map(|p| p.to_string_lossy().into_owned())
}

/// The start of a file. A pipe or a device can keep a reader waiting for ever:
/// it gets a few seconds on a thread of its own.
fn start_of(file: &Path) -> Result<Vec<u8>> {
    let file = file.to_path_buf();
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let mut bytes = Vec::new();
        let r = std::fs::File::open(file).and_then(|f| f.take(TEXT).read_to_end(&mut bytes));
        let _ = tx.send(r.map(|_| bytes));
    });
    match rx.recv_timeout(std::time::Duration::from_secs(5)) {
        Ok(r) => Ok(r?),
        Err(_) => bail!("it does not answer (a pipe or a device?)"),
    }
}

/// Changes whenever the file does.
pub fn stamp(linux: &str) -> Result<String> {
    let m = std::fs::metadata(local(linux))?;
    let t = m.modified().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map_or(0, |d| d.as_nanos());
    Ok(format!("{t}-{}", m.len()))
}

#[derive(Default)]
pub struct Served(Mutex<HashMap<String, PathBuf>>);

pub struct Answer {
    pub status: u16,
    pub mime: &'static str,
    pub body: Vec<u8>,
}

fn unguessable() -> String {
    (0..2).map(|_| format!("{:016x}", RandomState::new().build_hasher().finish())).collect()
}

fn percent_decode(s: &str) -> Option<String> {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' {
            out.push(u8::from_str_radix(s.get(i + 1..i + 3)?, 16).ok()?);
            i += 3;
        } else {
            out.push(b[i]);
            i += 1;
        }
    }
    String::from_utf8(out).ok()
}

fn percent_encode(s: &str) -> String {
    s.bytes().map(|b| if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") }).collect()
}

/// Added to every page shown: its web links open in the browser, and the
/// window's own shortcuts still work while the page has the focus.
const HELPER: &str = r##"<script>(()=>{const P=parent;
addEventListener("click",e=>{if(!e.isTrusted)return;const a=e.target.closest&&e.target.closest("a[href]");if(!a)return;const h=a.getAttribute("href");if(h.startsWith("#"))return;if(/^https?:$/.test(a.protocol)&&a.host!==location.host){e.preventDefault();P.postMessage({marigold:"link",url:a.href},"*")}},true);
addEventListener("keydown",e=>{if(!e.isTrusted)return;const k=e.code==="Backquote"?"`":e.code==="Period"&&/[^\x00-\x7f]/.test(e.key)?".":/^[٠-٩۰-۹]$/.test(e.key)?String(e.key.charCodeAt(0)&15):/^Key/.test(e.code)&&!/^[a-z]$/i.test(e.key)?e.code[3]:e.key;
if(k==="F5"||e.ctrlKey&&/^[rp]$/i.test(k))return e.preventDefault();if(!e.defaultPrevented&&e.ctrlKey&&!e.altKey&&/^[kbj`.1-9]$/i.test(k)){e.preventDefault();P.postMessage({marigold:"key",key:k},"*")}});
})()</script>"##;

/// Runs in every frame before anything else in it. The policy below does not cover
/// WebRTC, and a page could send out what it reads through it. In the window itself
/// nothing uses it either.
pub const NO_CALLS: &str = "for (const n of ['RTCPeerConnection', 'webkitRTCPeerConnection', 'RTCDataChannel', 'RTCIceTransport', 'WebTransport']) delete window[n];";

/// What a shown page may do: run its own scripts, load from its own folder and
/// from the usual script and font hosts. What it asks those hosts for, they see.
/// This does not stop the browser from looking up the host of a link hint or of a
/// blocked navigation, and a name can carry a secret. So `additionalBrowserArgs` in
/// `tauri.conf.json` lets it find no hosts but these.
pub fn policy(origin: &str) -> String {
    const CDN: &str = "https://cdnjs.cloudflare.com https://cdn.jsdelivr.net https://unpkg.com https://esm.sh https://cdn.tailwindcss.com";
    format!(
        "default-src {origin} data: blob:; script-src {origin} 'unsafe-inline' 'unsafe-eval' blob: {CDN}; \
         style-src {origin} 'unsafe-inline' {CDN} https://fonts.googleapis.com; font-src {origin} data: {CDN} https://fonts.gstatic.com; \
         connect-src {origin} data: blob:; frame-src 'none'; form-action 'none'; base-uri 'none'"
    )
}

impl Served {
    /// Read a file for the side panel.
    pub fn show(&self, path: &str, cwd: &str) -> Result<Shown> {
        let mut linux = absolute(path, cwd);
        if !local(&linux).exists()
            && let Some(real) = follow(&linux)
        {
            linux = real;
        }
        let file = local(&linux);
        let meta = std::fs::metadata(&file).with_context(|| format!("{linux} is not there any more"))?;
        if !meta.is_file() {
            bail!("{linux} is a folder");
        }
        let name = linux.rsplit('/').next().unwrap_or(&linux).to_string();
        let mut kind = kind(&linux);
        let mut text = None;
        let mut cut = false;
        let svg = extension(&linux) == "svg";
        if matches!(kind, Kind::Page | Kind::Markdown | Kind::Text) || svg {
            let bytes = start_of(&file).with_context(|| format!("{linux} can't be read"))?;
            cut = meta.len() > TEXT;
            if bytes.iter().take(8000).any(|b| *b == 0) {
                kind = Kind::Other;
            } else {
                text = Some(String::from_utf8_lossy(&bytes).into_owned());
            }
        }
        let served = matches!(kind, Kind::Page | Kind::Image | Kind::Pdf).then(|| {
            let folder = file.parent().map(Path::to_path_buf).unwrap_or_default();
            let mut map = self.0.lock().unwrap();
            let id = match map.iter().find(|(_, d)| **d == folder) {
                Some((id, _)) => id.clone(),
                None => {
                    let id = unguessable();
                    map.insert(id.clone(), folder);
                    id
                }
            };
            format!("{id}/{}", percent_encode(&name))
        });
        Ok(Shown { path: linux.clone(), name, kind, text, cut, served, stamp: stamp(&linux)? })
    }

    /// Answer a request for `/<number>/<file inside that folder>`.
    pub fn serve(&self, url_path: &str) -> Answer {
        let no = |status| Answer { status, mime: "text/plain; charset=utf-8", body: b"Not available".to_vec() };
        let Some((id, rest)) = url_path.trim_start_matches('/').split_once('/') else { return no(404) };
        let Some(folder) = self.0.lock().unwrap().get(id).cloned() else { return no(404) };
        let Some(rest) = percent_decode(rest) else { return no(400) };
        let Some(mime) = mime(&extension(&rest)) else { return no(403) };
        // No way out of the folder, not through `..`, a hidden folder or a link.
        if rest.split(['/', '\\']).any(|p| p.is_empty() || p.starts_with('.') || p.contains(':')) {
            return no(403);
        }
        let file = rest.split('/').fold(folder.clone(), |d, p| d.join(p));
        // Asked of the real path: Windows also has short names (`SECRET~1` is `.secretfolder`).
        let hidden = |inside: &Path| inside.components().any(|c| c.as_os_str().to_string_lossy().starts_with('.'));
        match (file.canonicalize(), folder.canonicalize()) {
            (Ok(f), Ok(d)) if f.strip_prefix(&d).is_ok_and(|inside| !hidden(inside)) => {}
            (Err(_), _) => return no(404),
            _ => return no(403),
        }
        if std::fs::metadata(&file).map_or(true, |m| !m.is_file() || m.len() > SERVE) {
            return no(413);
        }
        let Ok(mut body) = std::fs::read(&file) else { return no(404) };
        if mime.starts_with("text/html") {
            let head = String::from_utf8_lossy(&body[..body.len().min(1024)]).to_ascii_lowercase();
            if !head.contains("<!doctype") {
                // Artifacts are often only the inside of a page.
                body.splice(0..0, *b"<!doctype html><meta name=\"viewport\" content=\"width=device-width\">");
            }
            body.extend(HELPER.as_bytes());
        }
        Answer { status: 200, mime, body }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Dir(PathBuf);
    impl Drop for Dir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }
    /// A folder both sides can name (on Windows: inside WSL).
    fn dir() -> (Dir, String) {
        let linux = format!("/tmp/marigold-files-{}", unguessable());
        let d = local(&linux);
        std::fs::create_dir_all(&d).unwrap();
        (Dir(d), linux)
    }

    #[test]
    fn paths_as_conversations_write_them() {
        let home = marigold_core::paths::linux_home();
        let a = |p: &str| absolute(p, "/w/proj/");
        assert_eq!(a("/a/b.rs"), "/a/b.rs");
        assert_eq!(a("src/x.rs:12"), "/w/proj/src/x.rs");
        assert_eq!(a("src/x.rs:12:5"), "/w/proj/src/x.rs");
        assert_eq!(a("src/x.rs#L3-L9"), "/w/proj/src/x.rs");
        assert_eq!(a("./../y/./z.md"), "/w/y/z.md");
        assert_eq!(a("../../../../../etc/x"), "/etc/x");
        assert_eq!(a("~/n.md"), format!("{home}/n.md"));
        assert_eq!(a("file:///a/b%20c.md"), "/a/b%20c.md");
        assert_eq!(a(r"C:\Users\a\x y.png"), "/mnt/c/Users/a/x y.png");
        assert_eq!(a(""), "/w/proj");
    }

    #[test]
    fn a_page_is_served_with_its_folder_and_nothing_else() {
        let (d, linux) = dir();
        std::fs::create_dir_all(d.0.join("img")).unwrap();
        std::fs::create_dir_all(d.0.join("site/.git")).unwrap();
        std::fs::write(d.0.join("site/my page.html"), "<h1>Hi</h1>").unwrap();
        std::fs::write(d.0.join("site/a.css"), "x").unwrap();
        std::fs::write(d.0.join("site/.git/a.css"), "x").unwrap();
        std::fs::write(d.0.join("site/id_rsa"), "secret").unwrap();
        std::fs::write(d.0.join("outside.css"), "secret").unwrap();
        let s = Served::default();
        let shown = s.show(&format!("{linux}/site/my page.html"), "/").unwrap();
        assert_eq!((shown.kind, shown.text.as_deref()), (Kind::Page, Some("<h1>Hi</h1>")));
        let at = shown.served.unwrap();
        let page = s.serve(&format!("/{at}"));
        let body = String::from_utf8(page.body).unwrap();
        assert!(page.status == 200 && body.starts_with("<!doctype html>") && body.contains("<h1>Hi</h1><script>"));
        let id = at.split('/').next().unwrap();
        let get = |p: &str| s.serve(&format!("/{id}/{p}")).status;
        assert_eq!(get("a.css"), 200);
        for p in ["../outside.css", "%2e%2e/outside.css", "..%2foutside.css", r"..\outside.css", "%2e%2e%5coutside.css", "/etc/a.css", "C:/a.css", ".git/a.css", "x/../../outside.css", "id_rsa", "%zz.css", "a.css:x.css", ""] {
            assert!(get(p) >= 400, "{p} got out");
        }
        // Windows' second name for `.git`, where the disk keeps such names.
        #[cfg(windows)]
        if d.0.join("site/GIT~1/a.css").exists() {
            assert_eq!(get("GIT~1/a.css"), 403);
            eprintln!("short names: checked");
        }
        assert_eq!(get("none.css"), 404);
        assert_eq!(s.serve("/0/a.css").status, 404);
        assert_eq!(s.serve("").status, 404);
        // The same folder keeps its number, so a reload is the same page.
        assert_eq!(s.show(&format!("{linux}/site/my page.html"), "/").unwrap().served.unwrap(), at);
    }

    #[test]
    fn the_browser_can_find_the_hosts_of_the_policy_and_no_others() {
        let conf = include_str!("../../tauri.conf.json");
        let rules = conf.split("MAP * ~NOTFOUND, EXCLUDE *.localhost, ").nth(1).unwrap().split('\\').next().unwrap();
        let mut found: Vec<_> = rules.split(", ").map(|r| r.strip_prefix("EXCLUDE ").unwrap().to_owned()).collect();
        let mut named: Vec<_> = policy("x").split([' ', ';']).filter_map(|w| w.strip_prefix("https://").map(str::to_owned)).collect();
        (found.sort(), named.sort(), named.dedup());
        assert_eq!(found, named);
    }

    #[cfg(unix)]
    #[test]
    fn a_link_does_not_lead_out_of_the_folder() {
        let (d, linux) = dir();
        std::fs::create_dir_all(d.0.join("in")).unwrap();
        std::fs::write(d.0.join("out.css"), "secret").unwrap();
        std::fs::write(d.0.join("in/p.html"), "").unwrap();
        std::os::unix::fs::symlink(d.0.join("out.css"), d.0.join("in/l.css")).unwrap();
        let s = Served::default();
        let at = s.show(&format!("{linux}/in/p.html"), "/").unwrap().served.unwrap();
        assert_eq!(s.serve(&format!("/{}/l.css", at.split('/').next().unwrap())).status, 403);
        // Nor, under another name, into a hidden folder of its own.
        std::fs::create_dir_all(d.0.join("in/.git")).unwrap();
        std::fs::write(d.0.join("in/.git/a.css"), "secret").unwrap();
        std::os::unix::fs::symlink(d.0.join("in/.git"), d.0.join("in/GIT~1")).unwrap();
        assert_eq!(s.serve(&format!("/{}/GIT~1/a.css", at.split('/').next().unwrap())).status, 403);
    }

    #[test]
    fn odd_files() {
        let (d, linux) = dir();
        let s = Served::default();
        std::fs::write(d.0.join("bin.dat"), b"ab\0cd").unwrap();
        std::fs::write(d.0.join("latin.txt"), b"caf\xe9").unwrap();
        std::fs::write(d.0.join("big.log"), "x".repeat(TEXT as usize + 10)).unwrap();
        std::fs::write(d.0.join("empty.md"), "").unwrap();
        std::fs::write(d.0.join("v.svg"), "<svg/>").unwrap();
        let show = |n: &str| s.show(&format!("{linux}/{n}"), "/").unwrap();
        assert_eq!((show("bin.dat").kind, show("bin.dat").text), (Kind::Other, None));
        assert_eq!(show("latin.txt").text.as_deref(), Some("caf\u{fffd}"));
        assert!(show("big.log").cut && show("big.log").text.unwrap().len() == TEXT as usize);
        assert_eq!((show("empty.md").kind, show("empty.md").text.as_deref()), (Kind::Markdown, Some("")));
        assert!(show("v.svg").text.is_some() && show("v.svg").served.is_some());
        assert!(s.show(&linux, "/").unwrap_err().to_string().contains("is a folder"));
        assert!(s.show(&format!("{linux}/gone.md"), "/").unwrap_err().to_string().contains("not there any more"));
        let before = stamp(&format!("{linux}/empty.md")).unwrap();
        std::fs::write(d.0.join("empty.md"), "more").unwrap();
        assert_ne!(stamp(&format!("{linux}/empty.md")).unwrap(), before);
    }

    #[test]
    fn links_are_followed_and_a_pipe_does_not_hang() {
        let (d, linux) = dir();
        std::fs::write(d.0.join("real.md"), "here").unwrap();
        // Made by Linux, also when Windows runs this.
        let run = |p: &str, args: &[&str]| assert!(marigold_core::paths::linux_command(p).args(args).status().unwrap().success());
        run("ln", &["-s", "real.md", &format!("{linux}/link.md")]);
        run("ln", &["-s", &linux, &format!("{linux}/folder")]);
        run("ln", &["-s", "round", &format!("{linux}/round")]);
        run("mkfifo", &[&format!("{linux}/pipe")]);
        let s = Served::default();
        let show = |n: &str| s.show(&format!("{linux}/{n}"), "/");
        assert_eq!(show("link.md").unwrap().text.as_deref(), Some("here"));
        assert_eq!(show("folder/link.md").unwrap().text.as_deref(), Some("here"));
        assert!(show("round").is_err());
        let t = std::time::Instant::now();
        assert!(show("pipe").is_err());
        assert!(t.elapsed().as_secs() < 8);
    }

    #[test]
    fn nothing_that_runs_is_opened_outside() {
        for p in ["a.exe", "a.bat", "a.ps1", "a.lnk", "a.sh", "a.js", "a.hta", "a.url", "a"] {
            assert!(!safe_outside(p), "{p}");
        }
        assert!(safe_outside("a.HTML") && safe_outside("a.pdf"));
    }
}
