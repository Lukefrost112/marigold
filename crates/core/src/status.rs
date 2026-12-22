//! Guess what a session is doing from the text on its screen.
//!
//! These are heuristics tuned for Claude Code's TUI. They only read the visible
//! screen (not the scrollback), so old text that scrolled away never counts.
//!
//! - **Working**: Claude's spinner line ends with `esc to interrupt`
//!   (e.g. `✻ Thinking… (12s · esc to interrupt)`).
//! - **Waiting**: a permission/choice prompt is showing, e.g.
//!   `Do you want to proceed?` with `❯ 1. Yes` / `2. No`.
//! - **Idle**: anything else while the program runs.

use crate::proto::Status;

/// Returns the status and a one-line activity description.
pub fn classify(screen: &str) -> (Status, String) {
    let lines: Vec<&str> = screen.lines().map(str::trim).filter(|l| !l.is_empty()).collect();

    // Permission prompts. Check these first: Claude can show a prompt while an
    // older spinner line is still on screen.
    let question_markers = [
        "do you want to",
        "would you like to",
        "allow this",
        "trust the files in this folder",
        "press enter to continue",
    ];
    // agy (Gemini) asks with a menu that ends in "↑/↓ Navigate"; what it asks is its last line with a question mark.
    // A menu of its not seen yet counts too: a message would go into it.
    if crate::chat::agy_menu(screen) || crate::chat::question(screen).is_some_and(|q| q.write) {
        let text = crate::chat::question(screen).map(|q| q.text).unwrap_or_else(|| screen.to_string());
        let asks = text.lines().rev().map(str::trim).find(|l| l.ends_with('?')).unwrap_or("Needs your answer");
        return (Status::Waiting, shorten(asks, 80));
    }
    // The first time in a folder. No numbers, so it is told by its own words and its last line.
    if lines.iter().any(|l| *l == "Trust this folder?") && lines.last().is_some_and(|l| l.contains("enter to confirm")) {
        return (Status::Waiting, "Trust this folder?".into());
    }
    let has_choice = lines.iter().any(|l| is_choice_line(l));
    for l in lines.iter().rev() {
        let low = l.to_lowercase();
        if question_markers.iter().any(|m| low.contains(m)) && (has_choice || low.contains("press enter")) {
            return (Status::Waiting, shorten(strip_box(l), 80));
        }
    }

    for l in lines.iter().rev() {
        let low = l.to_lowercase();
        if low.contains("esc to interrupt") || low.contains("esc to cancel") && low.contains('…') {
            // "✻ Thinking… (12s · ↑ 1.2k tokens · esc to interrupt)" -> "Thinking… (12s)"
            let text = strip_box(l);
            let text = text.trim_start_matches(|c: char| !c.is_alphanumeric()).trim();
            let main = match text.find(" (") {
                Some(i) => {
                    let first = text[i + 2..].split('·').next().unwrap_or("").trim().trim_end_matches(')');
                    if first.is_empty() || first.to_lowercase().contains("esc") {
                        text[..i].to_string()
                    } else {
                        format!("{} ({})", &text[..i], first)
                    }
                }
                None => text.to_string(),
            };
            return (Status::Working, shorten(&main, 80));
        }
    }

    // Stopped, or a question answered no: the last words above the prompt box say so. agy sends no hook for it.
    let raw: Vec<&str> = screen.lines().collect();
    let rules: Vec<usize> = raw.iter().enumerate().filter(|(_, l)| l.trim_start().starts_with("────")).map(|(i, _)| i).collect();
    if let [.., top, _] = rules[..] && raw[..top].iter().rev().find(|l| !l.trim().is_empty()).is_some_and(|l| l.contains("Interrupted · What should")) {
        return (Status::Idle, "Interrupted".into());
    }

    // Idle: report the last tool call / message bullet if there is one, so the
    // overlay can show "last: Bash(cargo test)".
    let last_bullet = lines.iter().rev().find(|l| l.starts_with('⏺') || l.starts_with('●'));
    let activity = match last_bullet {
        Some(l) => format!("last: {}", shorten(l.trim_start_matches(['⏺', '●']).trim(), 70)),
        None => String::new(),
    };
    (Status::Idle, activity)
}

/// `❯ 1. Yes`, `  2. No` and similar numbered menu lines.
fn is_choice_line(l: &str) -> bool {
    let t = strip_box(l).trim_start_matches(['❯', '>', ' ']).trim_start();
    let mut chars = t.chars();
    matches!(chars.next(), Some(c) if c.is_ascii_digit()) && t.chars().nth(1) == Some('.')
}

/// Remove box-drawing borders such as `│ text │`.
fn strip_box(l: &str) -> &str {
    l.trim_matches(|c: char| c == '│' || c == '┃' || c == '|' || c.is_whitespace())
}

fn shorten(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        s.to_string()
    } else {
        let mut out: String = s.chars().take(max - 1).collect();
        out.push('…');
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn agy_waits_when_it_asks_and_only_then() {
        let f = |n: &str| std::fs::read_to_string(format!("{}/tests/fixtures/agy/{n}.txt", env!("CARGO_MANIFEST_DIR"))).unwrap();
        assert_eq!(classify(&f("permission")), (Status::Waiting, "Run this command?".into()));
        assert_eq!(classify(&f("trust")), (Status::Waiting, "Do you trust the contents of this project?".into()));
        assert_ne!(classify(&f("idle-with-list")).0, Status::Waiting);
        assert_ne!(classify(&f("working")).0, Status::Waiting);
        // One of its menus not seen yet: waiting all the same.
        assert_eq!(classify("Approve this plan?\n\n> Yes\n  Keep planning\n\n  ↑/↓ Navigate · enter Confirm\n").0, Status::Waiting);
        assert_eq!(classify(&f("interrupted")), (Status::Idle, "Interrupted".into()));
        // Claude Code says it the same way.
        let claude = "⏺ Bash(rm x)\n  ⎿  Interrupted · What should Claude do instead?\n\n────────\n❯ \n────────\n  ? for shortcuts";
        assert_eq!(classify(claude), (Status::Idle, "Interrupted".into()));
        // Gone up once the next answer is there.
        let later = "  ⎿  Interrupted · What should Claude do instead?\n\n❯ go on\n\n⏺ Done.\n\n────────\n❯ \n────────";
        assert_eq!(classify(later), (Status::Idle, "last: Done.".into()));
    }

    #[test]
    fn working_spinner() {
        let screen = "⏺ Bash(cargo test)\n  ⎿  Running…\n\n✻ Compiling… (12s · ↑ 1.2k tokens · esc to interrupt)\n\n╭────╮\n│ >  │\n╰────╯\n";
        let (s, a) = classify(screen);
        assert_eq!(s, Status::Working);
        assert_eq!(a, "Compiling… (12s)");
    }

    #[test]
    fn permission_prompt() {
        let screen = "╭──────────────╮\n│ Bash command │\n│   rm -rf target │\n│ Do you want to proceed? │\n│ ❯ 1. Yes │\n│   2. No, and tell Claude what to do differently (esc) │\n╰──────────────╯";
        let (s, a) = classify(screen);
        assert_eq!(s, Status::Waiting);
        assert_eq!(a, "Do you want to proceed?");
    }

    #[test]
    fn idle_prompt() {
        let screen = "⏺ Done. All 12 tests pass.\n\n╭──────╮\n│ >    │\n╰──────╯\n  ? for shortcuts\n";
        let (s, a) = classify(screen);
        assert_eq!(s, Status::Idle);
        assert_eq!(a, "last: Done. All 12 tests pass.");
    }

    #[test]
    fn plain_shell_is_idle() {
        assert_eq!(classify("hi\n$ ").0, Status::Idle);
    }

    #[test]
    fn a_new_folder_asks_first() {
        let s = " Trust this folder?\n\n /home/ana/try\n\n Files here can run code without asking.\n\n ❯ No, exit\n   Yes, I trust this folder\n\n enter to confirm · esc to cancel";
        assert_eq!(classify(s), (Status::Waiting, "Trust this folder?".into()));
        let q = crate::chat::question(s).unwrap();
        assert_eq!(q.choices.iter().map(|c| c.label.as_str()).collect::<Vec<_>>(), ["No, exit", "Yes, I trust this folder"]);
        assert_eq!(classify("⏺ It asks \"Trust this folder?\"\n❯ ").0, Status::Idle);
    }

    #[test]
    fn question_text_without_menu_is_not_waiting() {
        // Claude writing "Do you want to..." in prose must not flip the status.
        assert_eq!(classify("⏺ Do you want to use serde for this?\n│ > │").0, Status::Idle);
    }
}
