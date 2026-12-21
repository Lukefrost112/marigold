//! Workflow runs (Claude Code's `Workflow` tool) as the desk shows them.
//!
//! A workflow is a script that runs many agents in phases. Three sources, in
//! the order they become available (field names are the ones Claude Code 2.1
//! writes, checked on real runs, 5 Dec 2026):
//!
//! 1. **Hooks** (`PreToolUse` / `PostToolUse` of tool `Workflow`, then
//!    `SubagentStart` / `SubagentStop` with `agent_type` `workflow-subagent`).
//!    The tool answers at once with `{status: "async_launched", runId,
//!    workflowName, summary, transcriptDir, scriptPath}`; it does not say when the
//!    run ends. The agents' hooks carry no label and no phase.
//! 2. **`<transcriptDir>/journal.jsonl`**, appended while the run goes:
//!    `{"type":"started","agentId","label","phase"}` and
//!    `{"type":"result","agentId",...}`. Gives each agent's label and phase and
//!    which ones finished. No timestamps.
//! 3. **`<session>/workflows/<runId>.json`**, written when the run ends
//!    (completed, killed, failed): `status`, `startTime`, `durationMs`, `phases`
//!    (`{title, detail}`) and `workflowProgress`, a list of `workflow_phase`
//!    (`index`, `title`) and `workflow_agent` entries (`agentId`, `label`,
//!    `phaseIndex`, `phaseTitle`, `state` = `done` / `progress`, `startedAt`,
//!    `durationMs`). Wins over the other two.
//!
//! The phase list is also known early from the script's `meta` (`phases: [{ title }]`),
//! so `phase k/n` can show while the run is going. Nothing here guesses: with no
//! phase information the row just says how many agents it knows.

use crate::proto::{SubAgent, Workflow};
use serde_json::Value;

/// `agent_type` of every agent a workflow starts.
pub const WORKFLOW_AGENT: &str = "workflow-subagent";
/// At most this many agents per workflow (the biggest real run had 54).
pub const MAX_WORKFLOW_AGENTS: usize = 100;
/// At most this many workflows per session.
pub const MAX_WORKFLOWS: usize = 4;

fn s<'a>(v: &'a Value, key: &str) -> Option<&'a str> {
    v.get(key).and_then(Value::as_str).filter(|x| !x.is_empty())
}

// ---------------------------------------------------------------------------
// The script's `meta`
// ---------------------------------------------------------------------------

/// What a workflow script says about itself in `export const meta = {...}`.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct ScriptMeta {
    pub name: Option<String>,
    pub phases: Vec<String>,
}

#[derive(Debug, PartialEq)]
enum Tok {
    Ident(String),
    Str(String),
    Punct(char),
}

/// Just enough JavaScript tokens for `meta`: identifiers, string literals,
/// punctuation. Comments are skipped. Stops after `limit` tokens.
fn tokens(src: &str, limit: usize) -> Vec<Tok> {
    let c: Vec<char> = src.chars().collect();
    let mut out = Vec::new();
    let mut i = 0;
    while i < c.len() && out.len() < limit {
        let ch = c[i];
        if ch.is_whitespace() {
            i += 1;
        } else if ch == '/' && c.get(i + 1) == Some(&'/') {
            while i < c.len() && c[i] != '\n' {
                i += 1;
            }
        } else if ch == '/' && c.get(i + 1) == Some(&'*') {
            i += 2;
            while i + 1 < c.len() && !(c[i] == '*' && c[i + 1] == '/') {
                i += 1;
            }
            i += 2;
        } else if matches!(ch, '\'' | '"' | '`') {
            let mut v = String::new();
            i += 1;
            while i < c.len() && c[i] != ch {
                if c[i] == '\\' && i + 1 < c.len() {
                    i += 1;
                }
                v.push(c[i]);
                i += 1;
            }
            i += 1;
            out.push(Tok::Str(v));
        } else if ch.is_alphabetic() || ch == '_' || ch == '$' {
            let mut v = String::new();
            while i < c.len() && (c[i].is_alphanumeric() || c[i] == '_' || c[i] == '$') {
                v.push(c[i]);
                i += 1;
            }
            out.push(Tok::Ident(v));
        } else {
            out.push(Tok::Punct(ch));
            i += 1;
        }
    }
    out
}

/// The name and phase titles from a script's `meta`. Reads only the first
/// `phases: [...]` array and the first `name:` before it; anything it does not
/// recognise gives an empty answer.
pub fn script_meta(script: &str) -> ScriptMeta {
    let toks = tokens(script, 4000);
    let is_key = |i: usize, k: &str| matches!(&toks[i], Tok::Ident(x) | Tok::Str(x) if x == k) && toks.get(i + 1) == Some(&Tok::Punct(':'));
    let mut meta = ScriptMeta::default();
    let mut depth = 0i32;
    let mut i = 0;
    while i < toks.len() {
        match &toks[i] {
            Tok::Punct('{' | '[' | '(') => depth += 1,
            Tok::Punct('}' | ']' | ')') => depth -= 1,
            _ => {}
        }
        if depth == 1 && meta.name.is_none() && is_key(i, "name") {
            if let Some(Tok::Str(v)) = toks.get(i + 2) {
                meta.name = Some(v.clone());
            }
        }
        if is_key(i, "phases") && toks.get(i + 2) == Some(&Tok::Punct('[')) {
            // Elements are objects one level inside the array: `{ title: '...' }`.
            let base = depth;
            let mut d = base + 1;
            let mut j = i + 3;
            while j < toks.len() && d > base {
                match &toks[j] {
                    Tok::Punct('{' | '[' | '(') => d += 1,
                    Tok::Punct('}' | ']' | ')') => d -= 1,
                    _ => {}
                }
                if d == base + 2
                    && is_key(j, "title")
                    && let Some(Tok::Str(v)) = toks.get(j + 2)
                {
                    meta.phases.push(v.clone());
                }
                j += 1;
            }
            break;
        }
        i += 1;
    }
    meta
}

// ---------------------------------------------------------------------------
// The run file and the journal
// ---------------------------------------------------------------------------

/// One agent of a finished (or killed) run, from `workflowProgress`.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct RunAgent {
    pub id: String,
    pub label: String,
    pub phase: Option<String>,
    pub done: bool,
    pub started_at: Option<u64>,
    pub duration_ms: Option<u64>,
}

/// `<session>/workflows/<runId>.json`, the fields the desk uses.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct RunFile {
    pub name: String,
    pub status: String,
    pub start_ms: Option<u64>,
    pub duration_ms: Option<u64>,
    pub phases: Vec<String>,
    pub agents: Vec<RunAgent>,
}

impl RunFile {
    /// Unix ms the run ended, when the file says.
    pub fn end_ms(&self) -> Option<u64> {
        Some(self.start_ms? + self.duration_ms?)
    }
}

pub fn parse_run_file(text: &str) -> Option<RunFile> {
    let v: Value = serde_json::from_str(text).ok()?;
    let progress = v.get("workflowProgress").and_then(Value::as_array);
    let mut phases: Vec<String> = v
        .get("phases")
        .and_then(Value::as_array)
        .map(|a| a.iter().filter_map(|p| s(p, "title").map(str::to_owned)).collect())
        .unwrap_or_default();
    let mut agents = Vec::new();
    for e in progress.into_iter().flatten() {
        match s(e, "type") {
            Some("workflow_phase") if phases.is_empty() => {} // collected below, in order
            Some("workflow_agent") => {
                let Some(id) = s(e, "agentId") else { continue };
                agents.push(RunAgent {
                    id: id.to_owned(),
                    label: s(e, "label").unwrap_or("").to_owned(),
                    phase: s(e, "phaseTitle").map(str::to_owned),
                    done: s(e, "state") == Some("done"),
                    started_at: e.get("startedAt").and_then(Value::as_u64),
                    duration_ms: e.get("durationMs").and_then(Value::as_u64),
                });
            }
            _ => {}
        }
    }
    if phases.is_empty() {
        let mut ph: Vec<(u64, String)> = progress
            .into_iter()
            .flatten()
            .filter(|e| s(e, "type") == Some("workflow_phase"))
            .filter_map(|e| Some((e.get("index")?.as_u64()?, s(e, "title")?.to_owned())))
            .collect();
        ph.sort();
        phases = ph.into_iter().map(|(_, t)| t).collect();
    }
    Some(RunFile {
        name: s(&v, "workflowName").unwrap_or("").to_owned(),
        status: s(&v, "status").unwrap_or("").to_owned(),
        start_ms: v.get("startTime").and_then(Value::as_u64),
        duration_ms: v.get("durationMs").and_then(Value::as_u64),
        phases,
        agents,
    })
}

/// One agent as the journal knows it.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct JournalAgent {
    pub id: String,
    pub label: String,
    pub phase: Option<String>,
    pub done: bool,
}

/// `journal.jsonl`: `started` lines make agents, `result` lines finish them.
pub fn parse_journal(text: &str) -> Vec<JournalAgent> {
    let mut out: Vec<JournalAgent> = Vec::new();
    for line in text.lines() {
        let Ok(v) = serde_json::from_str::<Value>(line) else { continue };
        let Some(id) = s(&v, "agentId") else { continue };
        match s(&v, "type") {
            Some("started") if !out.iter().any(|a| a.id == id) => {
                out.push(JournalAgent { id: id.to_owned(), label: s(&v, "label").unwrap_or("").to_owned(), phase: s(&v, "phase").map(str::to_owned), done: false });
            }
            Some("result") => {
                if let Some(a) = out.iter_mut().find(|a| a.id == id) {
                    a.done = true;
                }
            }
            _ => {}
        }
    }
    out
}

/// Merge what the journal and the run file know into the hook's workflow.
/// `file_ms`: when the journal last changed (a time for agents the hooks never
/// saw; `None` leaves their times unknown, 0).
pub fn sync_with(wf: &mut Workflow, journal: &[JournalAgent], run: Option<&RunFile>, file_ms: Option<u64>) {
    let known = file_ms.unwrap_or(0);
    let ensure = |wf: &mut Workflow, id: &str| -> usize {
        match wf.agents.iter().position(|a| a.id.as_deref() == Some(id)) {
            Some(i) => i,
            None => {
                wf.agents.push(SubAgent { id: Some(id.to_owned()), kind: WORKFLOW_AGENT.into(), desc: WORKFLOW_AGENT.into(), started: 0, ts: known, ..Default::default() });
                wf.agents.len() - 1
            }
        }
    };
    let label_it = |a: &mut SubAgent, label: &str, phase: &Option<String>| {
        if !label.is_empty() {
            a.desc = label.to_owned();
        }
        if phase.is_some() {
            a.phase = phase.clone();
        }
    };
    let finish = |a: &mut SubAgent, at: u64| {
        if a.ended.is_none() {
            a.ended = Some(at);
            a.tool = None;
            a.activity = "Done".into();
        }
    };
    for j in journal {
        let i = ensure(wf, &j.id);
        let a = &mut wf.agents[i];
        label_it(a, &j.label, &j.phase);
        if j.done {
            let at = if a.ts > 0 { a.ts } else { known };
            finish(a, at);
        }
    }
    wf.ts = wf.ts.max(known);
    if let Some(run) = run {
        if !run.name.is_empty() {
            wf.name.clone_from(&run.name);
        }
        if !run.phases.is_empty() {
            wf.phases.clone_from(&run.phases);
        }
        let finished = !matches!(run.status.as_str(), "" | "running" | "progress" | "async_launched");
        let end = run.end_ms().or(file_ms);
        for r in &run.agents {
            let i = ensure(wf, &r.id);
            let a = &mut wf.agents[i];
            label_it(a, &r.label, &r.phase);
            if let Some(t) = r.started_at {
                a.started = t;
            }
            if r.done {
                finish(a, r.started_at.zip(r.duration_ms).map(|(t, d)| t + d).or(end).unwrap_or(a.ts));
            } else if finished {
                // Killed or failed mid-way: it ran until the run stopped.
                finish(a, end.unwrap_or(a.ts));
                a.activity = "Stopped".into();
            }
        }
        if finished {
            wf.ended = Some(end.unwrap_or(wf.ts));
            wf.outcome = Some(run.status.clone());
            wf.ts = wf.ts.max(wf.ended.unwrap_or(0));
        }
    }
    if wf.agents.len() > MAX_WORKFLOW_AGENTS {
        let extra = wf.agents.len() - MAX_WORKFLOW_AGENTS;
        let mut drop = extra;
        wf.agents.retain(|a| {
            if drop > 0 && a.ended.is_some() {
                drop -= 1;
                false
            } else {
                true
            }
        });
    }
}

/// `<session>/workflows/<run>.json` for a workflow whose `dir` is
/// `<session>/subagents/workflows/<run>`.
pub fn run_file_path(dir: &str) -> Option<String> {
    let d = std::path::Path::new(dir);
    let run = d.file_name()?.to_str()?;
    let session = d.parent()?.parent()?.parent()?;
    Some(session.join("workflows").join(format!("{run}.json")).to_string_lossy().into_owned())
}

fn mtime_ms(p: &std::path::Path) -> Option<u64> {
    let m = std::fs::metadata(p).ok()?.modified().ok()?;
    Some(m.duration_since(std::time::UNIX_EPOCH).ok()?.as_millis() as u64)
}

/// [`sync_with`] with the files on disk (Linux paths, read through
/// [`crate::paths::local`] on Windows). The journal is re-read only when its
/// size or time changed; a run file only while the run is not known to be over.
pub fn sync_from_disk(wf: &mut Workflow) {
    let Some(dir) = wf.dir.clone() else { return };
    let dirp = crate::paths::local(&dir);
    let jp = dirp.join("journal.jsonl");
    let journal = read_journal_cached(&jp);
    let file_ms = mtime_ms(&jp);
    let run = run_file_path(&dir)
        .map(|p| crate::paths::local(&p))
        .and_then(|p| std::fs::read_to_string(p).ok())
        .and_then(|t| parse_run_file(&t));
    sync_with(wf, &journal, run.as_ref(), file_ms);
}

type JournalCache = std::sync::Mutex<std::collections::HashMap<std::path::PathBuf, (u64, u64, Vec<JournalAgent>)>>;

fn read_journal_cached(p: &std::path::Path) -> Vec<JournalAgent> {
    static CACHE: std::sync::OnceLock<JournalCache> = std::sync::OnceLock::new();
    let cache = CACHE.get_or_init(Default::default);
    let Ok(md) = std::fs::metadata(p) else { return Vec::new() };
    let key = (md.len(), mtime_ms(p).unwrap_or(0));
    if let Some((len, t, j)) = cache.lock().unwrap().get(p)
        && (*len, *t) == key
    {
        return j.clone();
    }
    let j = std::fs::read_to_string(p).map(|t| parse_journal(&t)).unwrap_or_default();
    let mut c = cache.lock().unwrap();
    if c.len() > 16 {
        c.clear();
    }
    c.insert(p.to_path_buf(), (key.0, key.1, j.clone()));
    j
}

// ---------------------------------------------------------------------------
// What the rows say
// ---------------------------------------------------------------------------

impl Workflow {
    pub fn is_running(&self) -> bool {
        self.ended.is_none()
    }

    /// Agents still running.
    pub fn running_agents(&self) -> usize {
        self.agents.iter().filter(|a| a.ended.is_none()).count()
    }

    /// Phase titles in order: the known list, then any phase an agent reports
    /// that is not in it (first seen first).
    pub fn phase_titles(&self) -> Vec<String> {
        let mut out = self.phases.clone();
        for a in &self.agents {
            if let Some(p) = &a.phase
                && !out.contains(p)
            {
                out.push(p.clone());
            }
        }
        out
    }

    /// (k, n): the latest phase that has an agent (1-based, 0 = none yet) and
    /// how many phases there are, when the list is known. A completed run is at
    /// its last phase.
    pub fn phase_progress(&self) -> (usize, Option<usize>) {
        let titles = self.phase_titles();
        let n = (!self.phases.is_empty()).then_some(self.phases.len());
        let mut k = self.agents.iter().filter_map(|a| titles.iter().position(|t| Some(t) == a.phase.as_ref())).max().map_or(0, |i| i + 1);
        if self.outcome.as_deref() == Some("completed")
            && let Some(n) = n
        {
            k = n;
        }
        (k, n)
    }

    /// "phase 2/3 · 9 agents"; parts that are not known are left out, and a run
    /// that has shown nothing yet says "starting".
    pub fn summary_line(&self) -> String {
        let mut parts = Vec::new();
        match self.phase_progress() {
            (0, _) => {}
            (k, Some(n)) => parts.push(format!("phase {k}/{n}")),
            (k, None) => parts.push(format!("phase {k}")),
        }
        let n = self.agents.len();
        if n > 0 {
            parts.push(format!("{n} agent{}", if n == 1 { "" } else { "s" }));
        }
        if parts.is_empty() { "starting".into() } else { parts.join(" · ") }
    }

    /// The agents under their phase, phases in order; agents with no known
    /// phase come last under an empty title. Empty phases are left out.
    pub fn groups(&self) -> Vec<(String, Vec<&SubAgent>)> {
        let mut out: Vec<(String, Vec<&SubAgent>)> = Vec::new();
        for t in self.phase_titles() {
            let members: Vec<&SubAgent> = self.agents.iter().filter(|a| a.phase.as_deref() == Some(t.as_str())).collect();
            if !members.is_empty() {
                out.push((t, members));
            }
        }
        let rest: Vec<&SubAgent> = self.agents.iter().filter(|a| a.phase.is_none()).collect();
        if !rest.is_empty() {
            out.push((String::new(), rest));
        }
        out
    }
}

/// Drop finished workflows after [`crate::live::AGENT_DONE_KEEP_MS`], silent
/// ones after [`crate::live::AGENT_STALE_MS`], then the oldest (finished first)
/// beyond [`MAX_WORKFLOWS`].
pub fn prune(wfs: &mut Vec<Workflow>, now: u64) {
    use crate::live::{AGENT_DONE_KEEP_MS, AGENT_STALE_MS};
    wfs.retain(|w| match w.ended {
        Some(end) => now.saturating_sub(end) <= AGENT_DONE_KEEP_MS,
        None => now.saturating_sub(w.ts) <= AGENT_STALE_MS,
    });
    while wfs.len() > MAX_WORKFLOWS {
        let i = wfs.iter().position(|w| w.ended.is_some()).unwrap_or(0);
        wfs.remove(i);
    }
}

// ---------------------------------------------------------------------------
// The hook side
// ---------------------------------------------------------------------------

fn is_pending(w: &Workflow) -> bool {
    w.id.starts_with("pending-")
}

/// `tool_response` as an object (Claude Code may also send it as a JSON string).
fn response(v: &Value) -> Value {
    match v.get("tool_response") {
        Some(Value::String(t)) => serde_json::from_str(t).unwrap_or(Value::Null),
        Some(r) => r.clone(),
        None => Value::Null,
    }
}

fn read_meta(path: &str) -> ScriptMeta {
    std::fs::read_to_string(crate::paths::local(path)).map(|t| script_meta(&t)).unwrap_or_default()
}

/// The session's own `Workflow` tool events (no `agent_id`). Returns true when
/// the event was one of them.
pub fn track_launch(wfs: &mut Vec<Workflow>, v: &Value, event: &str, now: u64) -> bool {
    if s(v, "tool_name") != Some("Workflow") || s(v, "agent_id").is_some() {
        return false;
    }
    let input = v.get("tool_input").unwrap_or(&Value::Null);
    match event {
        "PreToolUse" => {
            let script_path = s(input, "scriptPath");
            let meta = match (s(input, "script"), script_path) {
                (Some(src), _) => script_meta(src),
                (None, Some(p)) => read_meta(p),
                _ => ScriptMeta::default(),
            };
            wfs.push(Workflow {
                id: format!("pending-{now}"),
                name: meta.name.unwrap_or_else(|| "Workflow".into()),
                started: now,
                ts: now,
                phases: meta.phases,
                script: script_path.map(str::to_owned),
                ..Default::default()
            });
        }
        "PostToolUse" => {
            let r = response(v);
            let Some(run) = s(&r, "runId") else { return true };
            let i = match wfs.iter().position(|w| w.id == run).or_else(|| wfs.iter().rposition(is_pending)) {
                Some(i) => i,
                None => {
                    // Hook added mid-launch: list it from the answer alone.
                    wfs.push(Workflow { started: now, ..Default::default() });
                    wfs.len() - 1
                }
            };
            let w = &mut wfs[i];
            w.id = run.to_owned();
            if let Some(n) = s(&r, "workflowName") {
                w.name = n.to_owned();
            }
            if let Some(x) = s(&r, "summary") {
                w.summary = crate::live::first_line(x, 160);
            }
            w.dir = s(&r, "transcriptDir").map(str::to_owned).or(w.dir.take());
            if let Some(p) = s(&r, "scriptPath") {
                w.script = Some(p.to_owned());
            }
            if w.phases.is_empty()
                && let Some(p) = &w.script
            {
                w.phases = read_meta(p).phases;
            }
            w.ts = now;
            // The tool answers at once while the run goes on; only a different
            // status is an ending (the run file gives the real one later).
            if let Some(st) = s(&r, "status").filter(|st| matches!(*st, "completed" | "failed" | "killed")) {
                w.ended = Some(now);
                w.outcome = Some(st.to_owned());
            }
        }
        "PostToolUseFailure" => {
            // Denied or failed launch: its placeholder never becomes a run.
            if let Some(i) = wfs.iter().rposition(is_pending) {
                wfs.remove(i);
            }
        }
        _ => return false,
    }
    true
}

/// A turn ended or a new one began: launches still without a run id after a
/// few seconds were denied or interrupted.
pub fn drop_stale_pending(wfs: &mut Vec<Workflow>, now: u64) {
    wfs.retain(|w| !is_pending(w) || now.saturating_sub(w.started) < 5_000);
}

/// The run id in a path like `.../subagents/workflows/<run>/agent-<id>.jsonl`.
fn run_in_path(path: &str) -> Option<&str> {
    let rest = path.split("/subagents/workflows/").nth(1)?;
    rest.split('/').next().filter(|r| !r.is_empty())
}

/// Which workflow a new, unknown agent belongs to: the one its transcript path
/// names, else (for agents of type `workflow-subagent`, or agents no Agent call
/// announced: `announced` false) the newest running one. `None` = not a workflow agent.
pub fn target(wfs: &[Workflow], v: &Value, announced: bool) -> Option<usize> {
    let by_path = ["agent_transcript_path", "transcript_path"].iter().filter_map(|k| s(v, k)).find_map(run_in_path);
    let kind = s(v, "agent_type").unwrap_or("");
    if let Some(run) = by_path {
        return wfs.iter().position(|w| w.id == run);
    }
    if kind == WORKFLOW_AGENT || (!announced && !kind.is_empty()) {
        return wfs.iter().rposition(|w| w.ended.is_none());
    }
    None
}

/// Where a workflow agent's transcript is, when the run's folder is known.
pub fn agent_transcript(w: &Workflow, id: &str) -> Option<String> {
    w.dir.as_ref().map(|d| format!("{d}/agent-{id}.jsonl"))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A de-personalised copy of a real 2-phase run file (agent ids and labels invented).
    const RUN: &str = include_str!("../tests/fixtures/workflow-run.json");
    const JOURNAL: &str = include_str!("../tests/fixtures/workflow-journal.jsonl");
    const SCRIPT: &str = include_str!("../tests/fixtures/workflow-script.js");

    #[test]
    fn the_script_meta_gives_name_and_phase_titles() {
        let m = script_meta(SCRIPT);
        assert_eq!(m.name.as_deref(), Some("research-and-verify"));
        assert_eq!(m.phases, ["Research", "Verify", "Recommend"]);
        // Later `title:` keys (inside the prompts' own objects) are not phases.
        assert_eq!(script_meta("const x = { phases: [] }; const y = [{ title: 'z' }]").phases, Vec::<String>::new());
        assert_eq!(script_meta("not javascript at all").phases.len(), 0);
    }

    #[test]
    fn the_run_file_gives_phases_agents_and_the_end() {
        let r = parse_run_file(RUN).unwrap();
        assert_eq!((r.name.as_str(), r.status.as_str()), ("research-and-verify", "completed"));
        assert_eq!(r.phases, ["Research", "Verify", "Recommend"]);
        assert_eq!(r.agents.len(), 4);
        assert_eq!(r.agents[0], RunAgent { id: "a1".into(), label: "research:github".into(), phase: Some("Research".into()), done: true, started_at: Some(1_000_000), duration_ms: Some(60_000) });
        assert_eq!(r.end_ms(), Some(1_000_000 + 300_000));
        assert!(parse_run_file("{").is_none());
    }

    #[test]
    fn the_journal_gives_labels_phases_and_who_finished() {
        let j = parse_journal(JOURNAL);
        assert_eq!(j.len(), 3);
        assert_eq!((j[0].label.as_str(), j[0].phase.as_deref(), j[0].done), ("research:github", Some("Research"), true));
        assert_eq!((j[2].label.as_str(), j[2].done), ("verify:github", false));
    }

    fn running() -> Workflow {
        Workflow {
            id: "wf_test-1".into(),
            name: "research-and-verify".into(),
            started: 1_000_000,
            ts: 1_000_500,
            phases: vec!["Research".into(), "Verify".into(), "Recommend".into()],
            agents: vec![
                SubAgent { id: Some("a1".into()), kind: WORKFLOW_AGENT.into(), desc: WORKFLOW_AGENT.into(), started: 1_000_100, ts: 1_050_000, ..Default::default() },
                SubAgent { id: Some("a2".into()), kind: WORKFLOW_AGENT.into(), desc: WORKFLOW_AGENT.into(), started: 1_000_200, ts: 1_000_300, ..Default::default() },
            ],
            ..Default::default()
        }
    }

    #[test]
    fn the_journal_labels_the_hooks_agents_and_adds_missed_ones() {
        let mut w = running();
        sync_with(&mut w, &parse_journal(JOURNAL), None, Some(2_000_000));
        assert_eq!(w.agents.len(), 3, "a3 was never seen by a hook");
        assert_eq!((w.agents[0].desc.as_str(), w.agents[0].phase.as_deref()), ("research:github", Some("Research")));
        assert_eq!(w.agents[0].ended, Some(1_050_000), "finished: its last hook time");
        assert!(w.agents[1].ended.is_some(), "a2 has a result line");
        assert_eq!((w.agents[2].started, w.agents[2].ended), (0, None), "a missed agent has no invented start");
        assert!(w.is_running());
        assert_eq!(w.phase_progress(), (2, Some(3)));
        assert_eq!(w.summary_line(), "phase 2/3 · 3 agents");
    }

    #[test]
    fn the_run_file_finishes_the_workflow() {
        let mut w = running();
        sync_with(&mut w, &parse_journal(JOURNAL), parse_run_file(RUN).as_ref(), Some(2_000_000));
        assert_eq!(w.ended, Some(1_300_000));
        assert_eq!(w.outcome.as_deref(), Some("completed"));
        assert!(!w.is_running() && w.agents.iter().all(|a| a.ended.is_some()));
        assert_eq!(w.agents.len(), 4);
        assert_eq!(w.phase_progress(), (3, Some(3)), "a completed run is at its last phase");
        assert_eq!(w.summary_line(), "phase 3/3 · 4 agents");
        let g = w.groups();
        assert_eq!(g.iter().map(|(t, a)| (t.as_str(), a.len())).collect::<Vec<_>>(), [("Research", 2), ("Verify", 1), ("Recommend", 1)]);
    }

    #[test]
    fn a_killed_run_stops_its_agents_and_says_so() {
        let mut run = parse_run_file(RUN).unwrap();
        run.status = "killed".into();
        run.agents[3].done = false;
        let mut w = running();
        sync_with(&mut w, &[], Some(&run), None);
        assert_eq!(w.outcome.as_deref(), Some("killed"));
        let last = w.agents.iter().find(|a| a.id.as_deref() == Some("a4")).unwrap();
        assert_eq!((last.ended, last.activity.as_str()), (Some(1_300_000), "Stopped"));
        assert_eq!(w.phase_progress().0, 3, "killed: shows where it got to, not n/n");
    }

    #[test]
    fn nothing_known_says_starting_and_never_invents_numbers() {
        let w = Workflow { id: "pending-1".into(), name: "Workflow".into(), ..Default::default() };
        assert_eq!(w.summary_line(), "starting");
        let no_phases = Workflow { agents: vec![SubAgent::default(), SubAgent::default()], ..Default::default() };
        assert_eq!(no_phases.summary_line(), "2 agents");
        let unknown_total = Workflow { agents: vec![SubAgent { phase: Some("Only".into()), ..Default::default() }], ..Default::default() };
        assert_eq!(unknown_total.summary_line(), "phase 1 · 1 agent");
    }

    #[test]
    fn the_run_file_sits_next_to_the_session_not_the_agents() {
        assert_eq!(run_file_path("/h/.claude/projects/-h/sess/subagents/workflows/wf_x-1").as_deref(), Some("/h/.claude/projects/-h/sess/workflows/wf_x-1.json"));
    }

    #[test]
    fn finished_and_silent_workflows_expire() {
        let day = 24 * 3_600_000;
        let mut v = vec![
            Workflow { id: "a".into(), ended: Some(1_000), ts: 1_000, ..Default::default() },
            Workflow { id: "b".into(), ts: 1_000, ..Default::default() },
            Workflow { id: "c".into(), ts: day, ..Default::default() },
        ];
        prune(&mut v, day + 1);
        assert_eq!(v.iter().map(|w| w.id.as_str()).collect::<Vec<_>>(), ["c"]);
    }

    /// Reads every run on this machine (counts only, no text printed).
    #[test]
    #[ignore = "reads ~/.claude/projects on this machine"]
    fn real_runs_on_this_machine_parse() {
        let root = crate::paths::home().join(".claude/projects");
        let (mut runs, mut agents, mut scripts, mut with_phases) = (0, 0, 0, 0);
        for proj in std::fs::read_dir(&root).unwrap().flatten() {
            for sess in std::fs::read_dir(proj.path()).into_iter().flatten().flatten() {
                for f in std::fs::read_dir(sess.path().join("workflows")).into_iter().flatten().flatten() {
                    let p = f.path();
                    if p.extension().is_some_and(|e| e == "json") {
                        let r = parse_run_file(&std::fs::read_to_string(&p).unwrap()).expect("run file");
                        assert!(!r.name.is_empty() && !r.phases.is_empty(), "{p:?}");
                        runs += 1;
                        agents += r.agents.len();
                    }
                }
                for f in std::fs::read_dir(sess.path().join("workflows/scripts")).into_iter().flatten().flatten() {
                    scripts += 1;
                    let m = script_meta(&std::fs::read_to_string(f.path()).unwrap());
                    assert!(m.name.is_some(), "{:?}", f.path());
                    with_phases += !m.phases.is_empty() as usize;
                }
            }
        }
        eprintln!("{runs} runs, {agents} agents, {scripts} scripts, {with_phases} with phases");
        assert!(runs > 0);
    }
}
