//! What a guest gets to see of a session: everything here takes away, nothing adds.
use crate::rights::Can;
use marigold_core::chat::{ChatItem, GUEST, Question};
use marigold_core::transcript::Text;
use serde_json::{Value, json};
use std::collections::BTreeSet;

/// The chat as the guest has it: their own messages as "you", the owner's under "owner", and nothing that came from other sessions.
pub fn item(i: &ChatItem, can: &BTreeSet<Can>) -> Option<Value> {
    let files = can.contains(&Can::Files);
    let short = |t: &Text| Text { text: t.text.chars().take(12_000).collect(), cut: t.cut || t.text.chars().nth(12_000).is_some() };
    let i = match i {
        ChatItem::You { from: Some(f), text, cut, pics } if f.starts_with(GUEST) => ChatItem::You { text: format!("{text}{}", "\n(with a picture)".repeat(pics.len())), cut: *cut, from: None, pics: vec![] },
        ChatItem::You { from: Some(_), .. } => return None,
        ChatItem::You { text, cut, .. } => ChatItem::You { text: short(&Text { text: text.clone(), cut: *cut }).text, cut: *cut, from: Some("owner".into()), pics: vec![] },
        ChatItem::Reply(t) => ChatItem::Reply(short(t)),
        // What the owner did in the terminal is theirs.
        ChatItem::Command { .. } => return None,
        ChatItem::Tool(c) if hidden(&c.name) => return None,
        ChatItem::Tool(c) => {
            let mut c = c.clone();
            if files {
                c.detail = short(&c.detail);
                if let Some(r) = &mut c.result { r.text = short(&r.text); }
            } else {
                // Which file, not where it is and not what is in it. A command can hold anything.
                c.summary = if c.name == "Bash" { String::new() } else { c.summary.rsplit('/').next().unwrap_or("").chars().take(80).collect() };
                if !matches!(c.name.as_str(), "Bash" | "Read" | "Edit" | "Write" | "MultiEdit" | "NotebookEdit" | "Glob" | "Grep") { c.summary.clear(); }
                c.detail = Text::default();
                c.lines = None;
                c.files.clear();
                c.made = None;
                if let Some(r) = &mut c.result { r.text = Text::default(); r.images = 0; }
            }
            ChatItem::Tool(c)
        }
        ChatItem::Advice(a) => { let mut a = a.clone(); a.text = None; ChatItem::Advice(a) }
        ChatItem::Note { .. } => i.clone(),
    };
    serde_json::to_value(i).ok()
}

/// A subagent's chat, by the same rule. What is left out leaves its place, or what comes later would stand in the wrong one.
pub fn helper(a: Option<marigold_host::desk::AgentChat>, can: &BTreeSet<Can>) -> serde_json::Result<Value> {
    let Some(a) = a else { return Ok(Value::Null) };
    let items: Option<Vec<Value>> = a.update.as_ref().map(|u| u.items.iter().map(|i| item(i, can).unwrap_or_else(|| json!({ "kind": "note", "text": "Something between the owner's sessions" }))).collect());
    let private = hidden(&a.activity);
    let mut v = serde_json::to_value(a)?;
    if let Some(i) = items { v["update"]["items"] = i.into(); v["update"]["queue"] = json!([]); }
    if private { v["activity"] = "".into(); }
    Ok(v)
}

/// Talk with other sessions and people.
fn hidden(tool: &str) -> bool {
    let t = tool.to_ascii_lowercase();
    ["send_message", "sendmessage", "list_agents", "read_screen", "gmail", "whatsapp"].iter().any(|w| t.contains(w))
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Asks { Question, Permission }

/// Only what Claude Code says is one of its own questions is one. All else lets something run.
pub fn asks(tool: Option<&str>, q: &Question) -> Asks {
    let says = q.text.to_ascii_lowercase();
    let run = ["do you want to", "allow ", "permission"].iter().any(|w| says.contains(w)) || q.choices.iter().any(|c| c.label.contains("ask again"));
    match tool {
        Some("AskUserQuestion") if !run => Asks::Question,
        Some("ExitPlanMode") => Asks::Question,
        _ => Asks::Permission,
    }
}

/// The question with the choices a guest may take. For a permission: yes to this once, or no. For a plan: not the ones that let
/// everything after it run without asking.
pub fn question(q: &Question, tool: Option<&str>, can: &BTreeSet<Can>) -> Option<Question> {
    let kind = asks(tool, q);
    if !can.contains(&if kind == Asks::Question { Can::Answer } else { Can::Approve }) {
        return None;
    }
    let mut q = q.clone();
    // Not the lines of the screen: they have the other choices too.
    q.anchor = q.text.clone();
    if kind == Asks::Permission || tool == Some("ExitPlanMode") {
        // Words of its own can be anything there too.
        if q.write { return None; }
        q.choices.retain(|c| { let l = c.label.trim().to_ascii_lowercase(); l == "yes" || l == "no" || l.starts_with("no,") || l.contains("manually approve") || kind == Asks::Question && marigold_core::chat::own_words(&c.label) });
        q.pointer = 0;
    }
    (q.write || !q.choices.is_empty()).then_some(q)
}

pub fn chat(name: &str, n: u64, first: bool, from: usize, items: &[Value], earlier: bool, queue: &[String]) -> Value {
    json!({ "session": name, "generation": n, "first": first, "stamp": [0, 0], "missing": false, "update": { "from": from, "items": items, "earlier": earlier, "queue": queue, "model": null } })
}

#[cfg(test)]
mod tests {
    use super::*;
    use marigold_core::chat::Choice;
    use marigold_core::transcript::{ToolCall, ToolResult};

    fn you(t: &str, from: Option<&str>) -> ChatItem { ChatItem::You { text: t.into(), cut: false, from: from.map(Into::into), pics: vec!["/p.png".into()] } }
    fn all(can: &[Can], items: &[ChatItem]) -> String { let can = can.iter().copied().collect(); serde_json::to_string(&items.iter().filter_map(|i| item(i, &can)).collect::<Vec<_>>()).unwrap() }

    #[test]
    fn words_but_no_secrets() {
        let tool = |name: &str| ChatItem::Tool(ToolCall { id: "1".into(), name: name.into(), summary: "/home/x/SECRET-dir/a.rs".into(), detail: Text { text: "SECRET".into(), cut: false }, lines: None, files: vec!["/SECRET".into()], made: None, result: Some(ToolResult { text: Text { text: "SECRET".into(), cut: false }, error: false, images: 1 }) });
        let items = [you("hi", None), you("SECRET", Some("Other")), you("mine", Some("guest:Sam")), ChatItem::Command { input: "! SECRET".into(), output: Some("SECRET".into()), cut: false }, tool("Read"), tool("Bash"), tool("mcp__hub__send_message")];
        let s = all(&[Can::See, Can::Write], &items);
        assert!(!s.contains("SECRET") && !s.contains("send_message") && !s.contains("p.png"), "{s}");
        assert!(s.contains(r#""text":"hi","cut":false,"from":"owner""#) && s.contains("a.rs") && s.contains(r#""text":"mine\n(with a picture)","cut":false,"from":null"#), "{s}");
        let s = all(&[Can::See, Can::Files], &items);
        assert!(s.contains("SECRET-dir") && !s.contains("! SECRET") && !s.contains("send_message"), "{s}");
    }

    fn q(text: &str, labels: &[&str]) -> Question {
        Question { text: text.into(), choices: labels.iter().enumerate().map(|(i, l)| Choice { key: (i + 1).to_string(), label: (*l).into(), detail: String::new() }).collect(), pointer: 0, anchor: "a".into(), write: false }
    }

    #[test]
    fn a_permission_is_never_taken_for_a_question() {
        let can: BTreeSet<Can> = [Can::See, Can::Write, Can::Answer].into();
        let run = q("Bash command\n\nrm x\n\nDo you want to proceed?", &["Yes", "Yes, and don't ask again for rm", "No"]);
        for tool in [None, Some("Bash"), Some("AskUserQuestion")] { assert_eq!(question(&run, tool, &can), None, "{tool:?}"); }
        assert!(question(&q("Which colour?", &["Red", "Blue"]), Some("AskUserQuestion"), &can).is_some());
        assert_eq!(question(&q("Which colour?", &["Red", "Blue"]), Some("Bash"), &can), None);
        assert_eq!(question(&q("Which colour?", &["Red"]), Some("AskUserQuestion"), &[Can::See].into()), None);
    }

    #[test]
    fn yes_once_but_never_yes_to_everything() {
        let can: BTreeSet<Can> = crate::rights::ALL.into();
        let labels = |q: Question| q.choices.iter().map(|c| c.key.clone()).collect::<String>();
        let run = q("Do you want to proceed?", &["Yes", "Yes, and don't ask again for rm", "Yes, allow all edits during this session", "No, and tell Claude what to do"]);
        assert_eq!(labels(question(&run, Some("Bash"), &can).unwrap()), "14");
        let plan = q("Ready to code?", &["Yes, and use auto mode", "Yes, and auto-accept edits", "Yes, and bypass permissions", "Yes, manually approve edits", "No, keep planning"]);
        assert_eq!(labels(question(&plan, Some("ExitPlanMode"), &can).unwrap()), "45");
    }
}
