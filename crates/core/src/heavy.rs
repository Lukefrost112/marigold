//! Heavy jobs (builds, test runs) that all sessions of a computer share a few places for, so that it stays quick. The queue
//! itself is a tool of the user's; Marigold only shows who runs what and who waits. The tool writes one small file for each job into
//! `~/.local/state/heavy-jobs`, named after its process:
//!
//! ```text
//! runs|waits <tab> since when, ms <tab> memory it may use, MB <tab> the process it was started from <tab> $MARIGOLD_SESSION
//! the command
//! ```
//! No such folder: nothing is shown.
use crate::{
    live::{record_for, HookRecord},
    proto::{SessionInfo, Status},
};
use serde::Serialize;
use std::{collections::HashMap, path::PathBuf};

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Heavy {
    pub pid: u32,
    /// Whose it is; none when it was started outside of the sessions.
    pub session: Option<String>,
    /// In words where the session gave some, else the command.
    pub what: String,
    pub command: String,
    pub mb: u64,
    pub since_ms: u64,
    pub waits: bool,
}

pub fn dir() -> PathBuf {
    std::env::var_os("XDG_STATE_HOME").map(PathBuf::from).unwrap_or_else(|| crate::paths::home().join(".local/state")).join("heavy-jobs")
}

/// What runs, the oldest first, then what waits, in the order of its turn.
pub fn now(sessions: &[SessionInfo], records: &HashMap<String, HookRecord>) -> Vec<Heavy> {
    let files = std::fs::read_dir(dir()).into_iter().flatten().flatten().filter_map(|e| {
        let pid: u32 = e.file_name().to_str()?.parse().ok()?;
        // One that was killed leaves its file.
        crate::paths::local(&format!("/proc/{pid}/stat")).exists().then(|| std::fs::read_to_string(e.path()).ok().map(|t| (pid, t)))?
    });
    let mut all: Vec<Heavy> = files.filter_map(|(pid, text)| read(pid, &text, sessions, records)).collect();
    all.sort_by_key(|h| (h.waits, h.since_ms));
    all
}

fn read(pid: u32, text: &str, sessions: &[SessionInfo], records: &HashMap<String, HookRecord>) -> Option<Heavy> {
    let (head, command) = text.split_once('\n')?;
    let [state, since, mb, from, name] = head.split('\t').collect::<Vec<_>>()[..] else { return None };
    let command = command.trim().to_string();
    // A renamed session keeps the name it began with in its environment, and its record has that one.
    let of = sessions.iter().filter(|s| s.status != Status::Exited).find(|s| match records.get(name) {
        Some(r) => record_for(records, s).is_some_and(|x| std::ptr::eq(x, r)),
        None => s.name == name,
    });
    let said = of.and_then(|s| {
        let running: Vec<_> = s.jobs.iter().filter(|j| j.ended.is_none()).collect();
        let from = from.parse::<u32>().ok();
        let heavy: Vec<_> = running.iter().filter(|j| j.command.contains("heavy ")).collect();
        running.iter().find(|j| j.pid.is_some() && j.pid == from).map(|j| j.what.clone())
            .or_else(|| match heavy[..] { [one] => Some(one.what.clone()), _ => None })
            // Not in the background: then it is what the session does right now.
            .or_else(|| (heavy.is_empty() && s.tool.as_deref() == Some("Bash") && !s.activity.is_empty()).then(|| s.activity.clone()))
    });
    Some(Heavy { pid, session: of.map(|s| s.name.clone()), what: said.unwrap_or_else(|| command.clone()), command, mb: mb.parse().ok()?, since_ms: since.parse().ok()?, waits: state == "waits" })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::proto::Job;

    #[test]
    fn a_job_says_whose_it_is_and_what_it_does() {
        let session = |name: &str| SessionInfo { name: name.into(), cwd: "/".into(), argv: vec!["claude".into()], pid: None, status: Status::Working, activity: "Run the tests".into(), created: 0, quiet_secs: 0, exit_code: None, attached: 0, note: String::new(), doing: None, since_ms: None, live: true, tool: Some("Bash".into()), agents: vec![], workflows: vec![], jobs: vec![] };
        let mut all = [session("site"), session("app")];
        let none = HashMap::new();
        let file = "waits\t1700\t3072\t41\tapp\nnpm run check\n";
        let h = read(7, file, &all, &none).unwrap();
        assert_eq!((h.session.as_deref(), h.what.as_str(), h.mb, h.since_ms, h.waits), (Some("app"), "Run the tests", 3072, 1700, true));
        // In the background: the words of the command it was started with, not of what the session does meanwhile.
        let job = |pid, what: &str| Job { what: what.into(), command: format!("heavy 3G {what}"), pid, ..Default::default() };
        all[1].jobs = vec![job(Some(40), "Build it"), job(Some(41), "Check the pages")];
        assert_eq!(read(7, file, &all, &none).unwrap().what, "Check the pages");
        all[1].jobs = vec![job(None, "Build it"), job(None, "Check the pages")];
        assert_eq!(read(7, file, &all, &none).unwrap().what, "npm run check", "two that it could be: the command");
        let by_hand = read(7, "runs\t1\t500\t2\t\nmake\n", &all, &none).unwrap();
        assert_eq!((by_hand.session, by_hand.what.as_str()), (None, "make"));
        assert!(read(7, "half", &all, &none).is_none());
    }
}
