//! What the sessions made and changed, from the whole of their conversations, for the search. Those files can be more than a
//! gigabyte: they are read a line at a time, on the Linux side, and only the lines that matter are parsed. How far each
//! was read is kept, so the next time only what is new is looked at.
use crate::agent::Agent;
use crate::proto::{Request, SessionInfo};
use crate::transcript::{self, Item, Transcript};
use anyhow::Result;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::io::{BufRead, BufReader, Seek, SeekFrom};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Thing {
    pub path: String,
    /// What it was called when it was published; empty: its file's name says it.
    pub title: String,
    pub url: Option<String>,
    /// Published or sent, not only written.
    pub made: bool,
    /// Unix ms of the last time.
    pub at: u64,
}

/// One conversation, read as far as `upto`.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Known {
    upto: u64,
    things: Vec<Thing>,
}

#[derive(Debug, Serialize)]
pub struct Found {
    pub session: String,
    #[serde(flatten)]
    pub thing: Thing,
}

/// So many files are kept of one conversation, the newest; what was published always is.
const KEEP: usize = 3000;
/// A call that has no result after this much more was interrupted.
const WAIT: u64 = 64 << 20;
/// A longer line is a picture or the like.
const LONG: usize = 24 << 20;
const TOOLS: [&str; 8] = ["Artifact", "publish_files", "SendUserFile", "Write", "Edit", "MultiEdit", "NotebookEdit", "write_file"];

fn has(line: &[u8], what: &str) -> bool {
    memchr::memmem::find(line, what.as_bytes()).is_some()
}

/// The ids that this line has the results of.
fn results(line: &[u8]) -> impl Iterator<Item = &str> {
    const KEY: &[u8] = b"\"tool_use_id\":\"";
    memchr::memmem::find_iter(line, KEY).filter_map(|i| {
        let rest = &line[i + KEY.len()..];
        std::str::from_utf8(&rest[..memchr::memchr(b'"', rest)?]).ok()
    })
}

impl Known {
    /// What came to the file since the last time.
    pub fn read(&mut self, file: &Path) -> std::io::Result<()> {
        let mut f = std::fs::File::open(file)?;
        if f.metadata()?.len() < self.upto {
            *self = Known::default(); // another file in its place
        }
        f.seek(SeekFrom::Start(self.upto))?;
        let mut r = BufReader::with_capacity(1 << 20, f);
        let agy = file.ends_with("transcript.jsonl");
        let mut at = self.upto;
        let mut t = Transcript::default();
        // Calls without a result yet, and where their line begins: the next reading starts there.
        let mut open: HashMap<String, u64> = HashMap::new();
        let mut line = Vec::new();
        loop {
            line.clear();
            let n = r.read_until(b'\n', &mut line)? as u64;
            if n == 0 || line.last() != Some(&b'\n') {
                break; // the end, or a line that is still being written
            }
            let from = at;
            at += n;
            if agy {
                if let Ok(s) = std::str::from_utf8(&line) {
                    t.push_line(s);
                }
                continue;
            }
            if line.len() < LONG {
                let call = has(&line, "\"tool_use\"") && TOOLS.iter().any(|n| has(&line, &format!("{n}\"")));
                let result = !open.is_empty() && results(&line).any(|id| open.contains_key(id));
                if (call || result) && let Ok(s) = std::str::from_utf8(&line) {
                    let had = t.items.len();
                    t.push_line(s);
                    for i in &t.items[had..] {
                        if let Item::Tool(c) = i && !c.files.is_empty() && TOOLS.iter().any(|n| c.name.ends_with(n)) {
                            open.insert(c.id.clone(), from);
                        }
                    }
                    // Not by the id alone: Claude Code writes it down when a call starts, too.
                    for i in &t.items {
                        if let Item::Tool(c) = i && c.result.is_some() {
                            open.remove(&c.id);
                        }
                    }
                }
            }
            open.retain(|_, began| at - *began < WAIT);
            if open.is_empty() {
                if !t.items.is_empty() {
                    self.take(std::mem::take(&mut t));
                }
                self.upto = at;
            }
        }
        if agy {
            // Small, and its results have no ids: read whole each time.
            self.things.clear();
        }
        self.take(t);
        self.trim();
        Ok(())
    }

    fn take(&mut self, t: Transcript) {
        let at = t.last_ms.unwrap_or(0);
        for i in t.items {
            let Item::Tool(c) = i else { continue };
            if !TOOLS.iter().any(|n| c.name.ends_with(n)) || c.result.as_ref().is_none_or(|r| r.error) {
                continue;
            }
            for path in c.files {
                let made = c.made.clone();
                let link = made.as_ref().and_then(|m| m.url.as_deref());
                // One file can have been published as two pages: those are two things.
                let same = |o: &Thing| if link.is_some() && o.url.is_some() { o.url.as_deref() == link } else { o.path == path };
                let old = self.things.iter().rposition(same).map(|i| self.things.remove(i));
                let title = made.as_ref().map(|m| m.title.clone()).filter(|t| !t.is_empty()).or_else(|| old.as_ref().map(|o| o.title.clone())).unwrap_or_default();
                let url = made.as_ref().and_then(|m| m.url.clone()).or_else(|| old.as_ref().and_then(|o| o.url.clone()));
                self.things.push(Thing { path, title, url, made: made.is_some() || old.is_some_and(|o| o.made), at });
            }
        }
    }

    fn trim(&mut self) {
        let mut over = self.things.len().saturating_sub(KEEP);
        self.things.retain(|t| t.made || over == 0 || { over -= 1; false });
    }
}

fn conversation(s: &SessionInfo, records: &HashMap<String, crate::live::HookRecord>) -> Option<PathBuf> {
    let id = crate::live::record_for(records, s).and_then(|r| r.session_id.clone()).or_else(|| Agent::conversation(&s.argv).map(str::to_string))?;
    match Agent::of(&s.argv) {
        Agent::Claude => Some(transcript::session_file(&s.cwd, &id)),
        Agent::Gemini => Some(transcript::agy_file(&id)),
        _ => None,
    }
    .filter(|p| p.is_file())
}

/// `marigold made`: of every session in the list, the newest first.
pub fn all() -> Result<Vec<Found>> {
    let sessions = crate::client::request(&Request::List)?.sessions;
    let records = crate::live::read_all(&crate::live::status_dir());
    let of: Vec<(String, PathBuf)> = sessions.iter().filter_map(|s| Some((s.name.clone(), conversation(s, &records)?))).collect();
    let kept = crate::paths::bases()[1].join("marigold/made.json");
    let mut known: HashMap<PathBuf, Known> = std::fs::read(&kept).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
    let files: HashSet<PathBuf> = of.iter().map(|(_, f)| f.clone()).collect();
    known.retain(|f, _| files.contains(f));
    let todo = std::sync::Mutex::new(files.into_iter().map(|f| (known.remove(&f).unwrap_or_default(), f)).collect::<Vec<_>>());
    let done = std::sync::Mutex::new(HashMap::new());
    // Three at a time: one very long one doesn't hold up the others, and the computer stays free.
    std::thread::scope(|s| {
        for _ in 0..3 {
            s.spawn(|| loop {
                let Some((mut k, f)) = todo.lock().unwrap().pop() else { break };
                let _ = k.read(&f);
                done.lock().unwrap().insert(f, k);
            });
        }
    });
    let known = done.into_inner().unwrap();
    let new = kept.with_extension(format!("json.{}", std::process::id()));
    if kept.parent().is_some_and(|d| std::fs::create_dir_all(d).is_ok()) && std::fs::write(&new, serde_json::to_vec(&known)?).is_ok() {
        let _ = std::fs::rename(&new, &kept);
    }
    let mut out: Vec<Found> = of.iter().flat_map(|(n, f)| known.get(f).into_iter().flat_map(|k| &k.things).map(|t| Found { session: n.clone(), thing: t.clone() })).collect();
    out.sort_by_key(|f| std::cmp::Reverse(f.thing.at));
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::io::Write;

    fn call(id: &str, name: &str, input: serde_json::Value) -> String {
        format!("{}\n", json!({"type":"assistant","timestamp":"2026-12-21T10:00:00Z","message":{"role":"assistant","content":[{"type":"tool_use","id":id,"name":name,"input":input}]}}))
    }
    fn result(id: &str, said: &str, error: bool) -> String {
        format!("{}\n", json!({"type":"user","timestamp":"2026-12-21T10:00:01Z","message":{"role":"user","content":[{"type":"tool_result","tool_use_id":id,"content":said,"is_error":error}]}}))
    }

    #[test]
    fn a_call_that_only_began_isnt_done_and_one_file_can_be_two_pages() {
        let path = std::env::temp_dir().join(format!("made-two-{}.jsonl", std::process::id()));
        let publish = |id: &str, title: &str| call(id, "mcp__claude-artifacts__publish_files", json!({"title": title, "files": [{"as": "index.html", "path": "/w/index.html"}]}));
        let began = |id: &str| format!("{}\n", json!({"type": "call-started", "tool_use_id": id}));
        let link = |id: &str, page: &str| result(id, &format!("https://claude.ai/artifact/{page}"), false);
        std::fs::write(&path, publish("1", "Tides") + &began("1") + &link("1", "A1") + &publish("2", "Moons") + &link("2", "B2") + &publish("3", "") + &link("3", "A1")).unwrap();
        let mut k = Known::default();
        k.read(&path).unwrap();
        std::fs::remove_file(&path).unwrap();
        assert_eq!(k.things.iter().map(|t| t.title.as_str()).collect::<Vec<_>>(), ["Moons", "Tides"]);
    }

    #[test]
    fn it_goes_on_where_it_stopped_and_keeps_the_name_of_a_page() {
        let dir = std::env::temp_dir().join(format!("made-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("a.jsonl");
        let page = |title: Option<&str>| json!({"title": title, "files": [{"as": "index.html", "path": "/w/index.html"}]});
        let mut text = call("1", "mcp__claude-artifacts__publish_files", page(Some("Tide tables"))) + &result("1", "https://claude.ai/artifact/AyUs9", false);
        text += &(call("2", "Edit", json!({"file_path": "/w/a.rs", "old_string": "a", "new_string": "b"})) + &result("2", "no", true));
        text += &(call("3", "Read", json!({"file_path": "/w/read.rs"})) + &result("3", "x", false));
        std::fs::write(&path, &text).unwrap();
        let mut k = Known::default();
        k.read(&path).unwrap();
        let said = |k: &Known| k.things.iter().map(|t| format!("{} {} {} {}", t.path, t.title, t.url.as_deref().unwrap_or("-"), t.made)).collect::<Vec<_>>();
        assert_eq!(said(&k), ["/w/index.html Tide tables https://claude.ai/artifact/AyUs9 true"], "what failed or was only read isn't there");
        assert_eq!(k.upto, text.len() as u64);
        // A call whose result isn't there yet, and half a line.
        let mut f = std::fs::OpenOptions::new().append(true).open(&path).unwrap();
        f.write_all((call("4", "Write", json!({"file_path": "/w/b.md", "content": "x"})) + "{\"type\":").as_bytes()).unwrap();
        k.read(&path).unwrap();
        assert_eq!((said(&k).len(), k.upto), (1, text.len() as u64));
        f.write_all(("\"x\"}\n".to_string() + &result("4", "ok", false) + &call("5", "mcp__claude-artifacts__publish_files", page(None)) + &result("5", "ok", false)).as_bytes()).unwrap();
        k.read(&path).unwrap();
        assert_eq!(said(&k), ["/w/b.md  - false", "/w/index.html Tide tables https://claude.ai/artifact/AyUs9 true"], "published again without a title");
        let again = k.clone();
        k.read(&path).unwrap();
        assert_eq!(k, again);
        std::fs::write(&path, result("9", "x", false)).unwrap();
        k.read(&path).unwrap();
        assert!(k.things.is_empty(), "another file in its place");
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
