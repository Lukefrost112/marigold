//! Past Claude Code conversations, read from `~/.claude/projects/<dir>/<id>.jsonl`
//! (strictly read-only).
//!
//! Each file is one conversation; the file name is the session id that
//! `claude --resume <id>` takes. Lines are JSON objects with a `type`. The ones
//! used here (checked against real files, Claude Code 2.x, Nov 2026):
//! - `user`: `cwd`, `isMeta`, `isSidechain`, `message.content` (a string for a typed
//!   prompt, or an array of `{type:"text",text}` / `{type:"tool_result",…}` parts);
//! - `custom-title` (`customTitle`, set with /rename) and `ai-title` (`aiTitle`);
//! - `last-prompt` (`lastPrompt`).
//!
//! Files can be hundreds of MB, so only the first [`HEAD`] and last [`TAIL`] bytes
//! are read. Prompts are counted only for files up to [`COUNT_LIMIT`].

use crate::agent::Agent;
use crate::proto::{self, SessionInfo};
use serde_json::Value;
use std::collections::HashMap;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::SystemTime;

/// Enough to see who started it.
const FIRST: u64 = 32 * 1024;
const HEAD: u64 = 256 * 1024;
const TAIL: u64 = 128 * 1024;
const COUNT_LIMIT: u64 = 8 * 1024 * 1024;

#[derive(Debug, Clone, PartialEq)]
pub struct Conversation {
    /// Session id (the file name without `.jsonl`).
    pub id: String,
    pub path: PathBuf,
    /// Folder Claude ran in (from the `cwd` field; falls back to the decoded dir name).
    pub cwd: String,
    /// `/rename` title, else Claude's own title.
    pub title: Option<String>,
    pub first_prompt: Option<String>,
    pub last_prompt: Option<String>,
    /// Prompts typed by the user (None for files too big to count cheaply).
    pub prompts: Option<usize>,
    /// Last modified, unix seconds.
    pub modified: u64,
    pub size: u64,
    /// Started by a program through the Agent SDK (`entrypoint: "sdk-…"`), e.g.
    /// claude-mem's observer, not typed by a person. [`scan`] leaves these out.
    pub automated: bool,
    /// Claude Code's, agy's (Gemini) from [`agy_scan`], or Codex's (ChatGPT) from [`codex_scan`].
    pub agent: Agent,
}

impl Conversation {
    /// One line to show: the title, else the first prompt.
    pub fn label(&self) -> &str {
        self.title.as_deref().or(self.first_prompt.as_deref()).unwrap_or("(no prompt)")
    }

    /// Last component of the folder, e.g. `bridge-calc`.
    pub fn project(&self) -> &str {
        let trimmed = self.cwd.trim_end_matches('/');
        trimmed.rsplit('/').next().filter(|s| !s.is_empty()).unwrap_or("/")
    }

    /// Case-insensitive match on every word of `query` against the label,
    /// prompts and folder.
    pub fn matches(&self, query: &str) -> bool {
        let hay = format!(
            "{} {} {} {} {}",
            self.title.as_deref().unwrap_or(""),
            self.first_prompt.as_deref().unwrap_or(""),
            self.last_prompt.as_deref().unwrap_or(""),
            self.cwd,
            self.id
        )
        .to_lowercase();
        query.split_whitespace().all(|w| hay.contains(&w.to_lowercase()))
    }

    /// The live session already running this conversation, if any (a session
    /// started with `--resume <id>`, `-r <id>` or `--session-id <id>`, or agy's `--conversation <id>`).
    pub fn live_in<'a>(&self, sessions: &'a [SessionInfo]) -> Option<&'a SessionInfo> {
        sessions.iter().find(|s| {
            s.status != proto::Status::Exited
                && (Agent::conversation(&s.argv) == Some(&self.id)) | s.argv.windows(2).any(|w| matches!(w[0].as_str(), "--resume" | "-r" | "--session-id" | "--conversation") && w[1] == self.id)
        })
    }
}

/// `~/.claude/projects` (or `$CLAUDE_CONFIG_DIR/projects`).
pub fn projects_dir() -> PathBuf {
    if let Some(dir) = std::env::var_os("CLAUDE_CONFIG_DIR") {
        return PathBuf::from(dir).join("projects");
    }
    crate::paths::home().join(".claude/projects")
}

/// Every conversation under `dir` (one level of project folders), newest first.
/// Files with neither a prompt nor a title are skipped (nothing to resume), and so
/// are SDK-driven conversations (see [`Conversation::automated`]).
pub fn scan(dir: &Path) -> Vec<Conversation> {
    Known::default().scan(dir)
}

/// What was read the last time, so that only the files that changed since are read again. `None`: nothing to resume in it.
#[derive(Default)]
pub struct Known(HashMap<PathBuf, (SystemTime, u64, Option<Conversation>)>);

/// Files read at the same time. Through `\\wsl.localhost` each one costs mostly waiting.
const READERS: usize = 8;

impl Known {
    pub fn scan(&mut self, dir: &Path) -> Vec<Conversation> {
        let mut files = HashMap::new();
        let mut changed = Vec::new();
        for project in std::fs::read_dir(dir).into_iter().flatten().flatten() {
            if !project.file_type().map(|t| t.is_dir()).unwrap_or(false) {
                continue;
            }
            for f in std::fs::read_dir(project.path()).into_iter().flatten().flatten() {
                let path = f.path();
                if path.extension().and_then(|e| e.to_str()) != Some("jsonl") {
                    continue;
                }
                // On Windows this comes with the list, without a word to the file itself.
                let Ok(meta) = f.metadata() else { continue };
                let now = (meta.modified().unwrap_or(SystemTime::UNIX_EPOCH), meta.len());
                match self.0.remove(&path) {
                    Some(old) if (old.0, old.1) == now => drop(files.insert(path, old)),
                    _ => changed.push((path, now)),
                }
            }
        }
        let next = AtomicUsize::new(0);
        std::thread::scope(|s| {
            let readers: Vec<_> = (0..READERS.min(changed.len()))
                .map(|_| {
                    s.spawn(|| {
                        let mut mine = Vec::new();
                        while let Some((path, (at, size))) = changed.get(next.fetch_add(1, Ordering::Relaxed)) {
                            let c = parse_file(path).filter(|c| (c.first_prompt.is_some() || c.title.is_some()) && !c.automated);
                            mine.push((path.clone(), (*at, *size, c)));
                        }
                        mine
                    })
                })
                .collect();
            for r in readers {
                files.extend(r.join().unwrap_or_default());
            }
        });
        self.0 = files;
        let mut out: Vec<_> = self.0.values().filter_map(|(_, _, c)| c.clone()).collect();
        out.sort_by(|a, b| b.modified.cmp(&a.modified).then(a.id.cmp(&b.id)));
        out
    }
}

/// Read one conversation file (head and tail only).
pub fn parse_file(path: &Path) -> Option<Conversation> {
    let id = path.file_stem()?.to_str()?.to_string();
    let mut file = std::fs::File::open(path).ok()?;
    let meta = file.metadata().ok()?;
    let size = meta.len();
    let modified = meta
        .modified()
        .ok()
        .and_then(|t| t.duration_since(SystemTime::UNIX_EPOCH).ok())
        .map(|d| d.as_secs())
        .unwrap_or(0);

    let mut st = Scan::default();
    // Most files are a program's (thousands, where a memory plugin runs), and the first lines say so.
    let mut all = Vec::new();
    file.by_ref().take(FIRST).read_to_end(&mut all).ok()?;
    st.feed(&all, false);
    let automated = std::mem::take(&mut st).automated;
    if automated {
        st.automated = true;
    } else if size <= COUNT_LIMIT {
        file.read_to_end(&mut all).ok()?;
        st.feed(&all, true);
        st.prompts = Some(st.counted);
    } else {
        file.rewind().ok()?;
        let mut head = vec![0; HEAD as usize];
        let n = read_up_to(&mut file, &mut head);
        head.truncate(n);
        st.feed(&head, false);
        file.seek(SeekFrom::Start(size.saturating_sub(TAIL))).ok()?;
        let mut tail = Vec::new();
        file.read_to_end(&mut tail).ok()?;
        st.feed(&tail, false);
    }

    let dir_name = path.parent().and_then(|p| p.file_name()).and_then(|n| n.to_str()).unwrap_or("");
    Some(Conversation {
        id,
        path: path.to_path_buf(),
        cwd: pick_cwd(&st.cwds, st.cwd, dir_name),
        title: st.custom_title.or(st.ai_title),
        first_prompt: st.first_prompt.or(st.first_command),
        last_prompt: st.last_prompt,
        prompts: st.prompts,
        modified,
        size,
        automated: st.automated,
        agent: Agent::Claude,
    })
}

/// agy's (Gemini's) history of what was typed, with the conversation and folder of each prompt.
pub fn agy_history() -> PathBuf {
    crate::paths::home().join(".gemini/antigravity-cli/history.jsonl")
}

/// What the first line of agy's conversation file says a person asked, and when. A subagent's begins otherwise.
fn agy_first(path: &Path) -> Option<(String, u64)> {
    use std::io::{BufRead, Read};
    let mut line = String::new();
    std::io::BufReader::new(std::fs::File::open(path).ok()?.take(1 << 20)).read_line(&mut line).ok()?;
    let v: Value = serde_json::from_str(&line).ok()?;
    let s = |k: &str| v.get(k).and_then(Value::as_str);
    let said = s("content").filter(|_| s("type") == Some("USER_INPUT"))?.split_once("<USER_REQUEST>")?.1;
    Some((said.trim_start().to_string(), crate::transcript::parse_iso_ms(s("created_at")?)?))
}

/// The Gemini conversations typed in, newest first, from agy's `history` (one small file): the folder, what was asked
/// first and last, how often. Its database would have more, but it needs SQLite, which the window can't count on. One
/// whose conversation file (in `brain`) is gone is left out: there is nothing to show or go on with. So is a one-off
/// `agy -p`, which has no conversation in the history.
pub fn agy_scan(history: &Path, brain: &Path) -> Vec<Conversation> {
    let transcript = |id: &str| crate::transcript::agy_file_in(brain, id);
    let Ok(text) = std::fs::read_to_string(history) else { return Vec::new() };
    let mut all: Vec<Conversation> = Vec::new();
    let mut at: HashMap<String, usize> = HashMap::new();
    let mut loose: Vec<(u64, String, String)> = Vec::new(); // when, what, where
    for line in text.lines() {
        let Ok(v) = serde_json::from_str::<Value>(line) else { continue };
        let s = |k: &str| v.get(k).and_then(Value::as_str);
        if s("conversationId").is_none_or(str::is_empty) && s("type") != Some("slash_command") {
            let ms = v.get("timestamp").and_then(|t| t.as_str().and_then(|t| t.parse::<u64>().ok()).or(t.as_u64())).unwrap_or(0);
            loose.push((ms, s("display").unwrap_or("").trim().to_string(), s("workspace").unwrap_or("").to_string()));
            continue;
        }
        // Part of a path below: a conversation id only.
        let Some(id) = s("conversationId").filter(|i| !i.is_empty() && i.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')) else { continue };
        let when = v.get("timestamp").and_then(|t| t.as_str().and_then(|t| t.parse::<u64>().ok()).or(t.as_u64())).unwrap_or(0) / 1000;
        let i = *at.entry(id.to_string()).or_insert_with(|| {
            all.push(Conversation {
                id: id.to_string(),
                path: transcript(id),
                cwd: s("workspace").unwrap_or("").to_string(),
                title: None,
                first_prompt: None,
                last_prompt: None,
                prompts: Some(0),
                modified: 0,
                size: 0,
                automated: false,
                agent: Agent::Gemini,
            });
            all.len() - 1
        });
        let c = &mut all[i];
        c.modified = c.modified.max(when);
        if let Some(p) = s("display").map(str::trim).filter(|p| !p.is_empty() && s("type") != Some("slash_command")) {
            c.first_prompt.get_or_insert_with(|| p.to_string());
            c.last_prompt = Some(p.to_string());
            c.prompts = c.prompts.map(|n| n + 1);
        }
    }
    // The first message of a conversation can be there without its id (agy up to 1.6): one with a single message is
    // known only from its own file, and the line of that moment has its folder.
    for id in std::fs::read_dir(brain).into_iter().flatten().flatten().filter_map(|e| e.file_name().into_string().ok()) {
        if at.contains_key(&id) {
            continue;
        }
        let path = transcript(&id);
        let Some((said, when)) = agy_first(&path) else { continue };
        let first = loose.iter().find(|(ms, text, _)| ms.abs_diff(when) < 120_000 && !text.is_empty() && said.starts_with(text.as_str()));
        let Some((ms, text, cwd)) = first else { continue }; // `agy -p`
        all.push(Conversation { id, path, cwd: cwd.clone(), title: None, first_prompt: Some(text.clone()), last_prompt: Some(text.clone()), prompts: Some(1), modified: ms / 1000, size: 0, automated: false, agent: Agent::Gemini });
    }
    all.retain_mut(|c| {
        let Ok(meta) = std::fs::metadata(&c.path) else { return false };
        c.size = meta.len();
        // Its answers come after the last prompt.
        let written = meta.modified().ok().and_then(|t| t.duration_since(SystemTime::UNIX_EPOCH).ok()).map_or(0, |d| d.as_secs());
        c.modified = c.modified.max(written);
        c.first_prompt.is_some() && !c.cwd.is_empty()
    });
    all.sort_by(|a, b| b.modified.cmp(&a.modified).then(a.id.cmp(&b.id)));
    all
}

/// The ChatGPT conversations: Codex keeps one file for each, in a folder for its day. The newest [`CODEX_MAX`]. Left out are those that
/// another program or a helper of Codex's began, and those in which nothing was said.
pub fn codex_scan(sessions: &Path) -> Vec<Conversation> {
    let files = crate::codex::days(sessions).into_iter().flat_map(|d| {
        let mut f: Vec<PathBuf> = std::fs::read_dir(d).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x == "jsonl")).collect();
        f.sort_by(|a, b| b.cmp(a));
        f
    });
    let mut all: Vec<Conversation> = files.take(CODEX_MAX).filter_map(|p| codex_file(&p)).collect();
    all.sort_by(|a, b| b.modified.cmp(&a.modified).then(a.id.cmp(&b.id)));
    all
}

const CODEX_MAX: usize = 400;

/// Its beginning says where and by whom, and what was asked first; its end what was asked last.
fn codex_file(path: &Path) -> Option<Conversation> {
    let mut f = std::fs::File::open(path).ok()?;
    let meta = f.metadata().ok()?;
    let mut head = vec![0; 512 * 1024];
    let n = read_up_to(&mut f, &mut head);
    head.truncate(n);
    let text = String::from_utf8_lossy(&head).into_owned();
    let record = |l: &str| serde_json::from_str::<Value>(l).ok();
    let first = record(text.lines().next()?)?;
    let s = |k: &str| first.pointer(&format!("/payload/{k}")).and_then(Value::as_str);
    let id = s("id").filter(|i| crate::codex::is_id(i))?.to_string();
    if s("thread_source").is_some_and(|t| t != "user") || s("source") == Some("exec") || first.pointer("/payload/source").is_some_and(Value::is_object) {
        return None;
    }
    let said = |v: Value| -> Option<String> {
        let i = v.pointer("/payload/item").filter(|i| i["type"] == "UserMessage")?;
        let t = i["content"].as_array()?.iter().filter_map(|c| c.get("text")?.as_str()).collect::<Vec<_>>().join(" ");
        Some(t.trim().to_string()).filter(|t| !t.is_empty())
    };
    let asked = |l: &&str| l.contains("\"UserMessage\"");
    let first_prompt = text.lines().filter(asked).find_map(|l| said(record(l)?))?;
    let mut end = String::new();
    if meta.len() > n as u64 {
        f.seek(SeekFrom::Start(meta.len().saturating_sub(256 * 1024))).ok()?;
        let mut b = Vec::new();
        f.take(256 * 1024).read_to_end(&mut b).ok()?;
        end = String::from_utf8_lossy(&b).into_owned();
    }
    let last_prompt = end.lines().rev().chain(text.lines().rev()).filter(asked).find_map(|l| said(record(l)?));
    Some(Conversation {
        id,
        path: path.to_path_buf(),
        cwd: s("cwd")?.to_string(),
        title: None,
        prompts: (meta.len() <= n as u64).then(|| text.lines().filter(asked).count()),
        first_prompt: Some(first_prompt),
        last_prompt,
        modified: meta.modified().ok().and_then(|t| t.duration_since(SystemTime::UNIX_EPOCH).ok()).map_or(0, |d| d.as_secs()),
        size: meta.len(),
        automated: false,
        agent: Agent::ChatGPT,
    })
}

fn read_up_to(file: &mut std::fs::File, buf: &mut [u8]) -> usize {
    let mut n = 0;
    while n < buf.len() {
        match file.read(&mut buf[n..]) {
            Ok(0) | Err(_) => break,
            Ok(k) => n += k,
        }
    }
    n
}

/// Claude stores a conversation under its START folder, encoded (`encode_dir`),
/// and `claude --resume` only finds it from that folder. Later `cwd` values can
/// differ (the session cd'd elsewhere; one started at home was once
/// resumed in a project and lost its memory folder). So prefer a
/// `cwd` that encodes to the directory name, then a real folder found by walking
/// the encoded name, then the first `cwd` seen.
fn pick_cwd(cwds: &[String], first: Option<String>, dir_name: &str) -> String {
    if let Some(c) = cwds.iter().find(|c| encode_dir(c) == dir_name) {
        return c.clone();
    }
    if let Some(p) = resolve_dir(dir_name) {
        return p;
    }
    first.unwrap_or_else(|| decode_dir(dir_name))
}

/// `/home/a/x.y` -> `-home-a-x-y` (every non-alphanumeric char becomes `-`).
pub fn encode_dir(path: &str) -> String {
    path.chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '-' }).collect()
}

/// Find an existing folder whose encoding is `name`, walking the filesystem
/// (the dashes are ambiguous: `-a-b-c` may be /a/b-c, /a.b/c, ...).
fn resolve_dir(name: &str) -> Option<String> {
    fn walk(dir: &std::path::Path, rest: &str, depth: usize) -> Option<String> {
        if rest.is_empty() {
            return Some(dir.to_string_lossy().into_owned());
        }
        if depth > 24 {
            return None;
        }
        let rest = rest.strip_prefix('-')?;
        let mut entries: Vec<_> = std::fs::read_dir(dir).ok()?.flatten().collect();
        // Longest names first, so `notes-app` beats `notes` when both exist.
        entries.sort_by_key(|e| std::cmp::Reverse(e.file_name().len()));
        for e in entries {
            let n = e.file_name().to_string_lossy().into_owned();
            let enc = encode_dir(&n);
            if !enc.is_empty() && rest.starts_with(&enc) && e.path().is_dir() {
                let after = &rest[enc.len()..];
                if (after.is_empty() || after.starts_with('-'))
                    && let Some(p) = walk(&e.path(), after, depth + 1)
                {
                    return Some(p);
                }
            }
        }
        None
    }
    if name.is_empty() {
        return None;
    }
    walk(std::path::Path::new("/"), name, 0)
}

/// Claude encodes `/home/a/x.y` as `-home-a-x-y`; the dashes are ambiguous, so
/// this is only a fallback when no line carries `cwd`.
fn decode_dir(name: &str) -> String {
    name.replace('-', "/")
}

#[derive(Default)]
struct Scan {
    cwd: Option<String>,
    /// Every distinct `cwd` seen (a session can `cd` around; only the start
    /// folder can resume it, see `pick_cwd`).
    cwds: Vec<String>,
    custom_title: Option<String>,
    ai_title: Option<String>,
    first_prompt: Option<String>,
    first_command: Option<String>,
    last_prompt: Option<String>,
    counted: usize,
    prompts: Option<usize>,
    automated: bool,
}

impl Scan {
    /// Parse the complete lines in `bytes` (a partial first/last line fails to
    /// parse and is skipped). `count` = count typed prompts too.
    fn feed(&mut self, bytes: &[u8], count: bool) {
        for line in bytes.split(|b| *b == b'\n') {
            // Cheap filter before parsing: most lines are tool output.
            let interesting = contains(line, b"\"type\":\"user\"")
                || contains(line, b"itle\"")
                || contains(line, b"\"last-prompt\"")
                || contains(line, b"\"cwd\"");
            if !interesting {
                continue;
            }
            let Ok(v) = serde_json::from_slice::<Value>(line) else { continue };
            if let Some(c) = v.get("cwd").and_then(Value::as_str)
                && !c.is_empty()
            {
                if self.cwd.is_none() {
                    self.cwd = Some(c.to_string());
                }
                if !self.cwds.iter().any(|x| x == c) && self.cwds.len() < 32 {
                    self.cwds.push(c.to_string());
                }
            }
            match v.get("type").and_then(Value::as_str) {
                Some("custom-title") => set(&mut self.custom_title, v.get("customTitle")),
                Some("ai-title") => set(&mut self.ai_title, v.get("aiTitle")),
                Some("last-prompt") => set(&mut self.last_prompt, v.get("lastPrompt")),
                Some("user") => {
                    if v.get("isMeta").and_then(Value::as_bool) == Some(true)
                        || v.get("isSidechain").and_then(Value::as_bool) == Some(true)
                    {
                        continue;
                    }
                    if v.get("entrypoint").and_then(Value::as_str).is_some_and(|e| e.starts_with("sdk")) {
                        self.automated = true;
                    }
                    let Some(text) = user_text(&v) else { continue };
                    match classify(&text) {
                        Prompt::Typed(p) => {
                            if count {
                                self.counted += 1;
                            }
                            if self.first_prompt.is_none() {
                                self.first_prompt = Some(p);
                            }
                        }
                        Prompt::Command(c) => {
                            if count {
                                self.counted += 1;
                            }
                            if self.first_command.is_none() {
                                self.first_command = Some(c);
                            }
                        }
                        Prompt::Noise => {}
                    }
                }
                _ => {}
            }
        }
    }
}

fn set(slot: &mut Option<String>, v: Option<&Value>) {
    if let Some(s) = v.and_then(Value::as_str).map(one_line).filter(|s| !s.is_empty()) {
        *slot = Some(s);
    }
}

/// The text of a user line: a plain string, or the `text` parts of an array
/// (tool results are not prompts).
fn user_text(v: &Value) -> Option<String> {
    let content = v.get("message")?.get("content")?;
    if let Some(s) = content.as_str() {
        return Some(s.to_string());
    }
    let parts: Vec<&str> = content
        .as_array()?
        .iter()
        .filter(|p| p.get("type").and_then(Value::as_str) == Some("text"))
        .filter_map(|p| p.get("text").and_then(Value::as_str))
        .collect();
    (!parts.is_empty()).then(|| parts.join(" "))
}

enum Prompt {
    Typed(String),
    /// A slash command, e.g. `/review` (used as a label only if nothing was typed).
    Command(String),
    Noise,
}

fn classify(text: &str) -> Prompt {
    let t = text.trim();
    if let Some(rest) = t.strip_prefix("<command-name>") {
        let name = rest.split("</command-name>").next().unwrap_or("").trim();
        let args = t
            .split("<command-args>")
            .nth(1)
            .and_then(|a| a.split("</command-args>").next())
            .unwrap_or("")
            .trim();
        // Housekeeping commands say nothing about the conversation.
        const NOISE: [&str; 6] = ["/exit", "/quit", "/clear", "/login", "/logout", "/resume"];
        return if name.is_empty() || NOISE.contains(&name) { Prompt::Noise } else { Prompt::Command(one_line(&format!("{name} {args}"))) };
    }
    if t.is_empty()
        || t.starts_with('<')
        || t.starts_with("Caveat:")
        || t.starts_with("[Request interrupted")
        || t.starts_with("This session is being continued")
    {
        return Prompt::Noise;
    }
    Prompt::Typed(one_line(t))
}

/// Collapse whitespace and cap the length (labels are one line).
fn one_line(s: &str) -> String {
    let joined = s.split_whitespace().collect::<Vec<_>>().join(" ");
    if joined.chars().count() > 200 { joined.chars().take(199).collect::<String>() + "…" } else { joined }
}

fn contains(hay: &[u8], needle: &[u8]) -> bool {
    hay.windows(needle.len()).any(|w| w == needle)
}

/// A free session name for a resumed conversation: the project folder name
/// (cleaned), with `-2`, `-3`… when taken.
pub fn session_name_for(folder: &str, taken: &[&str]) -> String {
    let base: String = folder
        .trim_end_matches('/')
        .rsplit('/')
        .next()
        .unwrap_or("")
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() || "-_.".contains(c) { c } else { '-' })
        .take(34)
        .collect();
    let base = if base.trim_matches(['-', '.']).is_empty() { "resumed".to_string() } else { base };
    if !taken.contains(&base.as_str()) {
        return base;
    }
    (2..).map(|n| format!("{base}-{n}")).find(|n| !taken.contains(&n.as_str())).unwrap()
}

/// "just now", "5 min ago", "3 h ago", "yesterday", "4 days ago", "3 weeks ago", "2 months ago".
pub fn relative_time(secs_ago: u64) -> String {
    let m = secs_ago / 60;
    let h = m / 60;
    let d = h / 24;
    match () {
        _ if secs_ago < 60 => "just now".into(),
        _ if m < 60 => format!("{m} min ago"),
        _ if h < 24 => format!("{h} h ago"),
        _ if d == 1 => "yesterday".into(),
        _ if d < 14 => format!("{d} days ago"),
        _ if d < 60 => format!("{} weeks ago", d / 7),
        _ => format!("{} months ago", d / 30),
    }
}

/// Seconds since `unix` (0 if in the future).
pub fn ago(unix: u64) -> u64 {
    let now = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    now.saturating_sub(unix)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::proto::Status;

    fn fixtures() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/projects")
    }

    #[test]
    fn codex_conversations_are_found_and_helpers_are_not() {
        let dir = std::env::temp_dir().join(format!("marigold-codex-past-{}", std::process::id()));
        let day = dir.join("2027/01/02");
        std::fs::create_dir_all(&day).unwrap();
        let real = include_str!("../tests/fixtures/codex/rollout.jsonl");
        let id = "01a2d612-aaaa-7171-b25a-000000000001";
        std::fs::write(day.join(format!("rollout-2027-01-02T12-00-00-{id}.jsonl")), real).unwrap();
        std::fs::write(day.join("rollout-2027-01-02T12-00-01-b.jsonl"), real.replace("\"thread_source\": \"user\"", "\"thread_source\": \"subagent\"")).unwrap();
        std::fs::write(day.join("rollout-2027-01-02T12-00-02-c.jsonl"), real.lines().next().unwrap()).unwrap();
        std::fs::write(day.join("rollout-2027-01-02T12-00-03-d.jsonl"), "{\"half").unwrap();
        let got = codex_scan(&dir);
        assert_eq!(got.len(), 1, "a helper's, an empty one and a broken one are left out");
        let c = &got[0];
        assert_eq!((c.id.as_str(), c.cwd.as_str(), c.agent, c.prompts), (id, "/home/ana/notes", Agent::ChatGPT, Some(2)));
        assert_eq!((c.label(), c.last_prompt.as_deref()), ("Make a list", Some("And now this")));
        let s = SessionInfo { argv: Agent::ChatGPT.argv(Some(id)), ..Default::default() };
        assert!(c.live_in(std::slice::from_ref(&s)).is_some());
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn plain_conversation() {
        let c = parse_file(&fixtures().join("-home-u-Projects-bridge-calc/aaaa-1111.jsonl")).unwrap();
        assert_eq!(c.id, "aaaa-1111");
        assert_eq!(c.cwd, "/home/u/Projects/bridge-calc");
        assert_eq!(c.project(), "bridge-calc");
        // Meta lines, tool results and <command> wrappers are not prompts.
        assert_eq!(c.first_prompt.as_deref(), Some("fix the failing beam test please"));
        assert_eq!(c.title, None);
        assert_eq!(c.label(), "fix the failing beam test please");
        assert_eq!(c.prompts, Some(2));
        assert_eq!(c.last_prompt.as_deref(), Some("and run clippy"));
    }

    #[test]
    fn custom_title_beats_ai_title_and_text_parts_count() {
        let c = parse_file(&fixtures().join("-home-u-notes/bbbb-2222.jsonl")).unwrap();
        assert_eq!(c.title.as_deref(), Some("Photo Website"));
        assert_eq!(c.label(), "Photo Website");
        assert_eq!(c.first_prompt.as_deref(), Some("make the site anonymous"));
        assert_eq!(c.cwd, "/home/u/notes");
    }

    #[test]
    fn start_folder_wins_over_later_cd() {
        let cwds = vec!["/home/u/Projects/app".to_string(), "/home/u".to_string()];
        // Stored under the home folder's encoding: pick /home/u even though the
        // first cwd we happened to read is the later one.
        assert_eq!(pick_cwd(&cwds, Some(cwds[0].clone()), "-home-u"), "/home/u");
        assert_eq!(encode_dir("/home/u/x.y_z"), "-home-u-x-y-z");
    }

    #[test]
    fn resolve_dir_walks_ambiguous_dashes() {
        let base = std::env::temp_dir().join(format!("marigold-res-{}", std::process::id()));
        std::fs::create_dir_all(base.join("my-proj/sub")).unwrap();
        let enc = encode_dir(&base.join("my-proj/sub").to_string_lossy());
        assert_eq!(resolve_dir(&enc).unwrap(), base.join("my-proj/sub").to_string_lossy());
        std::fs::remove_dir_all(&base).ok();
    }

    #[test]
    fn slash_command_only_and_missing_cwd() {
        let c = parse_file(&fixtures().join("-home-u-x/cccc-3333.jsonl")).unwrap();
        assert_eq!(c.first_prompt.as_deref(), Some("/review src/main.rs"));
        // No cwd field anywhere: fall back to the decoded folder name.
        assert_eq!(c.cwd, "/home/u/x");
    }

    #[test]
    fn a_second_look_reads_only_what_changed() {
        let root = std::env::temp_dir().join(format!("marigold-known-{}", std::process::id()));
        let dir = root.join("-home-a");
        std::fs::create_dir_all(&dir).unwrap();
        let line = |t: &str, e: &str| format!("{}\n", serde_json::json!({"type": "user", "cwd": "/home/a", "entrypoint": e, "message": {"content": t}}));
        for i in 0..20 {
            std::fs::write(dir.join(format!("{i}.jsonl")), line(&format!("prompt {i}"), if i < 5 { "cli" } else { "sdk-ts" }) + &"x".repeat(100_000)).unwrap();
        }
        let mut known = Known::default();
        assert_eq!(known.scan(&root).len(), 5);
        // Broken in place, same size and time: it isn't read again, so nobody notices.
        let p = dir.join("0.jsonl");
        let (at, size) = std::fs::metadata(&p).map(|m| (m.modified().unwrap(), m.len())).unwrap();
        std::fs::write(&p, "y".repeat(size as usize)).unwrap();
        std::fs::File::options().write(true).open(&p).unwrap().set_modified(at).unwrap();
        std::fs::write(dir.join("1.jsonl"), line("another", "cli")).unwrap();
        std::fs::remove_file(dir.join("2.jsonl")).unwrap();
        let mut said: Vec<_> = known.scan(&root).into_iter().map(|c| c.first_prompt.unwrap()).collect();
        said.sort();
        assert_eq!(said, ["another", "prompt 0", "prompt 3", "prompt 4"]);
        std::fs::remove_dir_all(&root).unwrap();
    }

    /// The Gemini conversations on this computer, as Resume lists them.
    #[test]
    #[ignore]
    fn agy_conversations_here() {
        let all = agy_scan(&agy_history(), &crate::transcript::agy_brain());
        for c in &all {
            println!("{} {} prompts={:?} modified={} first={} chars", &c.id[..8], c.project(), c.prompts, c.modified, c.first_prompt.as_deref().map_or(0, |p| p.chars().count()));
        }
        assert!(!all.is_empty());
    }

    #[test]
    fn gemini_conversations_come_from_agys_history() {
        let dir = std::env::temp_dir().join(format!("marigold-agy-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let history = dir.join("history.jsonl");
        std::fs::write(&history, [
            r#"{"display":"/quit","timestamp":"1000","workspace":"/home/u","type":"slash_command"}"#,
            r#"{"display":"one-off","timestamp":"2000","workspace":"/home/u"}"#,
            r#"{"display":"/model","timestamp":"2500000","workspace":"/home/u/a","conversationId":"aaa-1","type":"slash_command"}"#,
            r#"{"display":"Fix the build","timestamp":"3000000","workspace":"/home/u/a","conversationId":"aaa-1"}"#,
            r#"{"display":"Ask me first","timestamp":"4000000","workspace":"/home/u/b","conversationId":"bbb-2"}"#,
            r#"{"display":"And the tests","timestamp":"5000000","workspace":"/home/u/a","conversationId":"aaa-1"}"#,
            r#"{"display":"gone","timestamp":"6000000","workspace":"/home/u/c","conversationId":"ccc-3"}"#,
            r#"{"display":"sly","timestamp":"7000000","workspace":"/home/u/c","conversationId":"../../x"}"#,
            r#"{"display":"Only this","timestamp":"8000000","workspace":"/home/u/d"}"#,
            "not json",
        ].join("\n")).unwrap();
        let file = |id: &str| crate::transcript::agy_file_in(&dir, id);
        // The last three aren't in the history by their id: one message, which is; a one-off (`agy -p`); a subagent.
        for (id, first) in [
            ("aaa-1", "{}"), ("bbb-2", "{}"),
            ("ddd-4", r#"{"type":"USER_INPUT","created_at":"1970-01-01T02:13:21Z","content":"<USER_REQUEST>\nOnly this\n</USER_REQUEST>"}"#),
            ("eee-5", r#"{"type":"USER_INPUT","created_at":"1970-01-01T05:00:00Z","content":"<USER_REQUEST>\nOnly this\n</USER_REQUEST>"}"#),
            ("fff-6", r#"{"type":"SYSTEM_MESSAGE","created_at":"1970-01-01T02:13:21Z","content":"Only this"}"#),
        ] {
            std::fs::create_dir_all(file(id).parent().unwrap()).unwrap();
            std::fs::write(file(id), first).unwrap();
        }
        // Written long ago: the prompts say when.
        for id in ["aaa-1", "bbb-2", "ddd-4"] {
            std::fs::File::options().write(true).open(file(id)).unwrap().set_modified(SystemTime::UNIX_EPOCH).unwrap();
        }
        let got = agy_scan(&history, &dir);
        let seen: Vec<_> = got.iter().map(|c| (c.id.as_str(), c.cwd.as_str(), c.first_prompt.as_deref(), c.last_prompt.as_deref(), c.prompts, c.modified)).collect();
        assert_eq!(seen, [("ddd-4", "/home/u/d", Some("Only this"), Some("Only this"), Some(1), 8000), ("aaa-1", "/home/u/a", Some("Fix the build"), Some("And the tests"), Some(2), 5000), ("bbb-2", "/home/u/b", Some("Ask me first"), Some("Ask me first"), Some(1), 4000)]);
        assert!(got.iter().all(|c| c.agent == Agent::Gemini));
        assert!(agy_scan(&dir.join("none.jsonl"), &dir).is_empty());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn scan_skips_empty_files_and_sorts_newest_first() {
        let all = scan(&fixtures());
        let ids: Vec<&str> = all.iter().map(|c| c.id.as_str()).collect();
        assert!(!ids.contains(&"dddd-empty"), "a file with no prompt is skipped: {ids:?}");
        assert!(!ids.contains(&"eeee-sdk"), "SDK-driven conversations are skipped: {ids:?}");
        assert_eq!(all.len(), 3);
        assert!(all.windows(2).all(|w| w[0].modified >= w[1].modified));
    }

    #[test]
    fn big_file_reads_head_and_tail_only() {
        let dir = std::env::temp_dir().join(format!("marigold-history-{}", std::process::id())).join("-tmp-big");
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("big-1.jsonl");
        let mut s = String::new();
        s.push_str(r#"{"type":"user","cwd":"/tmp/big","message":{"role":"user","content":"start here"}}"#);
        s.push('\n');
        let filler = format!("{{\"type\":\"assistant\",\"message\":{{\"content\":\"{}\"}}}}\n", "x".repeat(1000));
        while s.len() < (COUNT_LIMIT as usize) + 4096 {
            s.push_str(&filler);
        }
        s.push_str(r#"{"type":"ai-title","aiTitle":"Big job","sessionId":"big-1"}"#);
        s.push('\n');
        std::fs::write(&path, s).unwrap();
        let c = parse_file(&path).unwrap();
        assert_eq!(c.first_prompt.as_deref(), Some("start here"));
        assert_eq!(c.title.as_deref(), Some("Big job"));
        assert_eq!(c.prompts, None, "too big to count");
        let _ = std::fs::remove_dir_all(dir.parent().unwrap());
    }

    #[test]
    fn search_and_live_session() {
        let c = parse_file(&fixtures().join("-home-u-Projects-bridge-calc/aaaa-1111.jsonl")).unwrap();
        assert!(c.matches("beam FAILING"));
        assert!(c.matches("projects/bridge"));
        assert!(!c.matches("shopfront"));
        let mut s = SessionInfo {
            name: "bridge-calc".into(),
            cwd: c.cwd.clone(),
            argv: vec!["claude".into(), "--name".into(), "bridge-calc".into(), "--resume".into(), "aaaa-1111".into()],
            pid: Some(1),
            status: Status::Idle,
            activity: String::new(),
            created: 0,
            quiet_secs: 0,
            exit_code: None,
            attached: 0,
            note: String::new(),
            doing: None,
            since_ms: None,
            live: false,
            tool: None,
            agents: Vec::new(),
            workflows: Vec::new(),
            jobs: Vec::new(),
        };
        assert_eq!(c.live_in(std::slice::from_ref(&s)).map(|s| s.name.as_str()), Some("bridge-calc"));
        s.status = Status::Exited;
        assert!(c.live_in(&[s]).is_none(), "an exited session is not live");
    }

    #[test]
    fn names_and_times() {
        assert_eq!(session_name_for("/home/u/Projects/bridge-calc", &[]), "bridge-calc");
        assert_eq!(session_name_for("/home/u/My Server/", &["My-Server"]), "My-Server-2");
        assert_eq!(session_name_for("/", &[]), "resumed");
        assert!(proto::valid_name(&session_name_for("/home/u/ünï côde", &[])));
        assert_eq!(relative_time(5), "just now");
        assert_eq!(relative_time(5 * 60), "5 min ago");
        assert_eq!(relative_time(3 * 3600), "3 h ago");
        assert_eq!(relative_time(30 * 3600), "yesterday");
        assert_eq!(relative_time(4 * 86400), "4 days ago");
    }
}
