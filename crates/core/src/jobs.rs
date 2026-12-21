//! Commands a session left running in the background (Bash with `run_in_background`, Ctrl+B, and the Monitor tool).
//!
//! - **It started:** the tool's answer carries `backgroundTaskId` and where its output goes.
//! - **It ended:** `Stop` and `SubagentStop` list what is still running (`background_tasks`): what isn't there has ended.
//!   Between those, the hook looks whether the process that writes the output is still there. When a command ends,
//!   Claude Code tells Claude, which fires a hook, so this is never far behind.
use crate::proto::Job;
use serde_json::Value;

/// A finished one stays listed this long.
pub const DONE_KEEP_MS: u64 = 10 * 60 * 1000;
/// At most this many per session, running ones first.
pub const MAX_JOBS: usize = 40;

fn s<'a>(v: &'a Value, key: &str) -> Option<&'a str> {
    v.get(key).and_then(Value::as_str).filter(|x| !x.is_empty())
}

fn short(text: &str, max: usize) -> String {
    let line = text.lines().find(|l| !l.trim().is_empty()).unwrap_or("").trim();
    if line.chars().count() <= max { line.into() } else { line.chars().take(max - 1).chain(['…']).collect() }
}

/// One hook event.
pub fn track(jobs: &mut Vec<Job>, v: &Value, event: &str, now: u64) {
    match event {
        // Another program: whatever the old one had running went with it.
        "SessionStart" if matches!(s(v, "source"), Some("startup" | "resume")) => jobs.clear(),
        "SessionEnd" => jobs.clear(),
        "PostToolUse" => {
            let input = v.get("tool_input").unwrap_or(&Value::Null);
            let answer = v.get("tool_response").unwrap_or(&Value::Null);
            if s(v, "tool_name") == Some("TaskStop") {
                let id = s(input, "task_id").or(s(input, "shell_id"));
                jobs.iter_mut().filter(|j| Some(j.id.as_str()) == id).for_each(|j| j.end(now));
                return;
            }
            let Some(id) = s(answer, "backgroundTaskId") else { return };
            if jobs.iter().any(|j| j.id == id) {
                return;
            }
            let command = s(input, "command").unwrap_or("");
            jobs.push(Job {
                id: id.into(),
                what: short(s(input, "description").unwrap_or(command), 120),
                command: command.chars().take(2000).collect(),
                started: now,
                output: s(answer, "backgroundOutputPath").map(str::to_owned),
                by: s(v, "agent_id").map(str::to_owned),
                ..Default::default()
            });
        }
        "Stop" | "SubagentStop" => {
            let Some(all) = v.get("background_tasks").and_then(Value::as_array) else { return };
            let running: Vec<&Value> = all.iter().filter(|t| matches!(s(t, "type"), Some("shell" | "monitor"))).collect();
            for j in jobs.iter_mut().filter(|j| !running.iter().any(|t| s(t, "id") == Some(&j.id))) {
                j.end(now);
            }
            // Started before these hooks were there.
            for t in running {
                if let Some(id) = s(t, "id").filter(|id| !jobs.iter().any(|j| j.id == *id)) {
                    let command = s(t, "command").unwrap_or("");
                    jobs.push(Job { id: id.into(), what: short(s(t, "description").unwrap_or(command), 120), command: command.into(), started: now, ..Default::default() });
                }
            }
        }
        _ => {}
    }
}

pub fn prune(jobs: &mut Vec<Job>, now: u64) {
    jobs.retain(|j| j.ended.is_none_or(|e| now.saturating_sub(e) <= DONE_KEEP_MS));
    while jobs.len() > MAX_JOBS {
        let i = jobs.iter().position(|j| j.ended.is_some()).unwrap_or(0);
        jobs.remove(i);
    }
}

/// Look at the processes: which of them still write their output. `parents`: the hook's ancestors, Claude among them.
#[cfg(unix)]
pub fn look(jobs: &mut [Job], parents: &[u32], now: u64) {
    let writes = |pid: u32, to: &str| std::fs::read_link(format!("/proc/{pid}/fd/1")).is_ok_and(|p| p.as_os_str() == to);
    let mut children: Option<Vec<u32>> = None;
    for j in jobs.iter_mut().filter(|j| j.ended.is_none()) {
        let Some(out) = j.output.clone() else { continue };
        match j.pid {
            Some(pid) => {
                if !writes(pid, &out) {
                    j.end(now);
                }
            }
            // Never found (it was too quick, or it writes through a pipe): the list at the next stop says when it ended.
            None => j.pid = children.get_or_insert_with(|| children_of(parents)).iter().copied().find(|p| writes(*p, &out)),
        }
    }
}

#[cfg(unix)]
fn children_of(parents: &[u32]) -> Vec<u32> {
    let read = |p: &u32| std::fs::read_dir(format!("/proc/{p}/task")).into_iter().flatten().flatten().filter_map(|t| std::fs::read_to_string(t.path().join("children")).ok()).collect::<String>();
    parents.iter().map(read).flat_map(|l| l.split_whitespace().filter_map(|p| p.parse().ok()).collect::<Vec<u32>>()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn start(id: &str) -> Value {
        json!({"tool_name": "Bash", "tool_input": {"command": "npm run dev\n", "description": "Start the server"},
            "tool_response": {"stdout": "", "backgroundTaskId": id, "backgroundOutputPath": format!("/tmp/x/{id}.output")}})
    }

    #[test]
    fn a_command_is_there_until_a_stop_no_longer_lists_it() {
        let mut jobs = Vec::new();
        track(&mut jobs, &json!({"tool_name": "Bash", "tool_input": {"command": "ls"}, "tool_response": {"stdout": "a"}}), "PostToolUse", 1);
        assert!(jobs.is_empty(), "an ordinary command isn't one");
        track(&mut jobs, &start("b1"), "PostToolUse", 10);
        track(&mut jobs, &start("b2"), "PostToolUse", 20);
        assert_eq!((jobs[0].what.as_str(), jobs[0].command.as_str(), jobs[0].started), ("Start the server", "npm run dev\n", 10));
        let list = |ids: &[&str]| json!({"background_tasks": ids.iter().map(|i| json!({"id": i, "type": "shell", "status": "running", "description": "tail logs"})).chain([json!({"id": "a9", "type": "subagent"})]).collect::<Vec<_>>()});
        track(&mut jobs, &list(&["b2", "b3"]), "Stop", 30);
        assert_eq!(jobs.iter().map(|j| (j.id.as_str(), j.ended)).collect::<Vec<_>>(), [("b1", Some(30)), ("b2", None), ("b3", None)]);
        track(&mut jobs, &json!({}), "Stop", 40);
        assert_eq!(jobs[1].ended, None, "an older Claude Code sends no list: that says nothing");
        track(&mut jobs, &json!({"tool_name": "TaskStop", "tool_input": {"task_id": "b2"}, "tool_response": {}}), "PostToolUse", 50);
        assert_eq!(jobs[1].ended, Some(50));
        prune(&mut jobs, 30 + DONE_KEEP_MS + 1);
        assert_eq!(jobs.iter().map(|j| j.id.as_str()).collect::<Vec<_>>(), ["b2", "b3"]);
        track(&mut jobs, &json!({"source": "resume"}), "SessionStart", 60);
        assert!(jobs.is_empty());
    }

    #[cfg(unix)]
    #[test]
    fn a_process_that_is_gone_has_ended() {
        let out = std::env::temp_dir().join(format!("marigold-job-{}", std::process::id()));
        let mut child = std::process::Command::new("sleep").arg("30").stdout(std::fs::File::create(&out).unwrap()).spawn().unwrap();
        let mut jobs = vec![Job { id: "b1".into(), output: Some(out.to_string_lossy().into()), ..Default::default() }, Job { id: "b2".into(), output: Some("/nowhere".into()), ..Default::default() }];
        let me = [std::process::id()];
        look(&mut jobs, &me, 5);
        assert_eq!((jobs[0].pid, jobs[0].ended, jobs[1].pid), (Some(child.id()), None, None));
        child.kill().unwrap();
        child.wait().unwrap();
        look(&mut jobs, &me, 9);
        assert_eq!((jobs[0].ended, jobs[1].ended), (Some(9), None), "one that was never seen is left alone");
        let _ = std::fs::remove_file(out);
    }
}
