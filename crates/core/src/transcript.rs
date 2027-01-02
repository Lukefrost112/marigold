//! A Claude Code conversation, read from its transcript file (one JSON record
//! per line): prompts, replies, tool calls paired with their results. Antigravity's
//! `agy` (Gemini) writes one too ([`agy_file`]); its records are told apart by their
//! `step_index` and turned into the same items ([`Transcript::agy`]). So are those of Codex
//! (ChatGPT, [`crate::codex::file`]), told apart by their `payload` ([`Transcript::codex`]).
//!
//! The format is Claude Code's own and can change in any release, so parsing is
//! defensive: unknown records are skipped, a half-written last line is ignored,
//! and long texts are cut to [`KEEP_CHARS`]. Nothing here logs or sends contents.

use serde::Serialize;
use serde_json::Value;
use std::collections::{HashMap, VecDeque};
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
    /// Another model answers from here on.
    Switched(Switched),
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

/// From one model to another, as Claude Code writes them down. `lowered`: it did that by itself, because the first one
/// refused; else somebody chose it, or it went back.
#[derive(Debug, Clone, PartialEq, Default, Serialize)]
pub struct Switched {
    pub from: String,
    pub to: String,
    pub lowered: bool,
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
    /// How many lines came and went in the file, when it is a change. Counted in all of it, also when `detail` is cut.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lines: Option<(usize, usize)>,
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
    /// What was written since the last message that started a turn, in tokens. Claude Code writes the sum of an answer in each of its
    /// records, so an answer counts once.
    pub spent: u64,
    spent_in: String,
    /// Lines that were not JSON (only the half-written last one, normally).
    pub bad_lines: usize,
    /// agy's tool calls still without a result, oldest first: its results come in that order, without an id.
    agy_open: VecDeque<String>,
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
        if let Some(p) = v.get("payload") {
            let before = (self.items.len(), self.results());
            self.codex(&v, p);
            return before != (self.items.len(), self.results());
        }
        if v.get("step_index").is_some() && v.get("source").is_some() {
            let before = (self.items.len(), self.results());
            self.agy(&v);
            return before != (self.items.len(), self.results());
        }
        if let Some(ms) = v.get("timestamp").and_then(Value::as_str).and_then(parse_iso_ms) {
            self.first_ms.get_or_insert(ms);
            self.last_ms = Some(self.last_ms.map_or(ms, |l| l.max(ms)));
        }
        let kind = v.get("type").and_then(Value::as_str).unwrap_or("");
        let content = v.get("message").and_then(|m| m.get("content"));
        let before = (self.items.len(), self.results());
        // "<synthetic>": Claude Code's own words, an error for one.
        if kind == "assistant" && let Some(m) = v.get("message").and_then(|m| m.get("model")).and_then(Value::as_str).filter(|m| !m.starts_with('<')) {
            self.answers(m, false);
        }
        if kind == "assistant" && let (Some(id), Some(n)) = (v.pointer("/message/id").and_then(Value::as_str), v.pointer("/message/usage/output_tokens").and_then(Value::as_u64)) && self.spent_in != id {
            self.spent_in = id.into();
            self.spent += n;
        }
        if kind == "user" && v.get("promptSource").is_some() {
            self.spent = 0;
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
            ("user", Some(c)) if !v.get("isMeta").and_then(Value::as_bool).unwrap_or(false) => {
                self.user(c);
                self.patched(c, &v);
            }
            ("assistant", Some(c)) => self.assistant(c, &v),
            // Most slash commands, and what they say.
            ("system", _) => {
                let said = v.get("content").and_then(Value::as_str).unwrap_or("");
                match v.get("subtype").and_then(Value::as_str) {
                    Some("local_command") => self.user_text(said),
                    Some("model_refusal_fallback") => {
                        let model = |k: &str| v.get(k).and_then(Value::as_str).filter(|m| !m.is_empty());
                        if let Some(to) = model("fallbackModel") {
                            if let Some(from) = model("originalModel") {
                                self.model = Some(from.into());
                            }
                            self.answers(to, true);
                        }
                    }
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

    /// `m` answers now. The first one of a conversation is no news.
    fn answers(&mut self, m: &str, lowered: bool) {
        if self.model.as_deref() == Some(m) {
            return;
        }
        if let Some(from) = self.model.replace(m.into()) {
            self.items.push(Item::Switched(Switched { from, to: m.into(), lowered }));
        }
    }

    /// The result of a change has what became of the file: truer than what was asked for (all places of a word, a file that was
    /// there before).
    fn patched(&mut self, c: &Value, record: &Value) {
        let Some(hunks) = record.pointer("/toolUseResult/structuredPatch").and_then(Value::as_array).filter(|h| !h.is_empty()) else { return };
        let ids: Vec<&str> = c.as_array().into_iter().flatten().filter_map(|b| b.get("tool_use_id")?.as_str()).collect();
        let [id] = ids[..] else { return };
        let all = || hunks.iter().filter_map(|h| h.get("lines")?.as_array()).flatten().filter_map(Value::as_str);
        let count = |sign: char| all().filter(|l| l.starts_with(sign)).count();
        if let Some(Item::Tool(t)) = self.open.get(id).and_then(|&i| self.items.get_mut(i)) {
            t.lines = Some((count('+'), count('-')));
        }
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
                // What it says between two steps, when it says it no other way: the terminal shows it as "… · summary". Other
                // thinking comes without its text.
                Some("thinking") if record.get("thinkingDisplay").and_then(Value::as_str) == Some("updates") => {
                    let s = b.get("thinking").and_then(Value::as_str).unwrap_or("").trim();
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
                    let lines = lines(input);
                    self.items.push(Item::Tool(ToolCall { id, name, summary, detail, lines, files, made, result: None }));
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
impl Transcript {
    /// One record of agy's `transcript.jsonl`: `type` USER_INPUT (the words are in `<USER_REQUEST>`),
    /// PLANNER_RESPONSE (`content`, `tool_calls` with every argument written as JSON in a string), GENERIC
    /// (the result of the oldest open tool call), CHECKPOINT (a compaction), ERROR_MESSAGE, SYSTEM_MESSAGE.
    fn agy(&mut self, v: &Value) {
        let str_of = |k: &str| v.get(k).and_then(Value::as_str).unwrap_or("");
        if let Some(ms) = parse_iso_ms(str_of("created_at")) {
            self.first_ms.get_or_insert(ms);
            self.last_ms = Some(self.last_ms.map_or(ms, |l| l.max(ms)));
        }
        let content = str_of("content");
        match str_of("type") {
            "USER_INPUT" => {
                let said = content.split_once("<USER_REQUEST>").and_then(|(_, r)| r.split_once("</USER_REQUEST>")).map_or(content, |(r, _)| r);
                self.user_text(said);
            }
            "PLANNER_RESPONSE" => {
                if let Some(m) = v.get("model").and_then(Value::as_str).filter(|m| !m.is_empty()) {
                    self.model = Some(m.into());
                }
                if !content.trim().is_empty() {
                    self.items.push(Item::Reply(Text::new(content.trim())));
                }
                let step = v.get("step_index").map(|i| i.to_string()).unwrap_or_default();
                for (n, call) in v.get("tool_calls").and_then(Value::as_array).into_iter().flatten().enumerate() {
                    let (name, input) = agy_tool(call);
                    let id = format!("agy-{}-{n}", step.trim_matches('"'));
                    if self.open.contains_key(&id) || self.agy_open.contains(&id) {
                        continue;
                    }
                    // In the queue even when it isn't shown: its result still comes, in its turn.
                    self.agy_open.push_back(id.clone());
                    if name == "Bash" && input.get("command").and_then(Value::as_str).is_some_and(crate::doing::only) {
                        continue;
                    }
                    self.open.insert(id.clone(), self.items.len());
                    let summary = match input.get("description").and_then(Value::as_str) {
                        Some(d) if !matches!(name.as_str(), "Read" | "Write" | "Edit") => crate::live::first_line(d, 80),
                        _ => summarize(&name, &input),
                    };
                    let (files, made) = outputs(&name, &input);
                    self.items.push(Item::Tool(ToolCall { id, name, summary, detail: Text::new(&detail(&input)), lines: lines(&input), files, made, result: None }));
                }
            }
            "GENERIC" => {
                let Some(id) = self.agy_open.pop_front() else { return };
                // Two lines of times first, and a command's output after its exit code.
                let body = content.lines().skip_while(|l| l.starts_with("Created At:") || l.starts_with("Completed At:")).collect::<Vec<_>>().join("\n");
                let body = body.split_once("Command output:\n").map_or(body.as_str(), |(_, o)| o).trim();
                let failed = v.get("error").is_some_and(|e| !e.is_null() && e != "") || v.get("exit_code").and_then(|c| c.as_i64().or_else(|| c.as_str()?.parse().ok())).is_some_and(|c| c != 0);
                self.tool_result(&serde_json::json!({ "tool_use_id": id, "content": body, "is_error": failed }));
            }
            "CHECKPOINT" => self.items.push(Item::Note(Text::new("Earlier conversation summarised"))),
            "ERROR_MESSAGE" => self.items.push(Item::Note(Text::new(&crate::live::first_line(str_of("error"), 80)))),
            _ => {}
        }
    }
}

impl Transcript {
    /// One record of Codex's `rollout-….jsonl`: `{timestamp, type, payload}`. What was said and done is in the `item_completed` events,
    /// whole and once. The `response_item`s beside them are what the model got: the same again, with texts that nobody wrote.
    fn codex(&mut self, v: &Value, p: &Value) {
        if let Some(ms) = v.get("timestamp").and_then(Value::as_str).and_then(parse_iso_ms) {
            self.first_ms.get_or_insert(ms);
            self.last_ms = Some(self.last_ms.map_or(ms, |l| l.max(ms)));
        }
        let kind = |v: &Value| v.get("type").and_then(Value::as_str).unwrap_or("").to_string();
        match (kind(v).as_str(), kind(p).as_str()) {
            ("turn_context", _) => if let Some(m) = p.get("model").and_then(Value::as_str).filter(|m| !m.is_empty()) { self.answers(m, false) },
            ("token_usage_record", _) => self.spent += p.pointer("/usage/output_tokens").and_then(Value::as_u64).unwrap_or(0),
            ("event_msg", "task_started") => self.spent = 0,
            ("event_msg", "turn_aborted") if p.get("reason").and_then(Value::as_str) == Some("interrupted") => self.items.push(Item::Note(Text::new("Request interrupted by user"))),
            ("event_msg", "error") => if let Some(m) = p.get("message").and_then(Value::as_str) { self.items.push(Item::Note(Text::new(&crate::live::first_line(m, 200)))) },
            // Its own question, when you have answered it. What you chose stands under the question here, with its description.
            ("retained_context", "verified_answer") => {
                let all: Vec<(&str, &str)> = p.get("questions").and_then(Value::as_array).into_iter().flatten().filter_map(|q| Some((q.get("question")?.as_str()?.lines().next()?, q.get("answer")?.as_str()?))).collect();
                let said = all.iter().map(|(q, a)| if all.len() > 1 { format!("{q} → {a}") } else { a.to_string() }).collect::<Vec<_>>().join("\n");
                let input = serde_json::json!({ "questions": all.iter().map(|(q, _)| serde_json::json!({ "question": q })).collect::<Vec<_>>() });
                if !all.is_empty() { self.done(p.get("call_id").and_then(Value::as_str).unwrap_or(""), "AskUserQuestion", input, &said, false) }
            }
            ("event_msg", "item_completed") => if let Some(i) = p.get("item") { self.codex_item(i) },
            _ => {}
        }
    }

    fn codex_item(&mut self, i: &Value) {
        let s = |k: &str| i.get(k).and_then(Value::as_str).unwrap_or("");
        let list = |k: &str| i.get(k).and_then(Value::as_array).map(Vec::as_slice).unwrap_or_default();
        let words = || list("content").iter().filter_map(|c| c.get("text")?.as_str()).collect::<Vec<_>>().join("\n");
        let failed = || matches!(s("status"), "failed" | "declined") || i.get("error").is_some_and(|e| !e.is_null());
        match s("type") {
            "UserMessage" => {
                let was = self.items.len();
                self.user_text(&words());
                let pics: Vec<String> = list("content").iter().filter_map(|c| c.get("path")?.as_str()).map(str::to_owned).collect();
                if was < self.items.len() && !pics.is_empty() { self.pictures(pics) }
            }
            "AgentMessage" | "Plan" => {
                let text = if s("type") == "Plan" { s("text").to_string() } else { words() };
                if !text.trim().is_empty() { self.items.push(Item::Reply(Text::new(text.trim()))) }
            }
            "CommandExecution" => {
                let command: Vec<&str> = list("command").iter().filter_map(Value::as_str).collect();
                // ["/usr/bin/bash", "-lc", "ls -la"]: how it is run is always the same.
                let line = match command[..] { [_, "-lc" | "-c", line] => line.to_string(), _ => command.join(" ") };
                if !crate::doing::only(&line) {
                    self.done(s("id"), "Bash", serde_json::json!({ "command": line }), s("aggregated_output"), failed() || i.get("exit_code").and_then(Value::as_i64).is_some_and(|c| c != 0));
                }
            }
            // One call can change many files: one step for each.
            "FileChange" => {
                let text = if failed() { s("stderr") } else { "" };
                for (n, (path, c)) in i.get("changes").and_then(Value::as_object).into_iter().flatten().enumerate() {
                    let (name, input) = codex_change(path, c);
                    let id = format!("{}-{n}", s("id"));
                    self.done(&id, name, input, text, failed());
                    if let (Some(d), Some(&at)) = (c.get("unified_diff").and_then(Value::as_str), self.open.get(&id)) && let Some(Item::Tool(t)) = self.items.get_mut(at) {
                        let lines: Vec<&str> = d.lines().filter(|l| !l.starts_with("@@") && !l.starts_with("--- ") && !l.starts_with("+++ ") && !l.starts_with('\\')).collect();
                        let count = |sign| lines.iter().filter(|l| l.starts_with(sign)).count();
                        t.lines = Some((count('+'), count('-')));
                        t.detail = Text::new(&lines.iter().map(|l| format!("{l}\n")).collect::<String>());
                    }
                }
            }
            "McpToolCall" => {
                let said = i.pointer("/result/content").or_else(|| i.pointer("/result/Ok/content")).and_then(Value::as_array).into_iter().flatten().filter_map(|c| c.get("text")?.as_str()).collect::<Vec<_>>().join("\n");
                let input = i.get("arguments").cloned().unwrap_or(Value::Null);
                self.done(s("id"), &format!("mcp__{}__{}", s("server"), s("tool")), input, &said, failed());
            }
            "WebSearch" => self.done(s("id"), "WebSearch", serde_json::json!({ "query": s("query") }), "", false),
            // Its search of 0.180. Without words it only turned to a page, and which one isn't said.
            "Extension" if s("kind") == "web.search" => if !s("query").trim().is_empty() { self.done(s("id"), "WebSearch", serde_json::json!({ "query": s("query") }), "", false) },
            // It looks at a picture, as Claude does with Read. The picture itself isn't in the item, only where it lies.
            "ImageView" => {
                let id = s("id");
                self.done(id, "Read", serde_json::json!({ "file_path": plain_path(s("path")) }), "", failed());
                if let Some(Item::Tool(ToolCall { result: Some(r), .. })) = self.open.get(id).and_then(|at| self.items.get_mut(*at)) && !r.error { r.images = 1 }
            }
            "ContextCompaction" => self.items.push(Item::Note(Text::new("Earlier conversation summarised"))),
            _ => {}
        }
    }

    /// A step that is written down when it is over.
    fn done(&mut self, id: &str, name: &str, input: Value, result: &str, error: bool) {
        if self.open.contains_key(id) { return }
        self.open.insert(id.into(), self.items.len());
        let (files, made) = outputs(name, &input);
        self.items.push(Item::Tool(ToolCall { id: id.into(), name: name.into(), summary: summarize(name, &input), detail: Text::new(&detail(&input)), lines: lines(&input), files, made, result: None }));
        self.tool_result(&serde_json::json!({ "tool_use_id": id, "content": result, "is_error": error }));
    }
}

/// `file:///home/ana/a%20b.png` → `/home/ana/a b.png`. A path that is none already stays as it is.
fn plain_path(s: &str) -> String {
    let Some(p) = s.strip_prefix("file://") else { return s.to_string() };
    let (b, mut out, mut i) = (p.as_bytes(), Vec::new(), 0);
    while i < b.len() {
        let hex = (b[i] == b'%').then(|| p.get(i + 1..i + 3).and_then(|h| u8::from_str_radix(h, 16).ok())).flatten();
        out.push(hex.unwrap_or(b[i]));
        i += if hex.is_some() { 3 } else { 1 };
    }
    String::from_utf8(out).unwrap_or_else(|_| p.to_string())
}

/// What Codex did to a file, as the tool of Claude Code that does the same.
fn codex_change(path: &str, c: &Value) -> (&'static str, Value) {
    let text = c.get("content").and_then(Value::as_str).unwrap_or("");
    match c.get("type").and_then(Value::as_str) {
        Some("add") => ("Write", serde_json::json!({ "file_path": path, "content": text })),
        Some("delete") => ("Edit", serde_json::json!({ "file_path": path, "old_string": text, "new_string": "" })),
        _ => ("Edit", serde_json::json!({ "file_path": c.get("move_path").and_then(Value::as_str).unwrap_or(path) })),
    }
}

/// The file of conversation `id` of a session of `agent` that runs in `cwd`. It may not be there.
pub fn file_of(agent: crate::agent::Agent, cwd: &str, id: &str) -> Option<PathBuf> {
    use crate::agent::Agent;
    match agent {
        Agent::Claude => Some(session_file(cwd, id)),
        Agent::Gemini => Some(agy_file(id)),
        Agent::ChatGPT => crate::codex::file(id),
        Agent::Other => None,
    }
}

/// agy's tool call as Claude Code's tools where they are the same (a command, a file read, written or changed,
/// a web search), so they look the same in the chat; the others by their own name, with agy's one-line summary.
fn agy_tool(call: &Value) -> (String, Value) {
    let args = call.get("args").and_then(Value::as_object).cloned().unwrap_or_default();
    // Every argument is JSON in a string: "\"ls -la\"".
    let arg = |k: &str| args.get(k).map(|v| v.as_str().and_then(|s| serde_json::from_str::<Value>(s).ok()).unwrap_or_else(|| v.clone()));
    let text = |k: &str| arg(k).map(|v| v.as_str().map(str::to_owned).unwrap_or_else(|| v.to_string())).unwrap_or_default();
    let name = call.get("name").and_then(Value::as_str).unwrap_or("tool");
    let mut input = match name {
        "run_command" => return ("Bash".into(), serde_json::json!({ "command": text("CommandLine"), "description": text("toolSummary") })),
        "read_file" => return ("Read".into(), serde_json::json!({ "file_path": text("Path") })),
        "write_file" => return ("Write".into(), serde_json::json!({ "file_path": text("Path"), "content": text("Content") })),
        "edit_file" if args.contains_key("Target") => return ("Edit".into(), serde_json::json!({ "file_path": text("Path"), "old_string": text("Target"), "new_string": text("Replacement") })),
        "search_web" => return ("WebSearch".into(), serde_json::json!({ "query": text("query") })),
        _ => serde_json::Map::new(),
    };
    for k in args.keys().filter(|k| *k != "toolSummary") {
        input.insert(k.clone(), arg(k).unwrap_or(Value::Null));
    }
    if let Some(d) = arg("toolSummary").and_then(|d| d.as_str().map(str::to_owned)) {
        input.insert("description".into(), Value::from(d));
    }
    (name.into(), Value::Object(input))
}

/// agy's own record of conversation `id`: `~/.gemini/antigravity-cli/brain/<id>/.system_generated/logs/transcript_full.jsonl`.
/// The `transcript.jsonl` beside it has the same records with every long text cut off; older conversations have only that one.
pub fn agy_file(id: &str) -> PathBuf {
    agy_file_in(&agy_brain(), id)
}

pub fn agy_brain() -> PathBuf {
    crate::paths::home().join(".gemini/antigravity-cli/brain")
}

pub fn agy_file_in(brain: &Path, id: &str) -> PathBuf {
    let logs = brain.join(id).join(".system_generated/logs");
    let full = logs.join("transcript_full.jsonl");
    if full.is_file() { full } else { logs.join("transcript.jsonl") }
}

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

/// How many lines a change adds and takes away. What the old and the new text both begin and end with did not change.
fn lines(input: &Value) -> Option<(usize, usize)> {
    let s = |k: &str| input.get(k).and_then(Value::as_str);
    if let (Some(old), Some(new)) = (s("old_string"), s("new_string")) {
        let (old, new): (Vec<&str>, Vec<&str>) = (old.lines().collect(), new.lines().collect());
        let head = old.iter().zip(&new).take_while(|(a, b)| a == b).count();
        let tail = old[head..].iter().rev().zip(new[head..].iter().rev()).take_while(|(a, b)| a == b).count();
        return Some((new.len() - head - tail, old.len() - head - tail));
    }
    s("file_path").and(s("content")).map(|text| (text.lines().count(), 0))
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
    fn a_codex_conversation_becomes_the_same_items() {
        // Written by hand after what Codex 0.180 writes.
        let t = Transcript::from_text(include_str!("../tests/fixtures/codex/rollout.jsonl"));
        let kinds: Vec<String> = t.items.iter().map(|i| match i {
            Item::Prompt(s) => format!("prompt {}", s.text.text),
            Item::Message(s) => format!("message {} {:?}", s.text.text, s.pics),
            Item::Reply(x) => format!("reply {}", x.text),
            Item::Note(x) => format!("note {}", x.text),
            Item::Tool(c) => format!("{} {} {:?} {}", c.name, c.summary, c.lines, c.result.as_ref().is_some_and(|r| r.error)),
            Item::Switched(s) => format!("{} > {}", s.from, s.to),
            Item::Advice(_) => "advice".into(),
        }).collect();
        assert_eq!(kinds, [
            "prompt Make a list",
            "reply I will look first.",
            "Bash ls -la None false",
            "Bash false None true",
            "Write list.txt Some((2, 0)) false",
            "Edit notes.txt Some((2, 1)) false",
            "mcp__marigold__list_agents  None false",
            "reply Done.",
            "gpt-6.1-sol > gpt-6.2-sol",
            "message And now this [\"/home/ana/a.png\"]",
            "note Request interrupted by user",
            "note Earlier conversation summarised",
            "AskUserQuestion Which colour? None false",
            "Read a b.png None false",
            "WebSearch tides in spring None false",
        ]);
        let tool = |name: &str| t.items.iter().find_map(|i| match i { Item::Tool(c) if c.name == name => Some(c), _ => None }).unwrap();
        assert_eq!((tool("Read").files.as_slice(), tool("Read").result.as_ref().unwrap().images), (&["/home/ana/a b.png".to_string()][..], 1));
        assert_eq!([plain_path("/a%20b"), plain_path("file:///a%2"), plain_path("file:///%C3%A9%zz")], ["/a%20b", "/a%2", "/é%zz"]);
        let asked = tool("AskUserQuestion");
        assert_eq!(asked.result.as_ref().unwrap().text.text, "Blue");
        let Some(Item::Tool(edit)) = t.items.iter().find(|i| matches!(i, Item::Tool(c) if c.name == "Edit")) else { panic!() };
        assert_eq!(edit.detail.text, " one\n-two\n+2\n+3\n");
        let Some(Item::Tool(ls)) = t.items.get(2) else { panic!() };
        assert_eq!(ls.result.as_ref().unwrap().text.text, "list.txt");
        assert_eq!((t.model.as_deref(), t.spent), (Some("gpt-6.2-sol"), 7), "counted since the last turn began");
    }

    #[test]
    fn a_picture_gemini_opens_is_a_file_it_read() {
        let (name, input) = agy_tool(&json!({"name":"read_file","args":{"ImageOptions":"{\"MediaResolution\":\"high\"}","Path":"\"/p/plot.png\""}}));
        assert_eq!((name.as_str(), outputs(&name, &input).0), ("Read", vec!["/p/plot.png".to_string()]));
    }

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
    fn what_it_says_between_two_steps_is_shown_and_its_thinking_is_not() {
        let line = |text: &str, display: Option<&str>| {
            let mut v = json!({"type":"assistant","message":{"role":"assistant","content":[{"type":"thinking","thinking":text,"signature":"x"}]}});
            if let Some(d) = display { v["thinkingDisplay"] = d.into(); }
            v.to_string() + "\n"
        };
        let t = Transcript::from_text(&(line("", Some("updates")) + &line("The tests pass.", Some("updates")) + &line("hm", Some("full")) + &line("hm", None)));
        assert_eq!(t.items, [Item::Reply(Text::new("The tests pass."))]);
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

    #[test]
    fn agy_records_become_the_same_chat() {
        let lines = [
            r#"{"step_index": 0, "source": "SYSTEM", "type": "SYSTEM_MESSAGE", "status": "DONE", "created_at": "2026-12-21T21:01:40Z", "content": "<SYSTEM_MESSAGE>x</SYSTEM_MESSAGE>"}"#,
            r#"{"step_index": 1, "source": "USER_EXPLICIT", "type": "USER_INPUT", "status": "DONE", "created_at": "2026-12-21T21:01:45Z", "content": "<USER_REQUEST>\nList the files.\n</USER_REQUEST>\n<ADDITIONAL_METADATA>\nThe current local time is: now.\n</ADDITIONAL_METADATA>"}"#,
            r#"{"step_index": 2, "source": "MODEL", "type": "PLANNER_RESPONSE", "status": "DONE", "created_at": "2026-12-21T21:01:46Z", "model": "gemini-4-neon-high", "content": "Looking.", "tool_calls": [{"name": "run_command", "args": {"CommandLine": "\"marigold doing \\\"Listing files\\\"\"", "toolSummary": "\"Set status\""}}, {"name": "run_command", "args": {"CommandLine": "\"ls\"", "toolSummary": "\"List the folder\""}}]}"#,
            r#"{"step_index": 3, "source": "MODEL", "type": "GENERIC", "status": "DONE", "created_at": "2026-12-21T21:01:47Z", "content": "Created At: a\nCompleted At: b\nCommand exited with code 0.\n\nCommand output:\nok\r\n"}"#,
            r#"{"step_index": 4, "source": "MODEL", "type": "GENERIC", "status": "DONE", "created_at": "2026-12-21T21:01:48Z", "content": "Created At: a\nCompleted At: b\nCommand exited with code 0.\n\nCommand output:\na.txt\nb.txt\n", "exit_code": 0}"#,
            r#"{"step_index": 5, "source": "MODEL", "type": "PLANNER_RESPONSE", "status": "DONE", "created_at": "2026-12-21T21:01:49Z", "model": "gemini-4-neon-high", "tool_calls": [{"name": "read_file", "args": {"Path": "\"/p/a.txt\""}}]}"#,
            r#"{"step_index": 6, "source": "MODEL", "type": "GENERIC", "status": "DONE", "created_at": "2026-12-21T21:01:50Z", "content": "Created At: a\nCompleted At: b\nShowing lines 1-1 of 1\n1: hello", "error": "denied"}"#,
            r#"{"step_index": 7, "source": "MODEL", "type": "PLANNER_RESPONSE", "status": "DONE", "created_at": "2026-12-21T21:01:51Z", "content": "Two files: a.txt and b.txt."}"#,
            r##"{"step_index": 8, "source": "SYSTEM", "type": "CHECKPOINT", "status": "DONE", "created_at": "2026-12-21T21:01:52Z", "content": "# Resuming"}"##,
        ];
        let t = Transcript::from_text(&lines.join("\n"));
        assert_eq!(t.model.as_deref(), Some("gemini-4-neon-high"));
        assert!(t.first_ms.is_some() && t.last_ms > t.first_ms);
        let Item::Prompt(p) = &t.items[0] else { panic!("{:?}", t.items[0]) };
        assert_eq!(p.text.text, "List the files.", "only the request, not agy's own additions");
        assert_eq!(t.items[1], Item::Reply(Text::new("Looking.")));
        let Item::Tool(ls) = &t.items[2] else { panic!("{:?}", t.items[2]) };
        assert_eq!((ls.name.as_str(), ls.summary.as_str()), ("Bash", "List the folder"), "marigold doing isn't shown");
        let r = ls.result.as_ref().expect("the second result is the second call's");
        assert_eq!((r.text.text.as_str(), r.error), ("a.txt\nb.txt", false));
        let Item::Tool(read) = &t.items[3] else { panic!("{:?}", t.items[3]) };
        assert_eq!((read.name.as_str(), read.files.clone()), ("Read", vec!["/p/a.txt".to_string()]));
        assert!(read.result.as_ref().unwrap().error);
        assert_eq!(t.items[4], Item::Reply(Text::new("Two files: a.txt and b.txt.")));
        assert!(matches!(&t.items[5], Item::Note(n) if n.text.contains("summarised")));
        assert_eq!(t.items.len(), 6);
        assert_eq!(agy_file("c1"), crate::paths::home().join(".gemini/antigravity-cli/brain/c1/.system_generated/logs/transcript.jsonl"));
    }

    #[test]
    #[ignore = "reads ~/.gemini on this machine"]
    fn agy_transcripts_here_pair_every_call() {
        let root = crate::paths::home().join(".gemini/antigravity-cli/brain");
        for dir in std::fs::read_dir(root).into_iter().flatten().flatten() {
            let Ok(text) = std::fs::read_to_string(dir.path().join(".system_generated/logs/transcript.jsonl")) else { continue };
            let t = Transcript::from_text(&text);
            let tools: Vec<_> = t.items.iter().filter_map(|i| if let Item::Tool(c) = i { Some(c) } else { None }).collect();
            let without = tools.iter().filter(|c| c.result.is_none()).count();
            let generic = text.lines().filter(|l| l.contains(r#""GENERIC""#)).count();
            // A result that belongs to another kind of call: the pairing slipped.
            let res = |c: &&&ToolCall| c.result.as_ref().map(|r| r.text.text.clone()).unwrap_or_default();
            let slipped = tools.iter().filter(|c| (c.name == "Read" && res(c).contains("exited with code")) || (c.name == "Bash" && res(c).starts_with("Showing lines"))).count();
            println!("{} items, {} tools, {} without result, {} results in file, {} open, {} slipped, bad {}", t.items.len(), tools.len(), without, generic, t.agy_open.len(), slipped, t.bad_lines);
            assert_eq!(slipped, 0);
        }
    }

    #[test]
    fn a_change_is_counted_in_the_file_and_not_in_what_is_shown() {
        let long = "x\n".repeat(20_000);
        let call = |id: &str, name: &str, input: Value| json!({"type":"assistant","message":{"model":"claude-opus-5-6","content":[{"type":"tool_use","id":id,"name":name,"input":input}]}}).to_string();
        let came = |id: &str, r: Value| json!({"type":"user","message":{"content":[{"type":"tool_result","tool_use_id":id,"content":"ok"}]},"toolUseResult":r}).to_string();
        let t = Transcript::from_text(&[
            call("a", "Write", json!({"file_path":"/a.c","content":long})),
            call("b", "Edit", json!({"file_path":"/a.c","old_string":"one\ntwo\nthree","new_string":"one\n2\n2b\nthree"})),
            call("c", "Edit", json!({"file_path":"/a.c","old_string":"x","new_string":"y","replace_all":true})),
            came("c", json!({"structuredPatch":[{"lines":["-x","+y"," z"]},{"lines":["-x","+y"]}]})),
            call("d", "Bash", json!({"command":"ls"})),
        ].join("\n"));
        let got: Vec<_> = t.items.iter().map(|i| match i { Item::Tool(c) => (c.lines, c.detail.cut), _ => panic!() }).collect();
        assert_eq!(got, [(Some((20_000, 0)), true), (Some((2, 1)), false), (Some((2, 2)), false), (None, false)]);
    }

    #[test]
    fn gemini_has_a_record_with_everything_in_it() {
        let brain = std::env::temp_dir().join(format!("marigold-brain-{}", std::process::id()));
        let logs = brain.join("c1/.system_generated/logs");
        std::fs::create_dir_all(&logs).unwrap();
        assert!(agy_file_in(&brain, "c1").ends_with("transcript.jsonl"));
        std::fs::write(logs.join("transcript_full.jsonl"), "").unwrap();
        assert!(agy_file_in(&brain, "c1").ends_with("transcript_full.jsonl"));
        std::fs::remove_dir_all(brain).unwrap();
    }

    #[test]
    fn tokens_are_counted_once_for_each_answer_and_from_your_message_on() {
        let part = |id: &str, n: u64| json!({"type":"assistant","message":{"id":id,"content":[],"usage":{"output_tokens":n}}}).to_string();
        let mut t = Transcript::from_text(&[part("a", 1713), part("a", 1713), part("b", 815)].join("\n"));
        assert_eq!(t.spent, 2528);
        t.push_line(&json!({"type":"user","promptSource":"typed","message":{"content":"go on"}}).to_string());
        t.push_line(&part("c", 40));
        assert_eq!(t.spent, 40);
    }

    #[test]
    fn another_model_is_told_once() {
        let says = |m: &str| json!({"type":"assistant","message":{"model":m,"content":[{"type":"text","text":"x"}]}}).to_string();
        let falls = json!({"type":"system","subtype":"model_refusal_fallback","content":"…","originalModel":"claude-opus-5-6","fallbackModel":"claude-opus-4-8"}).to_string();
        let t = Transcript::from_text(&[says("claude-opus-5-6"), falls.clone(), says("claude-opus-4-8"), says("<synthetic>"), says("claude-opus-5-6")].join("\n"));
        let got: Vec<_> = t.items.iter().filter_map(|i| match i { Item::Switched(s) => Some((s.from.as_str(), s.to.as_str(), s.lowered)), _ => None }).collect();
        assert_eq!(got, [("claude-opus-5-6", "claude-opus-4-8", true), ("claude-opus-4-8", "claude-opus-5-6", false)]);
        // Also when the file is read from its middle: it says itself which one it was.
        assert_eq!(Transcript::from_text(&falls).items.len(), 1);
    }
}
