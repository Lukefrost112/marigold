//! A Claude Code conversation, read from its transcript file (one JSON record
//! per line): prompts, replies, tool calls paired with their results.
//!
//! The format is Claude Code's own and can change in any release, so parsing is
//! defensive: unknown records are skipped, a half-written last line is ignored,
//! and long texts are cut to [`KEEP_CHARS`]. Nothing here logs or sends contents.

use serde::Serialize;
use serde_json::Value;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use crate::proto::SubAgent;

/// Longest text kept per item (prompt, reply, tool result); the rest is cut.
pub const KEEP_CHARS: usize = 16_000;

/// One thing the panel shows.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Item {
    /// The task the agent was given (its first user message).
    Prompt(Said),
    /// A later message to the agent (from the main session, a notification).
    Message(Said),
    /// The agent's own words.
    Reply(Text),
    /// A tool call, with its result once it came back.
    Tool(ToolCall),
    /// A short system note ("[Request interrupted by user]").
    Note(Text),
    /// It asked the stronger model that watches over it.
    Advice(Advice),
}

/// A message, and the pictures that came with it (their paths).
#[derive(Debug, Clone, PartialEq, Default, Serialize)]
pub struct Said {
    #[serde(flatten)]
    pub text: Text,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub pics: Vec<String>,
}

/// A question to the advisor. One that is asked beside other tools waits for them and is then asked again: the first
/// never gets an answer.
#[derive(Debug, Clone, PartialEq, Default, Serialize)]
pub struct Advice {
    /// Its model, as Claude Code writes it down.
    pub model: Option<String>,
    pub since_ms: u64,
    /// When it was over.
    pub until_ms: Option<u64>,
    pub failed: bool,
    /// What it said. Claude Code keeps most of them encrypted: then there is none.
    pub text: Option<Text>,
}

/// Text cut to [`KEEP_CHARS`]; `cut` says whether anything was dropped.
#[derive(Debug, Clone, PartialEq, Default, Serialize)]
pub struct Text {
    pub text: String,
    pub cut: bool,
}

impl Text {
    pub fn new(s: &str) -> Self {
        match s.char_indices().nth(KEEP_CHARS) {
            Some((i, _)) => Text { text: s[..i].to_string(), cut: true },
            None => Text { text: s.to_string(), cut: false },
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ToolCall {
    pub id: String,
    /// The tool's name as Claude Code has it (`Bash`, `mcp__server__tool`).
    pub name: String,
    /// One line about the input: the command, file name, pattern, URL…
    pub summary: String,
    /// What it was asked to do, in full: the command, the change as `-`/`+`
    /// lines, or the input as JSON.
    pub detail: Text,
    /// The files it is about, as the session names them.
    pub files: Vec<String>,
    /// Something made to be looked at: a published page, files sent to the person.
    pub made: Option<Made>,
    pub result: Option<ToolResult>,
}

/// What a tool call put in front of the person (its files are in [`ToolCall::files`]).
#[derive(Debug, Clone, PartialEq, Default, Serialize)]
pub struct Made {
    pub title: String,
    /// Where it was published, once the result says so.
    pub url: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize)]
pub struct ToolResult {
    pub text: Text,
    pub error: bool,
    /// Images in the result (shown as a count, never drawn).
    pub images: usize,
}

/// The parsed conversation so far.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Transcript {
    pub items: Vec<Item>,
    /// Tool-use id → index in `items` (to attach results).
    open: HashMap<String, usize>,
    /// Unix ms of the first and last record with a timestamp.
    pub first_ms: Option<u64>,
    pub last_ms: Option<u64>,
    /// The model of its last answer, as Claude Code writes it down ("claude-opus-5-5").
    pub model: Option<String>,
    /// Lines that were not JSON (only the half-written last one, normally).
    pub bad_lines: usize,
}

/// The words of a queued message a person sent (`queued_command`); not another agent's, and not a task's note.
fn taken_in(a: &Value) -> Option<String> {
    let is = |v: Option<&Value>, want: &str| v.and_then(Value::as_str) == Some(want);
    if !is(a.get("type"), "queued_command") || !is(a.get("commandMode"), "prompt") || !is(a.get("origin").and_then(|o| o.get("kind")), "human") {
        return None;
    }
    match a.get("prompt")? {
        Value::String(s) => Some(s.clone()),
        Value::Array(blocks) => Some(blocks.iter().filter_map(|b| b.get("text")?.as_str()).collect::<Vec<_>>().join("\n")),
        _ => None,
    }
}

impl Transcript {
    pub fn from_text(text: &str) -> Self {
        let mut t = Transcript::default();
        for line in text.lines() {
            t.push_line(line);
        }
        t
    }

    /// Number of tool calls so far.
    pub fn tool_calls(&self) -> usize {
        self.items.iter().filter(|i| matches!(i, Item::Tool(_))).count()
    }

    /// Add one JSONL line. Returns true when it changed what is shown.
    pub fn push_line(&mut self, line: &str) -> bool {
        let line = line.trim();
        if line.is_empty() {
            return false;
        }
        let Ok(v) = serde_json::from_str::<Value>(line) else {
            self.bad_lines += 1;
            return false;
        };
        if let Some(ms) = v.get("timestamp").and_then(Value::as_str).and_then(parse_iso_ms) {
            self.first_ms.get_or_insert(ms);
            self.last_ms = Some(self.last_ms.map_or(ms, |l| l.max(ms)));
        }
        let kind = v.get("type").and_then(Value::as_str).unwrap_or("");
        let content = v.get("message").and_then(|m| m.get("content"));
        let before = (self.items.len(), self.results());
        // "<synthetic>": Claude Code's own words, an error for one.
        if kind == "assistant" && let Some(m) = v.get("message").and_then(|m| m.get("model")).and_then(Value::as_str).filter(|m| !m.starts_with('<')) && self.model.as_deref() != Some(m) {
            self.model = Some(m.into());
        }
        match (kind, content) {
            // What Claude Code wrote down to continue a conversation that got too long: not something a person said.
            ("user", _) if v.get("isCompactSummary").and_then(Value::as_bool) == Some(true) => {
                self.items.push(Item::Note(Text::new("Earlier conversation summarised")));
            }
            // Where the pictures of the message before it are kept.
            ("user", Some(Value::Array(b))) if v.get("isMeta").and_then(Value::as_bool) == Some(true) => {
                let paths = b.iter().filter_map(|b| b.get("text")?.as_str()?.strip_prefix("[Image: source: ")?.strip_suffix(']'));
                self.pictures(paths.map(String::from).collect());
            }
            ("user", Some(c)) if !v.get("isMeta").and_then(Value::as_bool).unwrap_or(false) => self.user(c),
            ("assistant", Some(c)) => self.assistant(c, &v),
            // Most slash commands, and what they say.
            ("system", _) => {
                let said = v.get("content").and_then(Value::as_str).unwrap_or("");
                match v.get("subtype").and_then(Value::as_str) {
                    Some("local_command") => self.user_text(said),
                    // "/remote-control is active", with its link: comes after that command's empty output.
                    Some("bridge_status") => self.user_text(&format!("<local-command-stdout>{said}</local-command-stdout>")),
                    // The only trace of a command that doesn't exist.
                    Some("informational") if let Some(cmd) = said.strip_prefix("Unknown command: ") => {
                        self.user_text(&format!("<command-name>{cmd}</command-name>"));
                        self.user_text("<local-command-stdout>Unknown command</local-command-stdout>");
                    }
                    _ => {}
                }
            }
            // A message sent while Claude worked, taken in between two tool calls: this is its only record.
            ("attachment", _) => {
                if let Some(text) = v.get("attachment").and_then(taken_in) {
                    let said = self.items.len();
                    self.user_text(&text);
                    if said < self.items.len() {
                        let paths = v["attachment"]["inlinedImagePaths"].as_array().into_iter().flatten();
                        self.pictures(paths.filter_map(|p| p.as_str().map(String::from)).collect());
                    }
                }
            }
            _ => {}
        }
        before != (self.items.len(), self.results())
    }

    /// What came to items that were there already.
    fn results(&self) -> usize {
        let came = |i: &Item| match i {
            Item::Tool(ToolCall { result: Some(_), .. }) | Item::Advice(Advice { until_ms: Some(_), .. }) => 1,
            Item::Prompt(s) | Item::Message(s) => s.pics.len(),
            _ => 0,
        };
        self.items.iter().map(came).sum()
    }

    fn pictures(&mut self, paths: Vec<String>) {
        if let Some(Item::Prompt(s) | Item::Message(s)) = self.items.last_mut() {
            s.pics.extend(paths);
        }
    }

    fn user_text(&mut self, s: &str) {
        let trimmed = s.trim();
        if trimmed.is_empty() || trimmed.starts_with("<system-reminder") || trimmed.starts_with("[Image: ") {
            return;
        }
        if trimmed.starts_with("[Request interrupted") {
            self.items.push(Item::Note(Text::new(&crate::live::first_line(trimmed.trim_matches(['[', ']']), 80))));
        } else if self.items.is_empty() {
            self.items.push(Item::Prompt(Said { text: Text::new(trimmed), pics: Vec::new() }));
        } else {
            self.items.push(Item::Message(Said { text: Text::new(trimmed), pics: Vec::new() }));
        }
    }

    fn user(&mut self, c: &Value) {
        match c {
            Value::String(s) => self.user_text(s),
            Value::Array(blocks) => {
                for b in blocks {
                    match b.get("type").and_then(Value::as_str) {
                        Some("text") => self.user_text(b.get("text").and_then(Value::as_str).unwrap_or("")),
                        Some("tool_result") => self.tool_result(b),
                        _ => {}
                    }
                }
            }
            _ => {}
        }
    }

    fn assistant(&mut self, c: &Value, record: &Value) {
        let at = || record.get("timestamp").and_then(Value::as_str).and_then(parse_iso_ms);
        let blocks: &[Value] = match c {
            Value::Array(b) => b,
            Value::String(s) => {
                if !s.trim().is_empty() {
                    self.items.push(Item::Reply(Text::new(s.trim())));
                }
                return;
            }
            _ => return,
        };
        for b in blocks {
            match b.get("type").and_then(Value::as_str) {
                Some("text") => {
                    let s = b.get("text").and_then(Value::as_str).unwrap_or("").trim();
                    if !s.is_empty() {
                        self.items.push(Item::Reply(Text::new(s)));
                    }
                }
                Some("tool_use") => {
                    let id = b.get("id").and_then(Value::as_str).unwrap_or("").to_string();
                    let name = b.get("name").and_then(Value::as_str).unwrap_or("tool").to_string();
                    let input = b.get("input").unwrap_or(&Value::Null);
                    // Its line in the sidebar is there already: not one more step to read.
                    if name == "Bash" && input.get("command").and_then(Value::as_str).is_some_and(crate::doing::only) {
                        continue;
                    }
                    let summary = summarize(&name, input);
                    let detail = Text::new(&detail(input));
                    // The same block twice (a record written again): keep one.
                    if !id.is_empty() && self.open.contains_key(&id) {
                        continue;
                    }
                    if !id.is_empty() {
                        self.open.insert(id.clone(), self.items.len());
                    }
                    let (files, made) = outputs(&name, input);
                    self.items.push(Item::Tool(ToolCall { id, name, summary, detail, files, made, result: None }));
                }
                // The advisor runs at Anthropic: other blocks than a tool of this computer.
                Some("server_tool_use") if b.get("name").and_then(Value::as_str) == Some("advisor") => {
                    let id = b.get("id").and_then(Value::as_str).unwrap_or("");
                    if self.open.contains_key(id) {
                        continue;
                    }
                    self.open.insert(id.to_string(), self.items.len());
                    let model = record.get("advisorModel").and_then(Value::as_str).map(str::to_owned);
                    self.items.push(Item::Advice(Advice { model, since_ms: at().unwrap_or(0), ..Default::default() }));
                }
                Some("advisor_tool_result") => {
                    let i = b.get("tool_use_id").and_then(Value::as_str).and_then(|id| self.open.get(id)).copied();
                    if let Some(Item::Advice(a)) = i.and_then(|i| self.items.get_mut(i)) {
                        let c = b.get("content");
                        a.until_ms = Some(at().unwrap_or(a.since_ms));
                        a.failed = c.and_then(|c| c.get("type")).and_then(Value::as_str).is_some_and(|t| t.ends_with("_error"));
                        a.text = c.and_then(|c| c.get("text")).and_then(Value::as_str).map(|s| Text::new(s.trim()));
                    }
                }
                // Thinking (its text is not stored), images, anything new: skipped.
                _ => {}
            }
        }
    }

    fn tool_result(&mut self, b: &Value) {
        let Some(id) = b.get("tool_use_id").and_then(Value::as_str) else { return };
        let Some(&i) = self.open.get(id) else { return };
        let mut text = String::new();
        let mut images = 0;
        match b.get("content") {
            Some(Value::String(s)) => text.push_str(s),
            Some(Value::Array(parts)) => {
                for p in parts {
                    match p.get("type").and_then(Value::as_str) {
                        Some("text") => {
                            if !text.is_empty() {
                                text.push('\n');
                            }
                            text.push_str(p.get("text").and_then(Value::as_str).unwrap_or(""));
                        }
                        Some("image") => images += 1,
                        _ => {}
                    }
                }
            }
            _ => {}
        }
        let error = b.get("is_error").and_then(Value::as_bool).unwrap_or(false);
        if let Some(Item::Tool(t)) = self.items.get_mut(i) {
            if error {
                t.made = None; // refused or failed: nothing was made
            } else if let Some(m) = &mut t.made {
                m.url = artifact_url(&text);
            }
            t.result = Some(ToolResult { text: Text::new(text.trim_end()), error, images });
        }
    }
}

/// The files a tool call is about, and what it shows the person.
fn outputs(tool: &str, input: &Value) -> (Vec<String>, Option<Made>) {
    let s = |k: &str| input.get(k).and_then(Value::as_str);
    let list = |k: &str| input.get(k).and_then(Value::as_array).map(Vec::as_slice).unwrap_or_default();
    let title = || s("title").or_else(|| s("artifact_title")).unwrap_or("").to_string();
    match tool.rsplit("__").next().unwrap_or(tool) {
        "Artifact" => match s("file_path") {
            Some(p) => (vec![p.to_string()], Some(Made { title: title(), url: None })),
            None => (Vec::new(), None),
        },
        "publish_files" if tool.starts_with("mcp__") => {
            let page = list("files").iter().find(|f| f.get("as").and_then(Value::as_str) == Some("index.html"));
            match page.and_then(|f| f.get("path")).and_then(Value::as_str) {
                Some(p) => (vec![p.to_string()], Some(Made { title: title(), url: None })),
                None => (Vec::new(), None),
            }
        }
        "SendUserFile" => {
            let files: Vec<String> = list("files").iter().filter_map(Value::as_str).map(str::to_owned).collect();
            let made = (!files.is_empty()).then(Made::default);
            (files, made)
        }
        _ => (s("file_path").or_else(|| s("notebook_path")).map(str::to_owned).into_iter().collect(), None),
    }
}

/// The first claude.ai artifact link in a tool's answer.
fn artifact_url(text: &str) -> Option<String> {
    const BASE: &str = "https://claude.ai/artifact/";
    let rest = &text[text.find(BASE)? + BASE.len()..];
    let id: String = rest.chars().take_while(|c| c.is_ascii_alphanumeric() || *c == '-').collect();
    (!id.is_empty()).then(|| format!("{BASE}{id}"))
}

/// A tool call's input in full, as a person would read it.
fn detail(input: &Value) -> String {
    let s = |k: &str| input.get(k).and_then(Value::as_str);
    let signed = |sign: char, text: &str| text.lines().map(|l| format!("{sign}{l}\n")).collect::<String>();
    if let Some(c) = s("command") {
        c.to_string()
    } else if let (Some(old), Some(new)) = (s("old_string"), s("new_string")) {
        signed('-', old) + &signed('+', new)
    } else if let (Some(_), Some(text)) = (s("file_path"), s("content")) {
        signed('+', text)
    } else if input.as_object().is_none_or(|o| o.is_empty()) {
        String::new()
    } else {
        serde_json::to_string_pretty(input).unwrap_or_default()
    }
}

/// One line about a tool call's input: the usual description (command,
/// file name, pattern, host), else the first telling string field.
pub fn summarize(tool: &str, input: &Value) -> String {
    let d = crate::live::describe_tool(tool, input);
    if !d.is_empty() {
        return d;
    }
    const KEYS: [&str; 12] =
        ["description", "command", "file_path", "path", "pattern", "url", "query", "skill", "prompt", "message", "name", "subject"];
    let pick = KEYS
        .iter()
        .find_map(|k| input.get(*k).and_then(Value::as_str))
        .or_else(|| input.as_object().and_then(|o| o.values().find_map(Value::as_str)))
        .unwrap_or("");
    crate::live::first_line(pick, 80)
}

/// A tool's name for people: `mcp__claude_ai_Notion__notion-fetch` → `notion-fetch`.
pub fn tool_label(name: &str) -> &str {
    if name.starts_with("mcp__") { name.rsplit("__").next().unwrap_or(name) } else { name }
}

/// `2026-11-19T10:11:12.345Z` → Unix ms (UTC only, as Claude Code writes it).
pub fn parse_iso_ms(s: &str) -> Option<u64> {
    let b = s.as_bytes();
    if b.len() < 19 || b[4] != b'-' || b[7] != b'-' || b[10] != b'T' {
        return None;
    }
    let n = |r: std::ops::Range<usize>| s.get(r)?.parse::<i64>().ok();
    let (y, mo, d, h, mi, se) = (n(0..4)?, n(5..7)?, n(8..10)?, n(11..13)?, n(14..16)?, n(17..19)?);
    let ms = if b.get(19) == Some(&b'.') {
        let frac: String = s[20..].chars().take_while(char::is_ascii_digit).take(3).collect();
        format!("{frac:0<3}").parse::<i64>().ok()?
    } else {
        0
    };
    // Days from civil (Howard Hinnant).
    let y2 = if mo <= 2 { y - 1 } else { y };
    let era = y2.div_euclid(400);
    let yoe = y2 - era * 400;
    let doy = (153 * (mo + if mo > 2 { -3 } else { 9 }) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146_097 + doe - 719_468;
    let secs = days * 86_400 + h * 3600 + mi * 60 + se;
    u64::try_from(secs * 1000 + ms).ok()
}

/// Claude Code's project folder name for a working directory: every character
/// that is not a letter or digit becomes `-` (`/home/u/.x` → `-home-u--x`).
pub fn project_slug(cwd: &str) -> String {
    cwd.chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '-' }).collect()
}

/// The transcript of conversation `id` started in `cwd` (it exists only once
/// something was said; `claude --resume` refuses an id without one).
pub fn session_file(cwd: &str, id: &str) -> PathBuf {
    crate::paths::home().join(".claude/projects").join(project_slug(cwd)).join(format!("{id}.jsonl"))
}

/// Splits bytes into complete lines; keeps a half-written last line for later.
#[derive(Debug, Default)]
pub struct LineBuf {
    partial: Vec<u8>,
}

impl LineBuf {
    pub fn push(&mut self, bytes: &[u8]) -> Vec<String> {
        self.partial.extend_from_slice(bytes);
        let Some(end) = self.partial.iter().rposition(|&b| b == b'\n') else { return Vec::new() };
        let rest = self.partial.split_off(end + 1);
        let done = std::mem::replace(&mut self.partial, rest);
        String::from_utf8_lossy(&done).lines().map(str::to_owned).collect()
    }
}

/// What is needed to find an agent's transcript.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Locate {
    pub agent_id: String,
    pub session_id: Option<String>,
    /// The session's folder (for the project slug guess).
    pub cwd: String,
    /// A path a hook gave (tried first).
    pub hint: Option<String>,
}

impl Locate {
    pub fn for_agent(a: &SubAgent, cwd: &str) -> Option<Self> {
        Some(Locate { agent_id: a.id.clone()?, session_id: a.session_id.clone(), cwd: cwd.to_string(), hint: a.transcript.clone() })
    }

    /// The transcript file under `projects` (`~/.claude/projects`): the hook's
    /// path, else `<slug(cwd)>/<session>/subagents/` (or `subagents/workflows/<run>/`), else that folder under any
    /// project (Claude may have started in another folder than the session's).
    pub fn find(&self, projects: &Path) -> Option<PathBuf> {
        // The hook's path is a Linux path; on Windows it is read through \\wsl.localhost.
        if let Some(h) = &self.hint
            && crate::paths::local(h).is_file()
        {
            return Some(crate::paths::local(h));
        }
        let sid = self.session_id.as_deref()?;
        let file = format!("agent-{}.jsonl", self.agent_id);
        let in_session = |session: PathBuf| agent_file_in(&session, &file);
        if let Some(p) = in_session(projects.join(project_slug(&self.cwd)).join(sid)) {
            return Some(p);
        }
        std::fs::read_dir(projects).ok()?.flatten().find_map(|e| in_session(e.path().join(sid)))
    }
}

/// `agent-<id>.jsonl` inside a session's folder: `subagents/` for an Agent
/// call, `subagents/workflows/<run>/` for a workflow's agent.
fn agent_file_in(session: &Path, file: &str) -> Option<PathBuf> {
    let subs = session.join("subagents");
    let plain = subs.join(file);
    if plain.is_file() {
        return Some(plain);
    }
    std::fs::read_dir(subs.join("workflows")).ok()?.flatten().map(|e| e.path().join(file)).find(|p| p.is_file())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn the_advisor_is_asked_and_answers() {
        let mut t = Transcript::default();
        let mut say = |at: u32, b: Value| t.push_line(&json!({"type":"assistant","timestamp":format!("2026-12-21T10:00:{at:02}.000Z"),"advisorModel":"claude-fable-5-2","message":{"content":[b]}}).to_string());
        let ask = |id: &str| json!({"type":"server_tool_use","id":id,"name":"advisor","input":{}});
        assert!(say(1, ask("a")) && !say(1, ask("a")), "written twice is asked once");
        assert!(say(9, json!({"type":"advisor_tool_result","tool_use_id":"a","content":{"type":"advisor_redacted_result","encrypted_content":"x"}})), "the answer is news");
        assert!(say(10, ask("b")) && say(12, json!({"type":"advisor_tool_result","tool_use_id":"b","content":{"type":"advisor_result","text":"Look again."}})));
        assert!(say(13, ask("c")) && say(14, json!({"type":"advisor_tool_result","tool_use_id":"c","content":{"type":"advisor_tool_result_error","error_code":"overloaded"}})));
        let all: Vec<_> = t.items.iter().map(|i| match i { Item::Advice(a) => (a.until_ms.unwrap() - a.since_ms, a.failed, a.text.as_ref().map(|t| t.text.as_str())), _ => panic!("{i:?}") }).collect();
        assert_eq!(all, [(8000, false, None), (2000, false, Some("Look again.")), (1000, true, None)]);
    }
    #[test]
    fn what_a_call_made_is_kept_with_its_files() {
        let call = |name: &str, input: Value, answer: Value, error: bool| {
            let mut t = Transcript::default();
            t.push_line(&json!({"type":"assistant","message":{"content":[{"type":"tool_use","id":"a","name":name,"input":input}]}}).to_string());
            t.push_line(&json!({"type":"user","message":{"content":[{"type":"tool_result","tool_use_id":"a","content":answer,"is_error":error}]}}).to_string());
            let Some(Item::Tool(c)) = t.items.pop() else { panic!("no tool") };
            (c.files, c.made)
        };
        let published = "Published /tmp/a.html at https://claude.ai/artifact/AyUs-9 (Version 1)";
        let made = |title: &str, url: Option<&str>| Some(Made { title: title.into(), url: url.map(str::to_owned) });
        assert_eq!(
            call("Artifact", json!({"file_path":"/tmp/a.html"}), published.into(), false),
            (vec!["/tmp/a.html".into()], made("", Some("https://claude.ai/artifact/AyUs-9")))
        );
        assert_eq!(call("Artifact", json!({"file_path":"/tmp/a.html"}), "no".into(), true).1, None, "refused: nothing made");
        assert_eq!(call("Artifact", json!({"action":"quickstart"}), "".into(), false), (vec![], None));
        let files = json!({"title":"Sheet","files":[{"as":"a.css","path":"/p/a.css"},{"as":"index.html","path":"/p/index.html"}]});
        assert_eq!(call("mcp__claude-artifacts__publish_files", files, "{}".into(), false), (vec!["/p/index.html".into()], made("Sheet", None)));
        assert_eq!(call("SendUserFile", json!({"files":["/a.png","/b.pdf"]}), "ok".into(), false), (vec!["/a.png".into(), "/b.pdf".into()], made("", None)));
        assert_eq!(call("Edit", json!({"file_path":"/x.rs","old_string":"a","new_string":"b"}), "ok".into(), false), (vec!["/x.rs".into()], None));
        assert_eq!(call("Bash", json!({"command":"ls"}), "ok".into(), false), (vec![], None));
    }
    #[test]
    fn the_file_is_found_by_hint_slug_or_search() {
        let root = std::env::temp_dir().join(format!("marigold-tr-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let dir = root.join("-other-place/sid1/subagents");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("agent-a1.jsonl"), "").unwrap();
        let mut l = Locate { agent_id: "a1".into(), session_id: Some("sid1".into()), cwd: "/home/u/x".into(), hint: None };
        assert_eq!(l.find(&root), Some(dir.join("agent-a1.jsonl")), "found by searching every project");
        std::fs::create_dir_all(root.join("-home-u-x/sid1/subagents")).unwrap();
        std::fs::write(root.join("-home-u-x/sid1/subagents/agent-a1.jsonl"), "").unwrap();
        assert_eq!(l.find(&root), Some(root.join("-home-u-x/sid1/subagents/agent-a1.jsonl")), "the slug guess first");
        l.hint = Some(dir.join("agent-a1.jsonl").to_string_lossy().into());
        assert_eq!(l.find(&root), Some(dir.join("agent-a1.jsonl")), "a hook's path wins");
        l.hint = Some("/nope".into());
        l.session_id = None;
        assert_eq!(l.find(&root), None);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn a_workflow_agents_file_is_found_under_subagents_workflows() {
        let root = std::env::temp_dir().join(format!("marigold-tr-wf-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let run = root.join("-home-u-x/sid1/subagents/workflows/wf_test-1");
        std::fs::create_dir_all(&run).unwrap();
        std::fs::write(run.join("agent-w1.jsonl"), "").unwrap();
        // An unrelated run next to it does not confuse the search.
        std::fs::create_dir_all(root.join("-home-u-x/sid1/subagents/workflows/wf_other")).unwrap();
        let l = Locate { agent_id: "w1".into(), session_id: Some("sid1".into()), cwd: "/home/u/x".into(), hint: None };
        assert_eq!(l.find(&root), Some(run.join("agent-w1.jsonl")), "by the project slug guess");
        let elsewhere = Locate { cwd: "/somewhere/else".into(), ..l.clone() };
        assert_eq!(elsewhere.find(&root), Some(run.join("agent-w1.jsonl")), "by searching every project");
        let missing = Locate { agent_id: "nope".into(), ..l };
        assert_eq!(missing.find(&root), None);
        let _ = std::fs::remove_dir_all(&root);
    }
}
