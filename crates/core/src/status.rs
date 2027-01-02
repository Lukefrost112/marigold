//! Guess what a session is doing from the text on its screen.
//!
//! These are heuristics tuned for Claude Code's TUI. They only read the visible
//! screen (not the scrollback), so old text that scrolled away never counts.
//!
//! - **Working**: Claude's spinner line, `✻ Thinking… (12s · ↓ 91 tokens)` over the message box ([`spinner`]); older versions
//!   (and agy) end it with `esc to interrupt`.
//! - **Waiting**: a permission/choice prompt is showing, e.g.
//!   `Do you want to proceed?` with `❯ 1. Yes` / `2. No`.
//! - **Idle**: anything else while the program runs.

use crate::proto::Status;

/// Returns the status and a one-line activity description.
pub fn classify(screen: &str) -> (Status, String) {
    if crate::codex::here(screen) {
        return codex(screen);
    }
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
    // "Trust this folder?", or "repository?" under git: whatever it calls it.
    if let Some(l) = lines.iter().find(|l| l.starts_with("Trust this ") && l.ends_with('?') && l.len() < 60) && lines.last().is_some_and(|l| l.contains("enter to confirm")) {
        return (Status::Waiting, l.to_string());
    }
    // Claude's own question, by its head. A menu that a person opened (/theme) has the same last line.
    if lines.last().is_some_and(|l| l.contains("↑/↓ to navigate") && l.contains("esc to cancel"))
        && let Some(at) = lines.iter().rposition(|l| l.starts_with("────"))
        && lines.get(at + 1).is_some_and(|l| l.starts_with("Ask · ") || l.starts_with("Ask  "))
        && let Some(asks) = lines.get(at + 2)
    {
        return (Status::Waiting, shorten(asks, 80));
    }
    // With its message box open the agent asks nothing: a menu stands in the box's place. What looks like one is its own text.
    let has_choice = !box_open(screen) && lines.iter().any(|l| is_choice_line(l));
    for l in lines.iter().rev() {
        let low = l.to_lowercase();
        if question_markers.iter().any(|m| low.contains(m)) && (has_choice || !box_open(screen) && low.contains("press enter")) {
            return (Status::Waiting, shorten(strip_box(l), 80));
        }
    }

    // Over an open message box only its own line counts, and what stands below the box: the same words in an answer are only words.
    let below = if box_open(screen) { lines.iter().rposition(|l| l.trim_start().starts_with("────")).map_or(0, |i| i + 1) } else { 0 };
    for l in spinner(screen).iter().chain(lines[below..].iter().rev()) {
        let low = l.to_lowercase();
        if spinner(screen).as_ref() == Some(l) || low.contains("esc to interrupt") || low.contains("esc to cancel") && low.contains('…') {
            // The line under the message box ("← for agents · esc to interrupt") says that it works, not at what: there it stands in no brackets.
            if low.split_once("esc to interrupt").is_some_and(|(before, _)| before.matches('(').count() == before.matches(')').count() && !before.contains('…')) {
                return (Status::Working, "Working".into());
            }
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

    if let Some(doing) = agy_works(screen) {
        return (Status::Working, shorten(&doing, 80));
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

/// Codex (ChatGPT): its question first, because "esc to interrupt" stands under that one too.
fn codex(screen: &str) -> (Status, String) {
    if let Some(q) = crate::codex::question(screen) {
        let asks = q.text.lines().map(str::trim).find(|l| l.ends_with('?')).or_else(|| q.text.lines().next()).unwrap_or("Needs your answer");
        return (Status::Waiting, shorten(asks, 80));
    }
    if let Some(doing) = crate::codex::works(screen) {
        return (Status::Working, shorten(&doing, 80));
    }
    (Status::Idle, if crate::codex::stopped(screen) { "Interrupted".into() } else { String::new() })
}

/// What agy (Gemini) is at: a turning sign of dots at the left edge, a few words and how long, over its prompt and over what
/// waits in its queue. It is gone when the turn ends; answers and tool results are indented, so none of theirs is taken for it.
pub(crate) fn agy_works(screen: &str) -> Option<String> {
    let lines: Vec<&str> = screen.lines().collect();
    let (Some(top), _) = crate::chat::agy_prompt(&lines)? else { return None };
    let line = lines[..top].iter().rev().find(|l| !(l.trim().is_empty() || l.starts_with("▸ ") || l.starts_with("  ")))?;
    let said = line.strip_prefix(|c: char| ('\u{2801}'..='\u{28ff}').contains(&c))?;
    said.starts_with(' ').then(|| said.trim().to_string())
}

/// The line over the message box that turns while Claude works: a sign, a word, "…" and how long. What is under it (its list of tasks, a
/// tip) is indented; after the turn it says "✻ Worked for 3m", without the "…".
fn spinner(screen: &str) -> Option<&str> {
    if !box_open(screen) {
        return None;
    }
    let raw: Vec<&str> = screen.lines().collect();
    let top = raw.iter().enumerate().filter(|(_, l)| l.trim_start().starts_with("────")).map(|(i, _)| i).rev().nth(1)?;
    let l = raw[..top].iter().rev().find(|l| !l.is_empty() && !l.starts_with(' '))?.trim_end();
    let (word, rest) = l.strip_prefix(['✢', '✳', '✶', '✻', '✽', '·', '*'])?.strip_prefix(' ')?.split_once("… (")?;
    (rest.ends_with(')') && rest.starts_with(|c: char| c.is_ascii_digit()) && word.chars().count() < 80).then_some(l)
}

/// The message box between the last two lines across the screen: `❯`, with nothing or what somebody types. A menu's `❯ 1. Yes` isn't one.
pub(crate) fn box_open(screen: &str) -> bool {
    let raw: Vec<&str> = screen.lines().map(str::trim).collect();
    let rules: Vec<usize> = raw.iter().enumerate().filter(|(_, l)| l.starts_with("────")).map(|(i, _)| i).collect();
    let [.., top, bottom] = rules[..] else { return false };
    raw.get(top + 1).is_some_and(|l| top + 1 < bottom && l.starts_with(['❯', '>']) && !is_choice_line(l)) && !raw[top + 1..].iter().any(|l| is_choice_line(l))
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
        assert_eq!(classify(&f("working")), (Status::Working, "Loading...".into()));
        for n in ["working-1.6.6", "queue", "queue-sending"] {
            assert_eq!(classify(&f(n)).0, Status::Working, "{n}");
        }
        // Such a sign inside an answer, or further up than its last words, says nothing.
        let rule = "─".repeat(40);
        let rests = |above: &str| classify(&format!("> draw\n\n{above}\n\n{rule}\n>\n{rule}\n? for shortcuts")).0;
        assert_eq!(rests("  ⣷ like this"), Status::Idle);
        assert_eq!(rests("⣷ Drafting... 3s\n● Done"), Status::Idle);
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
    fn words_about_a_key_are_no_work() {
        let line = "─".repeat(40);
        let over = |said: &str, below: &str| classify(&format!("● {said}\n\n{line}\n❯ \n{line}\n{below}")).0;
        assert_eq!(over("Press esc to interrupt it.", "  ? for shortcuts"), Status::Idle);
        assert_eq!(over("Loading… (esc to cancel)", ""), Status::Idle);
        assert_eq!(over("Hi", "  esc to interrupt"), Status::Working);
        for under in ["  ← for agents · esc to interrupt", "  ⏵⏵ auto mode on (shift+tab to cycle) · esc to interrupt · ← 4 agents"] {
            assert_eq!(classify(&format!("Hi\n\n{under}\n")), (Status::Working, "Working".into()), "{under}");
        }
    }

    #[test]
    fn working_spinner() {
        let screen = "⏺ Bash(cargo test)\n  ⎿  Running…\n\n✻ Compiling… (12s · ↑ 1.2k tokens · esc to interrupt)\n\n╭────╮\n│ >  │\n╰────╯\n";
        let (s, a) = classify(screen);
        assert_eq!(s, Status::Working);
        assert_eq!(a, "Compiling… (12s)");
    }

    /// Claude Code 2.1.358 doesn't write "esc to interrupt" any more.
    #[test]
    fn working_spinner_without_its_key() {
        let line = "─".repeat(60);
        let at = |above: &str| classify(&format!("● Waiting 90 seconds\n  ⎿  $ sleep 90\n\n{above}\n\n{line} stoptest ─\n❯ \n{line}\n  ⏵⏵ auto mode on"));
        assert_eq!(at("✢ Nucleating… (2s · ↓ 91 tokens)"), (Status::Working, "Nucleating… (2s)".into()));
        assert_eq!(at("✽ Caramelizing… (1h 11m 50s · ↓ 42.2k tokens)\n  ⎿  ◻ Write the test\n     ◻ Run it").0, Status::Working);
        assert_eq!(at("* Actioning… (6m 19s · ↓ 15.2k tokens · thought for 3s)").0, Status::Working);
        // Its turn is over, or it only says something like it.
        for not in ["✻ Worked for 3m 2s", "* Some point… (see below)", "● It said:\n  ✢ Nucleating… (2s)", "✢ Nucleating… (2s)\n\n● Done."] {
            assert_eq!(at(not).0, Status::Idle, "{not}");
        }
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
        // A second folder of a repository: other words, and a line more.
        let s = " Trust this repository?\n\n /home/ana/app\n Opened from /home/ana/app-two\n\n Files here can run code without asking. Learn more: https://code.claude.com/docs/en/permissions\n\n ❯ No, exit\n   Yes, I trust this repository\n\n enter to confirm · esc to cancel";
        assert_eq!(classify(s), (Status::Waiting, "Trust this repository?".into()));
        let q = crate::chat::question(s).unwrap();
        assert_eq!((q.pointer, q.choices.iter().map(|c| c.label.as_str()).collect::<Vec<_>>()), (0, vec!["No, exit", "Yes, I trust this repository"]));
        assert_eq!(classify("⏺ It asks \"Trust this folder?\"\n❯ ").0, Status::Idle);
    }

    #[test]
    fn a_message_in_the_talk_is_no_menu() {
        // What it said has "Do you want to", and what was written under it stands behind the same sign as a menu's choice.
        let line = "─".repeat(60);
        let screen = format!("● I put the word on a gold key. Do you want to\n  keep that, or go back to the blank round\n  keys?\n\n❯ [Image #21]\n  [Marigold remote: message from a guest]\n  2 issues, one for all\n  1. the sign should be a real one\n  2. some buttons have brackets\n\n✢ Tempering… (1m)\n{line}\n❯ \n{line}\n  ⏵⏵ auto mode on");
        assert!(crate::chat::question(&screen).is_none());
        assert_ne!(classify(&screen).0, Status::Waiting);
        assert_eq!(crate::mode::under_the_box(&screen).as_deref(), Some(&*format!("{line}\n  ⏵⏵ auto mode on")), "a message can go in");
        // Something typed in the box, with more lines, neither.
        assert!(crate::chat::question(&screen.replace(&format!("{line}\n❯ \n"), &format!("{line}\n❯ go on\n  and then this\n"))).is_none());
    }

    #[test]
    fn question_text_without_menu_is_not_waiting() {
        // Claude writing "Do you want to..." in prose must not flip the status.
        assert_eq!(classify("⏺ Do you want to use serde for this?\n│ > │").0, Status::Idle);
        // Nor with a numbered list, as long as the message box is there.
        let list = "● Done.\n\n  Questions for you:\n  1. Do you want to let them in this morning? I'd say yes.\n  2. Should both be open?\n\n✻ Worked for 3m\n\n";
        let line = "─".repeat(60);
        for typed in ["❯ ", "❯ yes, and the second", "❯ yes\n  and more"] {
            assert_eq!(classify(&format!("{list}{line} Bridge ─\n{typed}\n{line}\n  ⏵⏵ auto mode on")).0, Status::Idle, "{typed}");
        }
        // The same for a key that it names.
        let says = |text: &str| classify(&format!("● {text}\n\n{line} Bridge ─\n❯ \n{line}\n  ⏵⏵ auto mode on")).0;
        assert_eq!(says("Run the installer, then press Enter to continue."), Status::Idle);
        assert_eq!(classify("Run the installer, then press Enter to continue.").0, Status::Waiting, "without a box");
        // A real one below the same text still counts, with lines around it or without.
        let menu = " Bash command\n\n   rm x\n\n Do you want to proceed?\n ❯ 1. Yes\n   2. No\n\n Esc to cancel";
        assert_eq!(classify(&format!("{list}{line}\n{menu}")), (Status::Waiting, "Do you want to proceed?".into()));
        assert_eq!(classify(&format!("{list}{line}\n❯ earlier\n{line}\n{menu}")).0, Status::Waiting);
        assert_eq!(classify(&format!("{line}\nWould you like to go on?\n\n❯ 1. Yes\n  2. No\n{line}\n  3. Chat about this\n")).0, Status::Waiting);
    }

    #[test]
    fn claudes_own_question_waits() {
        let line = "─".repeat(60);
        let ask = |head: &str| format!("❯ ask me\n\n{line}\n  {head}\n\n  Which fruit do you like?\n\n  ❯ 1. Apple\n       Crisp.\n    2. Type something else\n\n  ↑/↓ to navigate · enter to select · esc to cancel\n");
        assert_eq!(classify(&ask("Ask · Fruit")), (Status::Waiting, "Which fruit do you like?".into()));
        assert_eq!(classify(&ask("Ask  Fruit ✔   Size   Submit").replace("enter to select", "space to toggle")).0, Status::Waiting, "one of several");
        assert_eq!(classify(&ask("Theme")).0, Status::Idle, "a menu somebody opened");
    }

    #[test]
    fn every_question_on_file_still_waits() {
        let mut seen = 0;
        for d in ["claude", "agy"] {
            for e in std::fs::read_dir(format!("{}/tests/fixtures/{d}", env!("CARGO_MANIFEST_DIR"))).unwrap().flatten() {
                let Ok(s) = std::fs::read_to_string(e.path()) else { continue };
                if crate::chat::question(&s).is_none_or(|q| q.choices.is_empty()) { continue }
                assert_eq!(classify(&s).0, Status::Waiting, "{:?}", e.path());
                seen += 1;
            }
        }
        assert!(seen > 2, "only {seen} screens looked at");
    }
}
