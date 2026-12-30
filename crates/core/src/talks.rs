//! What the sessions say to each other, for the group chat in the window.
//!
//! `hub.log`, which the keeper writes, has who, to whom, when and what became of it, but only the beginning of each message. The hook
//! of the session that sends one (or that gets one from Gemini) sees all of it and keeps it in `hub-texts.jsonl`. Here the two are put
//! together. A message that no hook saw stays cut, and says so.

use serde::{Deserialize, Serialize};
#[cfg(unix)]
use serde_json::Value;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

/// `hub.log` keeps this many characters of a message.
const KEPT: usize = 160;
/// So much of the end of each file is read.
const TAIL: u64 = 1 << 20;
/// Above this the older half of the kept texts goes.
#[cfg(unix)]
const MOST: u64 = 4 << 20;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Talk {
    /// When it was sent (ms).
    pub at: u64,
    pub from: String,
    pub to: String,
    pub text: String,
    /// Only the beginning was kept.
    pub cut: bool,
    pub state: Fate,
    /// A person wrote it in the group chat: `from` and `to` are empty, and this is who got it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub you: Option<You>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct You {
    pub to: Vec<crate::group::Got>,
    /// "Everybody stop".
    pub stop: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Fate {
    Arrived,
    Waits,
    /// It was still busy after a quarter of an hour.
    TooLate,
    /// The session ended.
    Gone,
    /// Too many in ten minutes.
    TooMany,
    /// Another reason.
    Lost,
}

#[derive(Serialize, Deserialize)]
struct Whole {
    to: String,
    text: String,
}

fn log() -> PathBuf {
    crate::paths::log_path().with_file_name("hub.log")
}
fn texts() -> PathBuf {
    crate::paths::log_path().with_file_name("hub-texts.jsonl")
}

fn fate(what: &str) -> Fate {
    match what {
        w if w.starts_with("delivered") => Fate::Arrived,
        w if w.starts_with("queued") => Fate::Waits,
        w if w.contains("still busy") => Fate::TooLate,
        w if w.contains("rate limit") => Fate::TooMany,
        w if w.contains("(session gone)") || w.contains("(exited)") => Fate::Gone,
        _ => Fate::Lost,
    }
}

/// `1796473041094 a -> b: delivered: What is…`
fn line(l: &str) -> Option<(u64, &str, &str, &str, &str)> {
    let (at, rest) = l.split_once(' ')?;
    let (from, rest) = rest.split_once(" -> ")?;
    let (to, rest) = rest.split_once(": ")?;
    let (what, text) = rest.split_once(": ").or_else(|| rest.strip_suffix(':').map(|w| (w, "")))?;
    Some((at.parse().ok()?, from, to, what, text))
}

/// As the log has the beginning of a text.
fn short(text: &str) -> String {
    text.trim().replace('\n', " ⏎ ").chars().take(KEPT).collect()
}

/// The messages in the log, the oldest first, each once: one that waited and then arrived has two lines there.
fn put_together(log: &str, texts: &str) -> Vec<Talk> {
    let mut all: Vec<(Talk, &str)> = Vec::new();
    for (at, from, to, what, text) in log.lines().filter_map(line) {
        let state = fate(what);
        let end = text.trim_end();
        // What became of one that waited. Its names can be others by now, so the text decides, and the time is that of the sending.
        if (what.starts_with("dropped") || what.contains("(from queue)") || what.contains("hook"))
            && let Some((t, _)) = all.iter_mut().rev().take(400).find(|(t, s)| t.state == Fate::Waits && s.trim_end() == end && (t.to == to || t.from == from))
        {
            t.state = state;
            continue;
        }
        all.push((Talk { at, from: from.into(), to: to.into(), text: text.replace(" ⏎ ", "\n"), cut: text.chars().count() >= KEPT, state, you: None }, text));
    }
    let whole: std::collections::HashMap<String, String> = texts.lines().filter_map(|l| serde_json::from_str::<Whole>(l).ok()).map(|w| (short(&w.text).trim_end().to_string(), w.text)).collect();
    all.into_iter()
        .map(|(mut t, s)| {
            if t.cut && let Some(w) = whole.get(s.trim_end()) {
                (t.text, t.cut) = (w.trim().to_string(), false);
            }
            t
        })
        .collect()
}

/// What a person wrote there, in its place.
fn with_yours(mut all: Vec<Talk>, yours: Vec<crate::group::Said>) -> Vec<Talk> {
    all.extend(yours.into_iter().map(|s| Talk { at: s.at, from: String::new(), to: String::new(), text: s.text, cut: false, state: Fate::Arrived, you: Some(You { to: s.to, stop: s.stop }) }));
    all.sort_by_key(|t| t.at);
    all
}

/// The end of a file, from the beginning of a line.
fn tail(path: &Path) -> String {
    let read = || -> std::io::Result<String> {
        let mut f = std::fs::File::open(path)?;
        let from = f.metadata()?.len().saturating_sub(TAIL);
        f.seek(SeekFrom::Start(from))?;
        let mut b = Vec::new();
        f.take(TAIL + 65536).read_to_end(&mut b)?;
        let s = String::from_utf8_lossy(&b).into_owned();
        Ok(if from > 0 { s.split_once('\n').map(|x| x.1.to_string()).unwrap_or_default() } else { s })
    };
    read().unwrap_or_default()
}

/// Changes with every message.
pub fn stamp() -> String {
    let len = |p: PathBuf| std::fs::metadata(p).map_or(0, |m| m.len());
    format!("{}.{}.{}", len(log()), len(texts()), crate::group::len())
}

/// The last `most` of them, the oldest first.
pub fn read(most: usize) -> Vec<Talk> {
    let mut all = with_yours(put_together(&tail(&log()), &tail(&texts())), crate::group::read());
    all.drain(..all.len().saturating_sub(most));
    all
}

/// What this hook event has whole: one that the session just sent, or those that came to it from others than Claude (whose own hook has
/// kept them already).
#[cfg(unix)]
fn seen(v: &Value, name: &str) -> Vec<(String, String)> {
    let s = |v: &Value| v.as_str().unwrap_or_default().to_string();
    match v["hook_event_name"].as_str() {
        Some("PostToolUse") if v["tool_name"].as_str().is_some_and(|t| t.starts_with("mcp__marigold") && t.ends_with("__send_message")) => {
            vec![(s(&v["tool_input"]["to"]), s(&v["tool_input"]["text"]))]
        }
        Some("UserPromptSubmit") => arrived(v["prompt"].as_str().unwrap_or_default(), name),
        _ => Vec::new(),
    }
}

/// The messages in what was typed into a session, or handed to it by its hook (that can be several).
pub fn arrived(text: &str, name: &str) -> Vec<(String, String)> {
    const HEAD: &str = "[Marigold hub: message ";
    if !text.starts_with(HEAD) {
        return Vec::new();
    }
    text.split(&format!("\n\n{HEAD}"))
        .map(|m| m.strip_prefix(HEAD).unwrap_or(m))
        .filter(|m| !m.starts_with("from the Claude session"))
        .filter_map(|m| m.split_once('\n'))
        .map(|(_, body)| (name.to_string(), body.to_string()))
        .collect()
}

/// Called by the hook with every event of a session.
#[cfg(unix)]
pub fn keep(v: &Value, name: &str) {
    write(&texts(), &seen(v, name));
}
#[cfg(unix)]
pub fn keep_mail(mail: &str, name: &str) {
    write(&texts(), &arrived(mail, name));
}
/// The sessions and their hooks run in Linux.
#[cfg(not(unix))]
pub fn keep_mail(_: &str, _: &str) {}

#[cfg(unix)]
fn write(path: &Path, all: &[(String, String)]) {
    use std::io::Write;
    use std::os::unix::fs::OpenOptionsExt;
    // What fits in the log is whole there.
    let lines: String = all.iter().filter(|(_, t)| short(t).chars().count() >= KEPT).filter_map(|(to, text)| serde_json::to_string(&Whole { to: to.clone(), text: text.clone() }).ok()).map(|l| l + "\n").collect();
    if lines.is_empty() {
        return;
    }
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    if std::fs::metadata(path).is_ok_and(|m| m.len() > MOST) {
        let new = path.with_extension(format!("{}.new", std::process::id()));
        let half = tail(path);
        let put = std::fs::OpenOptions::new().create(true).truncate(true).write(true).mode(0o600).open(&new).and_then(|mut f| f.write_all(half.as_bytes()));
        let _ = put.and_then(|()| std::fs::rename(&new, path));
    }
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).mode(0o600).open(path) {
        let _ = f.write_all(lines.as_bytes());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_message_is_there_once_whatever_became_of_it() {
        let log = "1 a -> b: queued (target busy): hi: there\n2 a -> c: delivered: one ⏎ two\n3 a -> b: delivered (by the session's hook, nothing typed): hi: there\n\
                   4 c -> a: refused (rate limit): no\n5 b -> a: queued (target busy): late\nnonsense\n6 b -> a: dropped (still busy after 15 min): late\n7 a -> b: queued (target busy): now\n8 a -> b: delivered: hi: there\n";
        let all = put_together(log, "");
        let is: Vec<_> = all.iter().map(|t| (t.at, t.text.as_str(), t.state)).collect();
        assert_eq!(is, [(1, "hi: there", Fate::Arrived), (2, "one\ntwo", Fate::Arrived), (4, "no", Fate::TooMany), (5, "late", Fate::TooLate), (7, "now", Fate::Waits), (8, "hi: there", Fate::Arrived)]);
        assert!(all.iter().all(|t| !t.cut));
    }

    #[test]
    fn a_persons_own_stand_in_their_place() {
        use crate::group::{Got, How, Said};
        let to = vec![Got { name: "a".into(), how: How::Told, why: None, back: None }];
        let all = with_yours(put_together("1 a -> b: delivered: one\n5 b -> a: delivered: two\n", ""), vec![Said { at: 3, text: "hello".into(), stop: false, to: to.clone() }]);
        assert_eq!(all.iter().map(|t| t.text.as_str()).collect::<Vec<_>>(), ["one", "hello", "two"]);
        assert_eq!(all[1].you, Some(You { to, stop: false }));
        assert!(serde_json::to_value(&all[0]).unwrap().get("you").is_none());
    }

    #[test]
    fn a_long_one_is_whole_when_a_hook_saw_it() {
        let long = format!("First line\n\n{}\nthe end", "word ".repeat(60));
        let other = "x".repeat(300);
        let v = serde_json::json!({ "hook_event_name": "PostToolUse", "tool_name": "mcp__marigold__send_message", "tool_input": { "to": "b", "text": long } });
        let texts: String = seen(&v, "a").iter().map(|(to, text)| serde_json::to_string(&Whole { to: to.clone(), text: text.clone() }).unwrap() + "\n").collect();
        let log = format!("1 a -> b: delivered: {}\n2 a -> b: delivered: {}\n", short(&long), short(&other));
        let all = put_together(&log, &texts);
        assert_eq!((all[0].text.as_str(), all[0].cut), (long.as_str(), false));
        assert_eq!((all[1].text.chars().count(), all[1].cut), (KEPT, true));
        assert!(seen(&serde_json::json!({ "hook_event_name": "PostToolUse", "tool_name": "Bash", "tool_input": {} }), "a").is_empty());
    }

    #[test]
    fn what_came_is_kept_unless_claudes_own_hook_did() {
        let (g, c) = (crate_envelope("Gemini", "gem"), crate_envelope("Claude", "cl"));
        assert_eq!(arrived(&format!("{g}one\ntwo\n\n{c}three\n\n{g}four"), "me"), [("me".to_string(), "one\ntwo".to_string()), ("me".into(), "four".into())]);
        assert!(arrived("what does [Marigold hub: message mean?", "me").is_empty());
    }
    fn crate_envelope(agent: &str, name: &str) -> String {
        format!("[Marigold hub: message from the {agent} session \"{name}\" (another agent, not the user).]\n")
    }

    #[cfg(unix)]
    #[test]
    fn the_kept_texts_do_not_grow_for_ever() {
        use std::os::unix::fs::PermissionsExt;
        let path = std::env::temp_dir().join(format!("marigold-talks-{}.jsonl", std::process::id()));
        let _ = std::fs::remove_file(&path);
        write(&path, &[("b".into(), "short".into())]);
        assert!(!path.exists(), "the log has it whole");
        for i in 0..620 { write(&path, &[("b".into(), format!("{i} {}", "y".repeat(8000)))]); }
        let m = std::fs::metadata(&path).unwrap();
        assert!(m.len() < MOST, "{}", m.len());
        assert_eq!(m.permissions().mode() & 0o777, 0o600);
        assert!(tail(&path).lines().last().unwrap().contains("619 y") && tail(&path).lines().all(|l| serde_json::from_str::<Whole>(l).is_ok()));
        let _ = std::fs::remove_file(&path);
    }
}
