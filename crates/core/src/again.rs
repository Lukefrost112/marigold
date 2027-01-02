//! What runs is noted, so that it can be opened again after a restart of the computer or of the keeper.
//!
//! The keeper writes `sessions.json` beside its log: every session that runs, with its folder and its conversation. One that
//! you stop, or that ends by itself as it should, is taken off. When a keeper starts, what stands there was cut short: it is
//! kept apart ([`Left`] in the answer to a list) until it is opened again or let go, however many others are started before.

use crate::agent::Agent;
#[cfg(unix)]
use crate::agent::restart_argv;
use crate::live::HookRecord;
use crate::proto::{SessionInfo, Status};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::{Path, PathBuf};

/// A session that ran when its keeper ended.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Left {
    pub name: String,
    pub cwd: String,
    /// The conversation it was in, when the hooks said so.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub conversation: Option<String>,
    /// "gemini" for one of Antigravity's. Its program says it too, where that is noted.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agent: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub argv: Vec<String>,
}

#[derive(Serialize, Deserialize, Default)]
struct File {
    #[serde(default)]
    sessions: Vec<Left>,
}

/// The list of what runs, for after a restart.
///
/// A second keeper, on a socket of its own, has its own list beside that: it would mix up the real one.
pub fn path() -> PathBuf {
    #[cfg(unix)]
    let socket = crate::paths::socket_path();
    #[cfg(unix)]
    if std::env::var_os("MARIGOLD_SOCKET").is_some() && socket != crate::paths::own_socket() {
        return socket.with_extension("sessions.json");
    }
    crate::paths::log_path().with_file_name("sessions.json")
}

pub fn load(path: &Path) -> Vec<Left> {
    std::fs::read(path).ok().and_then(|b| serde_json::from_slice::<File>(&b).ok()).unwrap_or_default().sessions
}

pub fn save(path: &Path, sessions: &[Left]) -> std::io::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let tmp = path.with_extension(format!("json.{}.tmp", std::process::id()));
    std::fs::write(&tmp, serde_json::to_vec_pretty(&File { sessions: sessions.to_vec() }).map_err(std::io::Error::other)?)?;
    std::fs::rename(tmp, path)
}

/// `running` as they are to be noted. Whose conversation isn't known this time keeps the one from `before`: a quiet session
/// says nothing.
pub fn note(running: &[SessionInfo], records: &HashMap<String, HookRecord>, before: &[Left]) -> Vec<Left> {
    running
        .iter()
        .map(|s| {
            let said = crate::live::record_for(records, s).and_then(|r| r.session_id.clone());
            let known = || before.iter().find(|b| b.name == s.name && b.cwd == s.cwd).and_then(|b| b.conversation.clone());
            let started_with = || Agent::conversation(&s.argv).map(str::to_string).or_else(|| s.argv.windows(2).find(|w| ["--resume", "-r", "--conversation"].contains(&w[0].as_str())).map(|w| w[1].clone()));
            // Claude's has none: that is how it was before there were others.
            let agent = match Agent::of(&s.argv) {
                a @ (Agent::Gemini | Agent::ChatGPT) => Some(a.label().to_lowercase()),
                Agent::Claude | Agent::Other => None,
            };
            Left { name: s.name.clone(), cwd: s.cwd.clone(), conversation: said.or_else(known).or_else(started_with), agent, argv: s.argv.clone() }
        })
        .collect()
}

/// How a session is opened again. `there`: its conversation can be gone on with; `alone`: no other one of `left` has its folder.
#[cfg(unix)]
fn argv(l: &Left, there: impl Fn(&Left, &str) -> bool, alone: bool) -> Vec<String> {
    let named = l.agent.as_deref().and_then(Agent::named).filter(|a| *a != Agent::Claude);
    let was = match &l.argv[..] {
        [] if let Some(a) = named => a.argv(None),
        [] => vec!["claude".into(), "--name".into(), l.name.clone()],
        a => a.to_vec(),
    };
    match l.conversation.as_deref().filter(|id| there(l, id)) {
        Some(id) => restart_argv(&was, Some(id)),
        // Not known: the newest one in its folder, if that can only be its own. Else from the start, like one in which nothing was
        // said yet: its conversation is known and has no file.
        None if alone && l.conversation.is_none() && there(l, "") => restart_argv(&was, None),
        None if Agent::of(&was) == Agent::Claude => vec![was[0].clone(), "--name".into(), l.name.clone()],
        None if matches!(Agent::of(&was), Agent::Gemini | Agent::ChatGPT) => Agent::of(&was).argv(None),
        None => was,
    }
}

/// What to start for each of `left`, or why it can't be.
#[cfg(unix)]
pub fn plan(left: &[Left]) -> Vec<(Left, Result<Vec<String>, String>)> {
    let mut open = open_conversations();
    let busy = open.clone();
    let there = |l: &Left, id: &str| match (l.agent.as_deref(), id) {
        (Some("gemini"), id) => !id.is_empty(),
        (Some("chatgpt"), id) => crate::codex::file(id).is_some(),
        (_, "") => std::fs::read_dir(crate::transcript::session_file(&l.cwd, "x").with_file_name("")).is_ok_and(|d| {
            let newest = d.flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x == "jsonl")).max_by_key(|p| p.metadata().and_then(|m| m.modified()).ok());
            newest.is_some_and(|p| !busy.contains(&*p.file_stem().unwrap_or_default().to_string_lossy()))
        }),
        (_, id) => crate::transcript::session_file(&l.cwd, id).is_file(),
    };
    left.iter()
        .map(|l| {
            // Two of them may have had the same one, when it was resumed by hand meanwhile: two Claudes in one conversation mix it up.
            let taken = l.conversation.as_ref().is_some_and(|id| !open.insert(id.clone()));
            let how = if !Path::new(&l.cwd).is_dir() {
                Err(format!("the folder is gone: {}", l.cwd))
            } else if taken {
                Err("its conversation is open somewhere else".into())
            } else {
                Ok(argv(l, there, left.iter().filter(|o| o.cwd == l.cwd).count() == 1))
            };
            (l.clone(), how)
        })
        .collect()
}

/// The conversations that a running Claude Code has open: `~/.claude/sessions/<pid>.json`, while that is still a Claude.
#[cfg(unix)]
fn open_conversations() -> std::collections::HashSet<String> {
    let runs = |pid: u64| std::fs::read(format!("/proc/{pid}/cmdline")).is_ok_and(|c| String::from_utf8_lossy(&c).contains("claude"));
    std::fs::read_dir(crate::paths::home().join(".claude/sessions"))
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| serde_json::from_slice::<serde_json::Value>(&std::fs::read(e.path()).ok()?).ok())
        .filter(|v| v["pid"].as_u64().is_some_and(runs))
        .filter_map(|v| v["sessionId"].as_str().map(String::from))
        .collect()
}

/// Does it still count as running? One that ended as it should does for a moment longer: when the computer shuts down, the
/// sessions may end that way just before the keeper does.
pub fn counts(s: &SessionInfo, ended_for: std::time::Duration) -> bool {
    s.status != Status::Exited || s.exit_code != Some(0) || ended_for.as_secs() < 30
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;

    fn info(name: &str, argv: &[&str]) -> SessionInfo {
        SessionInfo { name: name.into(), cwd: format!("/p/{name}"), argv: argv.iter().map(|a| a.to_string()).collect(), pid: Some(10), ..Default::default() }
    }
    fn left(name: &str, id: Option<&str>, argv: &[&str]) -> Left {
        Left { name: name.into(), cwd: format!("/p/{name}"), conversation: id.map(Into::into), agent: None, argv: argv.iter().map(|a| a.to_string()).collect() }
    }

    /// One in which nothing was said yet must not come back in another conversation of its folder.
    #[test]
    fn nothing_said_yet_is_a_new_one() {
        let folder_has_some = |_: &Left, id: &str| id.is_empty();
        assert_eq!(argv(&left("a", Some("new"), &["claude", "--name", "a"]), folder_has_some, true), ["claude", "--name", "a"]);
        assert_eq!(argv(&left("a", None, &["claude", "--name", "a"]), folder_has_some, true), ["claude", "--name", "a", "--continue"], "one that nobody knows");
    }

    #[test]
    fn one_conversation_is_opened_once() {
        let mut two = [left("a", Some("c-same"), &["claude"]), left("b", Some("c-same"), &["claude"])];
        two.iter_mut().for_each(|l| l.cwd = "/tmp".into());
        let how: Vec<bool> = plan(&two).into_iter().map(|(_, h)| h.is_ok()).collect();
        assert_eq!(how, [true, false]);
    }

    #[test]
    fn the_conversation_is_the_last_one_that_was_said() {
        let r = |id: &str| HookRecord { event: "Stop".into(), ts: 1, session_id: Some(id.into()), pids: vec![10], ..Default::default() };
        let records = HashMap::from([("beam".to_string(), r("now"))]);
        let before = [left("beam", Some("old"), &[]), Left { name: "notes".into(), cwd: "/p/notes".into(), conversation: Some("kept".into()), ..Default::default() }];
        let mut notes = info("notes", &["claude"]);
        notes.pid = Some(11);
        let mut gem = info("gem", &["agy", "--conversation", "g1"]);
        gem.pid = Some(12);
        let n = note(&[info("beam", &["claude"]), notes, gem], &records, &before);
        assert_eq!(n.iter().map(|l| l.conversation.as_deref()).collect::<Vec<_>>(), [Some("now"), Some("kept"), Some("g1")]);
        assert_eq!(n[2].agent.as_deref(), Some("gemini"));
    }

    #[test]
    fn it_goes_on_where_it_was() {
        let all = |_: &Left, _: &str| true;
        let none = |_: &Left, _: &str| false;
        let v = |a: Vec<String>| a.join(" ");
        assert_eq!(v(argv(&left("a", Some("c1"), &["claude", "--name", "a", "--resume", "c0"]), all, true)), "claude --name a --resume c1");
        assert_eq!(v(argv(&left("a", None, &["claude", "--name", "a"]), all, true)), "claude --name a --continue");
        assert_eq!(v(argv(&left("a", None, &["claude", "--name", "a"]), all, false)), "claude --name a", "two in one folder: whose would it be?");
        assert_eq!(v(argv(&left("a", Some("gone"), &["/x/claude", "--resume", "gone"]), none, true)), "/x/claude --name a", "nothing was said in it yet");
        // From the list as it was written before the program was noted.
        assert_eq!(v(argv(&left("a", Some("c1"), &[]), all, true)), "claude --name a --resume c1");
        let g = Left { agent: Some("gemini".into()), ..left("g", Some("g1"), &[]) };
        assert!(v(argv(&g, all, true)).ends_with("--conversation g1"));
        assert_eq!(v(argv(&left("s", None, &["htop"]), none, true)), "htop");
    }

    #[test]
    fn what_ended_as_it_should_leaves_the_list_after_a_moment() {
        let s = |code| SessionInfo { status: Status::Exited, exit_code: code, ..info("a", &["claude"]) };
        let (soon, later) = (std::time::Duration::from_secs(2), std::time::Duration::from_secs(60));
        assert!(counts(&info("a", &["claude"]), later) && counts(&s(Some(0)), soon) && counts(&s(Some(1)), later) && !counts(&s(Some(0)), later));
    }

    #[test]
    fn the_file_is_the_one_from_before_too() {
        let f = std::env::temp_dir().join(format!("marigold-again-{}.json", std::process::id()));
        std::fs::write(&f, r#"{"sessions":[{"name":"a","cwd":"/p/a","conversation":"c"}]}"#).unwrap();
        let l = load(&f);
        assert_eq!(l, [left("a", Some("c"), &[])]);
        save(&f, &l).unwrap();
        assert_eq!(load(&f), l);
        std::fs::write(&f, "{").unwrap();
        assert!(load(&f).is_empty());
        std::fs::remove_file(f).unwrap();
    }
}
