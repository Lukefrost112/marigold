//! The group chat, a person's side of it: one message to several sessions, and "everybody stop".
//!
//! What a person writes there goes in as their own message ([`crate::chat::say`]), never through the hub: that one marks a message as
//! coming from another agent. What became of it is kept for the group chat in `group.jsonl`, which only the window writes.

use crate::agent::Agent;
use crate::proto::{Request, SessionInfo, Status};
use crate::{chat, client, helpers, live};
use anyhow::{Result, bail};
use serde::{Deserialize, Serialize};
use std::io::{Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

/// What became of it for one session.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum How {
    /// It has the message.
    Told,
    /// It was at work, was stopped, and was told so.
    Stopped,
    /// It was stopped, but has not been told: another session's message can start it again.
    Silent,
    /// It asks something and stands still until that is answered.
    Asks,
    /// It did nothing.
    Rests,
    /// Nothing reached it; `why` says it.
    Lost,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Got {
    pub name: String,
    pub how: How,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub why: Option<String>,
    /// A message it hadn't begun to answer when it was stopped ([`chat::stop`]): for its message box.
    #[serde(skip)]
    pub back: Option<String>,
}

/// One message of a person, or one "everybody stop".
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Said {
    pub at: u64,
    pub text: String,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub stop: bool,
    pub to: Vec<Got>,
}

/// What a session hears after it was stopped. Without it, the end of a subagent or a message of another session would start it again.
pub const STOP: &str = "Stop. I stopped you and every other session. Also stop the subagents and workflows you started. Leave servers running. \
    Then do nothing more until I write to you again, whatever other sessions send you or your background tasks report. Answer with one short line.";

/// One session now, with what its hooks say.
fn look(name: &str) -> Result<SessionInfo> {
    let mut all = client::request(&Request::List)?.sessions;
    all.retain(|s| s.name == name);
    live::look_again(&mut all);
    live::apply_from_disk(&mut all);
    all.pop().ok_or_else(|| anyhow::anyhow!("{name} is not in the list any more"))
}

fn got(name: &str, r: Result<How>) -> Got {
    let (how, why) = match r {
        Ok(h) => (h, None),
        Err(e) => (How::Lost, Some(format!("{e:#}"))),
    };
    Got { name: name.into(), how, why, back: None }
}

/// A person's message to one of them.
pub fn tell(name: &str, text: &str) -> Got {
    got(name, (|| {
        if Agent::of(&look(name)?.argv) == Agent::Gemini && chat::agy_elsewhere(&chat::live_screen(name)?).is_some() {
            bail!("{name} has no place to write a message now");
        }
        helpers::to_session(&mut helpers::Live(name))?;
        if let Some(why) = chat::in_the_way(name, &chat::live_screen(name)?) {
            bail!("{why}");
        }
        chat::say(name, text)?;
        Ok(How::Told)
    })())
}

/// "Everybody stop" for one of them. Esc goes only to one that is at work at this moment: in a question it would be an answer, and in an
/// empty prompt a second one opens a menu.
pub fn stop(name: &str) -> Got {
    let (mut back, mut still) = (None, 0);
    let got = got(name, (|| {
        let mut s = look(name)?;
        let works = |t: &str| crate::status::classify(t).0 == Status::Working;
        // The keeper can be from before an update and not know this agent's screen; without hooks nobody else says that it works.
        // Only what that agent draws itself: words in a chat can say "esc to interrupt" too.
        if s.status == Status::Idle && crate::status::agy_works(&chat::live_screen(name)?).is_some() {
            s.status = Status::Working;
        }
        let helped = s.all_agents().any(|a| a.ended.is_none()) || s.workflows.iter().any(|w| w.is_running());
        match s.status {
            Status::Exited => return Ok(How::Rests),
            Status::Waiting => {
                // The question stays for the person; what it started goes on meanwhile.
                still = s.all_agents().filter(|a| a.ended.is_none()).count() + s.workflows.iter().filter(|w| w.is_running()).count();
                return Ok(How::Asks);
            }
            Status::Idle if !helped => return Ok(How::Rests),
            _ => {}
        }
        let screen = || chat::live_screen(name);
        // The hooks are a moment behind: the question may have come just now.
        if chat::question(&screen()?).is_some() {
            return Ok(How::Asks);
        }
        helpers::to_session(&mut helpers::Live(name))?;
        if s.status == Status::Working {
            let keys = |k: &str, on: Option<&str>| client::request(&Request::Input { name: name.into(), text: k.into(), enter: false, expect: on.map(Into::into) }).map(drop);
            back = chat::stop(screen, keys)?;
            if back.is_some() {
                live::note_stop(name);
            }
            let end = Instant::now() + Duration::from_secs(3);
            while works(&screen()?) && Instant::now() < end {
                std::thread::sleep(Duration::from_millis(60));
            }
        }
        match chat::say(name, STOP) {
            Ok(()) => Ok(if s.status == Status::Working { How::Stopped } else { How::Told }),
            Err(_) if s.status == Status::Working && !works(&screen()?) => Ok(How::Silent),
            Err(e) => Err(e),
        }
    })());
    let why = got.why.clone().or_else(|| (still > 0).then(|| format!("{still} of its subagents go on: answer it, then stop it again")));
    Got { back, why, ..got }
}

fn path() -> PathBuf {
    crate::paths::log_path().with_file_name("group.jsonl")
}

/// Above this the older half goes.
const MOST: usize = 1 << 20;

/// Kept for the group chat.
pub fn keep(said: &Said) -> std::io::Result<()> {
    keep_in(&path(), said)
}
fn keep_in(path: &Path, said: &Said) -> std::io::Result<()> {
    let line = serde_json::to_string(said)? + "\n";
    if std::fs::metadata(path).is_ok_and(|m| m.len() as usize > MOST) {
        let all = std::fs::read_to_string(path)?;
        let from = all[all.floor_char_boundary(all.len() / 2)..].find('\n').map_or(all.len(), |i| all.floor_char_boundary(all.len() / 2) + i + 1);
        std::fs::write(path, &all[from..])?;
    }
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let mut o = std::fs::OpenOptions::new();
    o.create(true).write(true).truncate(false);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut o, 0o600);
    // Not "append": the window opens it from Windows, through the network path of Linux.
    let mut f = o.open(path)?;
    f.seek(SeekFrom::End(0))?;
    f.write_all(line.as_bytes())
}

pub fn len() -> u64 {
    std::fs::metadata(path()).map_or(0, |m| m.len())
}

pub fn read() -> Vec<Said> {
    read_in(&path())
}
fn read_in(path: &Path) -> Vec<Said> {
    std::fs::read(path).map(|b| String::from_utf8_lossy(&b).lines().filter_map(|l| serde_json::from_str(l).ok()).collect()).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_was_said_is_kept_and_does_not_grow_for_ever() {
        let path = std::env::temp_dir().join(format!("marigold-group-{}.jsonl", std::process::id()));
        let _ = std::fs::remove_file(&path);
        let said = |i: u64| Said { at: i, text: format!("{i} {}", "é".repeat(4000)), stop: i == 1, to: vec![got("a", Ok(How::Told)), got("b", Err(anyhow::anyhow!("no")))] };
        for i in 0..300 { keep_in(&path, &said(i)).unwrap(); }
        let all = read_in(&path);
        assert!(std::fs::metadata(&path).unwrap().len() < (MOST + 20_000) as u64);
        assert_eq!(all.last(), Some(&said(299)));
        assert!(all.windows(2).all(|w| w[0].at + 1 == w[1].at), "nothing is lost in between");
        std::fs::write(&path, "half a li").unwrap();
        assert!(read_in(&path).is_empty());
        let _ = std::fs::remove_file(&path);
    }
}
