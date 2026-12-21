//! The tiny line under a session's name: what it is doing, in its own few words.
//!
//! With every prompt the hook tells the session what stands there now and how to change it: `marigold doing "Fixing the
//! login page"`. The words live in the session's status file, so they go when the conversation does.

#[cfg(unix)]
use crate::live::first_line;
use serde_json::{Value, json};

/// More doesn't fit the sidebar.
pub const MAX: usize = 48;

/// One line of plain words, or nothing.
#[cfg(unix)]
pub fn clean(text: &str) -> Option<String> {
    let plain: String = text.chars().filter(|c| !c.is_control() || c.is_whitespace()).collect();
    let line = first_line(plain.trim().trim_end_matches('.'), MAX);
    (!line.is_empty() && line != "none").then_some(line)
}

/// What the session reads next to a prompt.
#[cfg(unix)]
pub fn request(now: Option<&str>) -> String {
    let how = format!("{} doing \"…\"", me());
    let words = "two to six plain words for what you are doing, like \"Fixing the login page\"";
    match now {
        None => format!(
            "Marigold (the window that lists the user's sessions) shows one tiny line under this session: {words}, in the user's language. \
             Set it by running `{how}`, by itself but next to your first other tool call, so that it costs no time. Run it again when the \
             work turns to something else. Don't mention it in your answer."
        ),
        Some(now) => format!("Marigold shows \"{now}\" under this session. If that is no longer what you are doing, run `{how}` next to your first other tool call: {words}. Don't mention it."),
    }
}

/// By its whole path: `~/.local/bin` isn't in everybody's PATH.
fn me() -> String {
    std::env::current_exe().map_or("marigold".into(), |p| p.display().to_string())
}

/// Is this command only that? One pair of quotes with nothing in it that a shell would act on.
pub fn only(command: &str) -> bool {
    let Some((program, rest)) = command.trim().split_once(" doing \"") else { return false };
    let Some(words) = rest.strip_suffix('"') else { return false };
    (program == "marigold" || program == me() || program.ends_with("/marigold") && !program.contains(|c: char| c.is_whitespace() || "\"'`$\\;&|<>(){}*?!#".contains(c)))
        && !words.contains(['"', '`', '$', '\\', '!', '\n', '\r'])
}

/// Nobody should be asked whether a session may write its line: the answer for Claude Code when it is about to.
/// Only for this very program, not for another one of the same name.
pub fn allow(hook: &Value) -> Option<Value> {
    let is = |k: &str, v: &str| hook[k].as_str() == Some(v);
    let command = hook["tool_input"]["command"].as_str()?;
    let mine = command.trim().starts_with(&format!("{} ", me()));
    (is("hook_event_name", "PreToolUse") && is("tool_name", "Bash") && mine && only(command) && hook["tool_input"]["run_in_background"] != true && hook["tool_input"]["dangerouslyDisableSandbox"] != true)
        .then(|| json!({ "hookSpecificOutput": { "hookEventName": "PreToolUse", "permissionDecision": "allow", "permissionDecisionReason": "It only sets the line under this session in Marigold." } }))
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;

    #[test]
    fn it_is_one_short_line() {
        assert_eq!(clean("  Fixing the login page.\nand more").as_deref(), Some("Fixing the login page."));
        assert_eq!(clean("Fixing the login page.").as_deref(), Some("Fixing the login page"));
        assert_eq!(clean("a\u{1b}[31mb").as_deref(), Some("a[31mb"));
        assert_eq!(clean(&"x".repeat(200)).unwrap().chars().count(), MAX);
        assert_eq!((clean(" "), clean("none")), (None, None));
        assert!(request(None).contains(" doing \"…\"") && request(Some("Old thing")).contains("\"Old thing\""));
    }

    #[test]
    fn only_that_command_and_nothing_with_it() {
        let me = me();
        for yes in [format!("{me} doing \"Fixing it, slowly\""), "marigold doing \"إصلاح الصفحة\"".into(), "/home/u/.local/bin/marigold doing \"x\"".into()] {
            assert!(only(&yes), "{yes}");
        }
        for no in ["marigold doing \"x\"; rm -rf y", "marigold doing \"$(rm y)\"", "marigold doing \"`rm y`\"", "marigold doing \"a\" \"b\"", "marigold doing \"a\\\"", "rm y; marigold doing \"x\"", "$(rm y)/marigold doing \"x\"", "marigold kill \"x\"", "marigold doing x"] {
            assert!(!only(no), "{no}");
        }
        let ask = |command: &str| allow(&json!({"hook_event_name": "PreToolUse", "tool_name": "Bash", "tool_input": {"command": command}}));
        assert_eq!(ask(&format!("{me} doing \"x\"")).unwrap()["hookSpecificOutput"]["permissionDecision"], "allow");
        assert_eq!((ask("/tmp/marigold doing \"x\""), ask("marigold doing \"x\""), ask(&format!("{me} doing \"x\" && ls"))), (None, None, None));
    }
}
