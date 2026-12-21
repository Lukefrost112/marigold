//! What runs under a session: its subagents, its workflows with their phases, and the commands it left in the background.
//! The page draws it ("Running", above the message box); a message to a subagent and Stop go through Claude's own screen
//! ([`marigold_core::helpers`]).
use anyhow::{Context, Result, bail};
use marigold_core::helpers::{self, Live};
use marigold_core::proto::{self, SubAgent};
use serde::{Deserialize, Serialize};
use std::io::{Read, Seek, SeekFrom};

#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct Helper {
    /// Claude Code's agent id, to open its conversation; None until its start hook linked it.
    pub id: Option<String>,
    pub desc: String,
    /// "general-purpose", "Explore", …; empty when it isn't known.
    pub kind: String,
    /// What it does now.
    pub activity: String,
    pub started: u64,
    pub ended: Option<u64>,
}

#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct Phase {
    /// Empty: agents that name no phase.
    pub title: String,
    pub state: PhaseState,
    pub helpers: Vec<Helper>,
}

#[derive(Serialize, Clone, Copy, Debug, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum PhaseState {
    Done,
    Now,
    Next,
}

#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct Flow {
    pub id: String,
    pub name: String,
    pub summary: String,
    pub started: u64,
    pub ended: Option<u64>,
    /// "completed", "killed", "failed".
    pub outcome: Option<String>,
    /// In order; the ones to come are there too, when the script names them.
    pub phases: Vec<Phase>,
}

#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct Job {
    pub id: String,
    pub what: String,
    pub command: String,
    pub started: u64,
    pub ended: Option<u64>,
    /// The subagent that started it.
    pub by: Option<String>,
}

/// Running ones and those that ended in the last ten minutes, oldest first.
#[derive(Serialize, Clone, Debug, Default, PartialEq)]
pub struct Work {
    pub helpers: Vec<Helper>,
    pub flows: Vec<Flow>,
    pub jobs: Vec<Job>,
}

fn name_of(a: &SubAgent) -> String {
    if a.desc.is_empty() { a.kind.clone() } else { a.desc.clone() }
}

fn helper(a: &SubAgent) -> Helper {
    Helper { id: a.id.clone(), desc: name_of(a), kind: a.kind.clone(), activity: a.activity.clone(), started: a.started, ended: a.ended }
}

fn flow(w: &proto::Workflow) -> Flow {
    let (at, _) = w.phase_progress();
    let mut phases: Vec<Phase> = w
        .phase_titles()
        .into_iter()
        .enumerate()
        .map(|(i, title)| {
            let helpers: Vec<Helper> = w.agents.iter().filter(|a| a.phase.as_deref() == Some(&title)).map(helper).collect();
            let busy = helpers.iter().any(|h| h.ended.is_none());
            // One that a finished run never got to stays "next".
            let state = if i + 1 > at { PhaseState::Next } else if w.is_running() && (i + 1 == at || busy) { PhaseState::Now } else { PhaseState::Done };
            Phase { title, state, helpers }
        })
        .collect();
    let rest: Vec<Helper> = w.agents.iter().filter(|a| a.phase.is_none()).map(helper).collect();
    if !rest.is_empty() {
        phases.push(Phase { title: String::new(), state: if rest.iter().any(|h| h.ended.is_none()) { PhaseState::Now } else { PhaseState::Done }, helpers: rest });
    }
    Flow { id: w.id.clone(), name: w.name.clone(), summary: w.summary.clone(), started: w.started, ended: w.ended, outcome: w.outcome.clone(), phases }
}

pub fn of(s: &proto::SessionInfo) -> Work {
    let by = |id: &Option<String>| id.as_ref().and_then(|id| s.all_agents().find(|a| a.id.as_ref() == Some(id))).map(name_of);
    Work {
        helpers: s.agents.iter().map(helper).collect(),
        flows: s.workflows.iter().map(flow).collect(),
        jobs: s.jobs.iter().map(|j| Job { id: j.id.clone(), what: j.what.clone(), command: j.command.clone(), started: j.started, ended: j.ended, by: by(&j.by) }).collect(),
    }
}

/// An idle session whose subagents or workflows still run is working (as in Marigold). One that only left a command running
/// isn't: that may be a server that runs for days.
pub fn shown_status(s: &proto::SessionInfo) -> proto::Status {
    let on = s.agents.iter().any(|a| a.ended.is_none()) || s.workflows.iter().any(|w| w.is_running());
    if s.status == proto::Status::Idle && on { proto::Status::Working } else { s.status }
}

/// Which one is meant: the page sends ids, never names or paths.
#[derive(Deserialize, Clone, Debug)]
#[serde(tag = "what", rename_all = "lowercase")]
pub enum Which {
    Helper { id: String },
    Flow { id: String },
    Job { id: String },
}

/// The name Claude's own list has for it.
fn listed(s: &proto::SessionInfo, w: &Which) -> Result<String> {
    let found = match w {
        Which::Helper { id } => s.agents.iter().find(|a| a.id.as_ref() == Some(id) && a.ended.is_none()).map(name_of),
        Which::Flow { id } => s.workflows.iter().find(|x| x.id == *id && x.is_running()).map(|x| x.name.clone()),
        Which::Job { id } => s.jobs.iter().find(|j| j.id == *id && j.ended.is_none()).map(|j| if j.command.is_empty() { j.what.clone() } else { j.command.clone() }),
    };
    found.context("it isn't running any more")
}

/// A message to one running subagent. A workflow's agents take none (Claude Code has no way to).
pub fn say(s: &proto::SessionInfo, id: &str, text: &str) -> Result<()> {
    if s.workflows.iter().any(|w| w.agents.iter().any(|a| a.id.as_deref() == Some(id))) {
        bail!("the agents of a workflow take no messages");
    }
    helpers::say(&mut Live(&s.name), &listed(s, &Which::Helper { id: id.into() })?, text)
}

pub fn stop(s: &proto::SessionInfo, which: &Which) -> Result<()> {
    helpers::stop(&mut Live(&s.name), &listed(s, which)?)
}

/// The end of what a command printed.
const SHOWN: u64 = 64 * 1024;

#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct Printed {
    pub text: String,
    /// There is more before it.
    pub cut: bool,
}

/// None: Claude Code didn't say where it goes, or the file is gone.
pub fn printed(s: &proto::SessionInfo, id: &str) -> Option<Printed> {
    let out = s.jobs.iter().find(|j| j.id == id)?.output.as_ref()?;
    tail(&marigold_core::paths::local(out)).ok()
}

fn tail(path: &std::path::Path) -> std::io::Result<Printed> {
    let mut f = std::fs::File::open(path)?;
    let from = f.metadata()?.len().saturating_sub(SHOWN);
    f.seek(SeekFrom::Start(from))?;
    let mut raw = Vec::new();
    f.take(SHOWN).read_to_end(&mut raw)?;
    let mut text = marigold_core::chat::plain_text(&String::from_utf8_lossy(&raw));
    if from > 0
        && let Some(i) = text.find('\n')
    {
        text.drain(..=i);
    }
    Ok(Printed { text, cut: from > 0 })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn agent(desc: &str, id: &str, ended: Option<u64>, phase: Option<&str>) -> SubAgent {
        SubAgent { id: Some(id.into()), desc: desc.into(), kind: "Explore".into(), started: 1, ended, phase: phase.map(Into::into), ..Default::default() }
    }

    fn session() -> proto::SessionInfo {
        let mut s = proto::SessionInfo { name: "beam".into(), status: proto::Status::Idle, ..Default::default() };
        s.agents = vec![agent("Check the plot code", "a1", None, None), agent("", "a2", Some(9), None)];
        s.workflows = vec![proto::Workflow {
            id: "wf_1".into(),
            name: "review".into(),
            phases: vec!["Look".into(), "Check".into(), "Sum up".into()],
            agents: vec![agent("one", "w1", Some(5), Some("Look")), agent("two", "w2", Some(6), Some("Look")), agent("three", "w3", None, Some("Check"))],
            ..Default::default()
        }];
        s.jobs = vec![proto::Job { id: "b1".into(), what: "Start the server".into(), command: "npm run dev".into(), by: Some("a1".into()), ..Default::default() }];
        s
    }

    #[test]
    fn a_workflow_shows_its_size_and_how_far_it_is() {
        let mut s = session();
        let w = of(&s);
        assert_eq!(w.helpers.iter().map(|h| (h.desc.as_str(), h.ended)).collect::<Vec<_>>(), [("Check the plot code", None), ("Explore", Some(9))]);
        let phases = |w: &Work| w.flows[0].phases.iter().map(|p| (p.title.clone(), p.state, p.helpers.len())).collect::<Vec<_>>();
        assert_eq!(phases(&w), [("Look".into(), PhaseState::Done, 2), ("Check".into(), PhaseState::Now, 1), ("Sum up".into(), PhaseState::Next, 0)]);
        assert_eq!(w.jobs[0].by.as_deref(), Some("Check the plot code"));
        s.workflows[0].agents[2].ended = Some(7);
        assert_eq!(phases(&of(&s))[1].1, PhaseState::Now, "between two phases it is still at the last one");
        s.workflows[0].ended = Some(8);
        s.workflows[0].outcome = Some("killed".into());
        assert_eq!(phases(&of(&s)).iter().map(|p| p.1).collect::<Vec<_>>(), [PhaseState::Done, PhaseState::Done, PhaseState::Next]);
    }

    #[test]
    fn a_server_left_running_is_not_work_but_a_subagent_is() {
        let mut s = session();
        assert_eq!(shown_status(&s), proto::Status::Working);
        s.agents.clear();
        assert_eq!(shown_status(&s), proto::Status::Working, "the workflow");
        s.workflows.clear();
        assert_eq!(shown_status(&s), proto::Status::Idle, "only the command is left");
    }

    #[test]
    fn only_what_runs_can_be_stopped_or_written_to() {
        let s = session();
        let name = |w: Which| listed(&s, &w).ok();
        assert_eq!(name(Which::Helper { id: "a1".into() }).as_deref(), Some("Check the plot code"));
        assert_eq!(name(Which::Helper { id: "a2".into() }), None, "ended");
        assert_eq!(name(Which::Flow { id: "wf_1".into() }).as_deref(), Some("review"));
        assert_eq!(name(Which::Job { id: "b1".into() }).as_deref(), Some("npm run dev"));
        assert_eq!(name(Which::Job { id: "../x".into() }), None);
        assert!(say(&s, "w3", "hello").unwrap_err().to_string().contains("no messages"));
    }

    #[test]
    fn a_long_output_shows_its_end_from_a_whole_line() {
        let p = std::env::temp_dir().join(format!("marigold-work-{}", std::process::id()));
        std::fs::write(&p, "\x1b[32mok\x1b[0m\nready\n").unwrap();
        assert_eq!(tail(&p).unwrap(), Printed { text: "ok\nready\n".into(), cut: false });
        std::fs::write(&p, "0123456789 a line é\n".repeat(9000)).unwrap();
        let t = tail(&p).unwrap();
        assert!(t.cut && t.text.starts_with("0123456789") && t.text.ends_with("é\n") && t.text.len() as u64 <= SHOWN);
        std::fs::remove_file(p).unwrap();
    }
}
