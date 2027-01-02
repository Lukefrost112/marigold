//! Codex CLI (`codex`, OpenAI's agent, which runs on a ChatGPT plan): how its screen is read, and where it keeps its
//! conversations. What is in them is read in [`crate::transcript`], its limits in [`crate::codex_usage`].
//!
//! Its screen (0.180) has no lines across it. A message is written after a "›" at the left edge; under it come an empty line
//! and one or two indented lines that say the model, the folder and some keys. Whatever it asks or opens takes that place
//! and ends with the keys it takes. The same "›" stands before a message that was sent, and before the choice you are on, so
//! only the end of the screen counts. The last lines can hold the first words of the conversation too: never search in them.

use crate::chat::{Choice, Menu, Question};
use std::path::{Path, PathBuf};

/// What an empty message field says.
const EMPTY: &str = "Ask Codex to do anything";

/// Every key that Codex names at the end of something open, in its small letters (agy writes "esc Back").
fn is_keys(line: &str) -> bool {
    let l = line.trim();
    if l.starts_with("Press enter to ") {
        return true;
    }
    let parts: Vec<&str> = l.split([' ', '|', '·']).filter(|p| !p.is_empty()).collect();
    let small = |w: &str| w.starts_with(|c: char| c.is_ascii_lowercase());
    let first = |k: &str| l.split(" · ").flat_map(|p| p.split(" | ")).flat_map(|p| p.split("   ")).map(str::trim).any(|p| p.strip_prefix(k).is_some_and(|r| small(r.trim_start())));
    if parts.is_empty() || l.contains("again to edit") || l.contains("to cycle)") || l.contains("? for shortcuts") {
        return false;
    }
    first("enter ") || first("enter/tab ") || first("←/esc ") || first("r ") && l.contains("fork") || first("esc ") && l.contains([' ', '·']) && !l.starts_with("esc to interrupt")
}

/// A line across the whole screen.
fn rule(line: &str) -> bool {
    line.starts_with("────") && line.chars().all(|c| c == '─')
}

/// The line on which a message is written, and the last line of the screen with something on it.
pub(crate) fn prompt(lines: &[&str]) -> Option<(usize, usize)> {
    let last = lines.iter().rposition(|l| !l.trim().is_empty())?;
    let at = lines[..=last].iter().rposition(|l| *l == "›" || l.starts_with("› "))?;
    let under = &lines[at + 1..=last];
    // Its own further lines are indented as well; an empty one comes before what Codex says itself.
    // In a new home it draws a line above the field and one below.
    let ruled = at > 0 && rule(lines[at - 1]);
    let own = under.iter().all(|l| l.trim().is_empty() || l.starts_with("  ") || ruled && rule(l)) && under.iter().any(|l| l.trim().is_empty() || ruled && rule(l));
    (own && !is_keys(lines[last])).then_some((at, last))
}

/// Where something open begins and where its keys stand. It is indented by two; what was said before is at the left edge, or hangs
/// under that ("    ▸ Running …", "  └ …").
fn open(lines: &[&str]) -> Option<(usize, usize)> {
    let keys = lines.iter().rposition(|l| !l.trim().is_empty())?;
    // Its keys are indented by two like all it says. Claude Code and agy point with "❯" and draw lines across.
    if !lines[keys].starts_with("  ") || !is_keys(lines[keys]) || lines.iter().any(|l| l.trim_start().starts_with('❯')) {
        return None;
    }
    let said = |l: &str| !l.is_empty() && !matches!(l, "↓" | "↑") && !l.starts_with("  ") && !l.starts_with("› ") && !l.starts_with("> ") || ["▸ ", "└ ", "Worked for "].iter().any(|s| l.trim_start().starts_with(s));
    let mut start = keys;
    let mut empty = 0;
    for i in (0..keys).rev() {
        // A message that was sent looks like the choice you are on, which has a number.
        if said(lines[i]) || lines[i].starts_with("› ") && choice(lines[i]).is_none() && !lines[i + 1..keys].iter().all(|l| l.is_empty() || l.starts_with("  ")) {
            break;
        }
        if lines[i].trim().is_empty() {
            empty += 1;
            // A page is as tall as its tabs are: its keys can stand far under it.
            if empty > 2 && start < keys { break }
            continue;
        }
        empty = 0;
        start = i;
    }
    let theirs = lines[..start].iter().rev().find(|l| !l.is_empty()).is_some_and(|l| l.starts_with("────"));
    (start < keys && !theirs).then_some((start, keys))
}

/// "› 2. Red (Recommended)  Warm" → (on it, 2, "Red (Recommended)", "Warm").
fn choice(line: &str) -> Option<(bool, u32, String, String)> {
    let l = line.trim();
    // Its first start, before anybody has signed in, points with ">".
    let on = l.starts_with(['›', '>']);
    let (n, rest) = l.trim_start_matches(['›', '>']).trim_start().split_once(". ")?;
    let n = n.parse().ok().filter(|n| (1..=99).contains(n))?;
    let (label, more) = rest.trim().split_once("  ").unwrap_or((rest.trim(), ""));
    (!label.is_empty()).then(|| (on, n, label.to_string(), more.trim().to_string()))
}

/// "Yes, proceed (y)" says its key, which is of no use on a button.
fn without_key(label: &str) -> String {
    label.strip_suffix(')').and_then(|l| l.rsplit_once(" (")).filter(|(_, k)| *k == "esc" || k.chars().count() == 1).map_or(label, |(l, _)| l).to_string()
}

/// The choices between `start` and `keys`, and the text above them.
fn choices(lines: &[&str], start: usize, keys: usize) -> Option<(String, Vec<Choice>, usize, usize)> {
    let first = (start..keys).find(|&i| choice(lines[i]).is_some_and(|c| c.1 == 1) && lines[i..keys].iter().filter_map(|l| choice(l)).filter(|c| c.0).count() == 1)?;
    let mut all: Vec<Choice> = Vec::new();
    let (mut on, mut last, mut detailed) = (None, first, false);
    for (i, l) in lines.iter().enumerate().take(keys).skip(first) {
        match choice(l) {
            Some((here, n, label, detail)) if n as usize == all.len() + 1 => {
                if here { on = Some(all.len()) }
                detailed = !detail.is_empty();
                all.push(Choice { key: n.to_string(), label, detail });
                last = i;
            }
            // Its first start leaves a line empty between them.
            _ if l.trim().is_empty() && lines[i + 1..keys].iter().find(|l| !l.trim().is_empty()).and_then(|l| choice(l)).is_some_and(|c| c.1 as usize == all.len() + 1) => {}
            _ if l.trim().is_empty() => break,
            _ if !l.starts_with("   ") => break, // "↓": the list goes on
            _ => {
                let c = all.last_mut()?;
                let to = if detailed || c.label.len() < 40 && l.starts_with("     ") { &mut c.detail } else { &mut c.label };
                // A path that was cut at the edge goes on without a space.
                if !to.is_empty() && !to.ends_with('/') { to.push(' ') }
                to.push_str(l.trim());
                last = i;
            }
        }
    }
    for c in &mut all {
        c.label = without_key(&c.label);
    }
    let text = lines[start..first].iter().map(|l| l.strip_prefix("  ").unwrap_or(l).trim_end()).collect::<Vec<_>>().join("\n");
    Some((text.trim().to_string(), all, on?, last))
}

/// Something that it has to know before it goes on: not a list that a person opened.
fn asks(keys: &str) -> bool {
    ["Press enter to ", "enter confirm", "enter continue", "trust all"].iter().any(|k| keys.contains(k)) || keys.contains("enter to submit")
}

/// These lines with every space: the keeper looks for them before it types an answer, and the line you are on is coloured
/// to the edge, so it ends in spaces.
fn as_it_stands(screen: &str, first: usize, last: usize) -> String {
    let lines: Vec<&str> = screen.lines().skip(first).take(last + 1 - first).collect();
    lines.join("\n").trim_end().to_string()
}

/// The question on its screen.
pub(crate) fn question(screen: &str) -> Option<Question> {
    let lines: Vec<&str> = screen.lines().map(str::trim_end).collect();
    let (start, keys) = open(&lines)?;
    if !asks(lines[keys]) {
        return None;
    }
    let (text, mut choices, pointer, last) = choices(&lines, start, keys)?;
    // A number takes its choice at once where it may do something and in its questions. In the others the pointer goes there.
    if !lines[keys].contains("Press enter to confirm") && !lines[keys].contains("enter to submit") {
        choices.iter_mut().for_each(|c| c.key.clear());
    }
    (!text.is_empty()).then(|| Question { text, choices, pointer, anchor: as_it_stands(screen, start, last), write: false })
}

/// A list or a page that a command opened (/model, /permissions, /status).
pub(crate) fn menu(screen: &str) -> Option<Menu> {
    let lines: Vec<&str> = screen.lines().map(str::trim_end).collect();
    let (start, keys) = open(&lines)?;
    if question(screen).is_some() {
        return None;
    }
    let text = lines[start..keys].iter().map(|l| l.strip_prefix("  ").unwrap_or(l)).collect::<Vec<_>>().join("\n").trim_matches('\n').to_string();
    // "↓" or "↑": a part of the list. The rest is reached by going through it.
    let part = lines[start..keys].iter().any(|l| matches!(l.trim(), "↓" | "↑"));
    let picks = lines[keys].contains("enter select") && !part;
    let question = picks.then(|| choices(&lines, start, keys)).flatten().map(|(text, mut choices, pointer, last)| {
        choices.iter_mut().for_each(|c| c.key.clear()); // here a number may only move the pointer
        Question { text, choices, pointer, anchor: as_it_stands(screen, start, last), write: false }
    });
    Some(Menu { text, hint: lines[keys].trim().to_string(), question })
}

/// Is this one of its screens at all?
pub(crate) fn here(screen: &str) -> bool {
    let lines: Vec<&str> = screen.lines().map(str::trim_end).collect();
    prompt(&lines).is_some() || open(&lines).is_some()
}

/// The line that ends its message field: the last empty one, or the one drawn across.
fn field_end(lines: &[&str], at: usize, last: usize) -> Option<usize> {
    (at + 1..=last).rev().find(|&i| lines[i].is_empty() || rule(lines[i]))
}

/// What stands in its message field, not sent.
pub fn typed(screen: &str) -> Option<String> {
    let lines: Vec<&str> = screen.lines().map(str::trim_end).collect();
    let (at, last) = prompt(&lines)?;
    // What it says itself comes after the last empty line.
    let end = field_end(&lines, at, last)?;
    let own = lines[at..end].iter().enumerate().map(|(i, l)| if i == 0 { l.trim_start_matches('›').trim() } else { l.trim() }).collect::<Vec<_>>().join("\n");
    Some(own.trim().to_string()).filter(|t| !t.is_empty() && t != EMPTY)
}

/// The line over its message field while it works: "• Working (3s • esc to interrupt)". What waits in its queue stands between the two.
pub(crate) fn works(screen: &str) -> Option<String> {
    let lines: Vec<&str> = screen.lines().map(str::trim_end).collect();
    let (at, _) = prompt(&lines)?;
    let line = lines[..at].iter().rev().filter(|l| !l.is_empty() && !rule(l) && !l.starts_with(' ')).find(|l| !l.starts_with("• Queued ") && !l.starts_with("• Messages to be "))?;
    let (what, how) = line.strip_prefix("• ").or_else(|| line.strip_prefix("◦ "))?.rsplit_once(" (").filter(|(_, h)| h.split_once("esc to interrupt)").is_some_and(|(_, rest)| rest.is_empty() || rest.starts_with(" · ")))?;
    Some(format!("{what} ({})", how.split(" • ").next().unwrap_or("").trim()))
}

/// The last words above its message field say that it was stopped.
pub(crate) fn stopped(screen: &str) -> bool {
    let lines: Vec<&str> = screen.lines().map(str::trim_end).collect();
    prompt(&lines).is_some_and(|(at, _)| lines[..at].iter().rev().find(|l| !l.is_empty() && !rule(l)).is_some_and(|l| l.starts_with("■ Conversation interrupted")))
}

/// What waits until its turn is over ("Queued follow-up inputs").
pub fn queue(screen: &str) -> Vec<String> {
    let lines: Vec<&str> = screen.lines().map(str::trim_end).collect();
    let Some((at, _)) = prompt(&lines) else { return Vec::new() };
    let Some(head) = lines[..at].iter().rposition(|l| l.starts_with("• Queued ") || l.starts_with("• Messages to be ")) else { return Vec::new() };
    let mut out: Vec<String> = Vec::new();
    for l in &lines[head + 1..at] {
        match l.trim_start().strip_prefix("↳ ") {
            Some(m) => out.push(m.trim().to_string()),
            None if l.starts_with("    ") && !l.contains("edit last queued") && !l.trim().is_empty() => if let Some(m) = out.last_mut() { m.push(' '); m.push_str(l.trim()) },
            _ => {}
        }
    }
    out
}

/// A message as it has to be written for Codex. Its list of files and skills opens at the "@" or "$" of a last word, and takes the Enter:
/// a space after the word closes it.
pub fn message(text: &str) -> String {
    let word = text.rsplit(char::is_whitespace).next().unwrap_or("");
    if word.starts_with(['@', '$']) { format!("{text} ") } else { text.to_string() }
}

/// Does it stand there with an empty field? Its hooks say nothing before its first message (0.180), and nothing at all until the
/// person allows them: then only the screen tells that a message can go in.
#[cfg(any(unix, test))]
pub(crate) fn rests(screen: &str) -> bool {
    here(screen) && mode(screen).is_some() && works(screen).is_none() && question(screen).is_none() && menu(screen).is_none() && typed(screen).is_none()
}

/// Its mode, and the lines under its message field that say it: only "Plan mode" has a word there.
pub(crate) fn mode(screen: &str) -> Option<(&'static str, String)> {
    let lines: Vec<&str> = screen.lines().collect();
    let trimmed: Vec<&str> = lines.iter().map(|l| l.trim_end()).collect();
    let (at, last) = prompt(&trimmed)?;
    let own = field_end(&trimmed, at, last)? + 1;
    Some((if lines[last].contains("Plan mode (shift+tab to cycle)") { "plan" } else { "default" }, lines[own..=last].join("\n")))
}

// ---------------------------------------------------------------------------
// Its conversations
// ---------------------------------------------------------------------------

/// `~/.codex`, or where `CODEX_HOME` says.
pub fn home() -> PathBuf {
    std::env::var_os("CODEX_HOME").map(PathBuf::from).unwrap_or_else(|| crate::paths::home().join(".codex"))
}

/// Has somebody signed in? Codex keeps that in a file, or in the system's keyring when its settings say so. Neither is read here.
pub fn signed_in() -> bool {
    home().join("auth.json").is_file() || std::fs::read_to_string(home().join("config.toml")).is_ok_and(|c| c.lines().any(|l| l.trim_start().starts_with("cli_auth_credentials_store") && (l.contains("keyring") || l.contains("auto"))))
}

pub fn is_id(id: &str) -> bool {
    id.len() == 36 && id.bytes().all(|b| b.is_ascii_hexdigit() || b == b'-')
}

/// The file of conversation `id`: `sessions/2027/01/31/rollout-2027-01-31T12-00-00-<id>.jsonl`. An id begins with the time it was
/// made, so only the folders around that day are looked at, and all of them when it isn't there.
pub fn file(id: &str) -> Option<PathBuf> {
    file_in(&home().join("sessions"), id)
}

fn file_in(sessions: &Path, id: &str) -> Option<PathBuf> {
    if !is_id(id) {
        return None;
    }
    let end = format!("-{id}.jsonl");
    let within = |dir: PathBuf| std::fs::read_dir(dir).ok()?.flatten().find(|f| f.file_name().to_string_lossy().ends_with(&end)).map(|f| f.path());
    let day = u64::from_str_radix(&id.replace('-', "")[..12], 16).ok().map(|ms| (ms / 86_400_000) as i64).filter(|d| (18_000..60_000).contains(d));
    if let Some(f) = day.and_then(|d| [d, d + 1, d - 1].into_iter().find_map(|d| { let (y, m, d) = date(d); within(sessions.join(format!("{y:04}/{m:02}/{d:02}"))) })) {
        return Some(f);
    }
    days(sessions).into_iter().find_map(within)
}

/// The date of a day since 1970 (Howard Hinnant's algorithm).
fn date(day: i64) -> (i64, i64, i64) {
    let z = day + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (yoe + era * 400 + i64::from(m <= 2), m, doy - (153 * mp + 2) / 5 + 1)
}

/// Every folder of a day, the newest first.
pub fn days(sessions: &Path) -> Vec<PathBuf> {
    let mut dirs = vec![sessions.to_path_buf()];
    for _ in 0..3 {
        dirs = dirs.iter().flat_map(|d| std::fs::read_dir(d).into_iter().flatten().flatten()).filter(|e| e.file_type().is_ok_and(|t| t.is_dir())).map(|e| e.path()).collect();
    }
    dirs.sort_by(|a, b| b.cmp(a));
    dirs
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::chat;
    use crate::proto::Status;
    use crate::status::classify;

    /// As Codex 0.180 draws them, with the gaps that it leaves; the words and folders are made up.
    const REST: &str = "\n  >_ OpenAI Codex (v0.180.0)\n     /home/ana/notes\n\n\n› Say hello\n\n\n• Hello. 1. is a number, and › too.\n\n  Worked for <1s • 9:41 AM\n\n\n› Ask Codex to do anything\n\n  GPT-6.1 Sol default · /home/ana/notes · Say hello esc to interrupt enter select\n  ← for agents · ? for shortcuts                             ⚠ 2 warnings · f2 to view\n";
    const WORKS: &str = "› Look at it\n\n\n• I will look.\n\n    ▸ Running sleep 9\n\n\n• Working (1m 3s • esc to interrupt)\n\n• Queued follow-up inputs\n  ↳ and then this\n    shift+← edit last queued message\n\n\n› half a thought\n  on two lines\n\n  GPT-6.1 Sol default · /home/ana/notes · Look at it\n                                                             ⚠ 2 warnings · f2 to view\n";
    const MAY: &str = "› Write it down\n\n\n    ▸ Running touch /home/ana/list.txt\n\n\n\n\n\n  Would you like to run the following command?\n\n  Environment: local\n\n  Reason: Do you want to allow writing outside the folder?\n\n  $ touch /home/ana/list.txt\n\n\n› 1. Yes, proceed (y)\n  2. Yes, and don't ask again for commands that start with `touch /home/ana/\n     list.txt` (p)\n  3. No, and tell Codex what to do differently (esc)\n\n  Press enter to confirm or esc to cancel\n";
    const ASKS: &str = "› Which one?\n\n\n\n\n\n  Question 1/1 (1 unanswered)\n  Which colour do you want?\n\n  › 1. Red (Recommended)  Warm\n    2. Blue               Cold\n    3. None of the above  Optionally, add details in notes (tab)\n\n  tab to add notes | enter to submit answer | esc to interrupt\n";
    const TRUST: &str = "\n  Folder access\n  /home/ana/notes\n\n  Trust this folder? Codex can read, edit, and run files here.\n\n› 1. Trust and continue\n  2. Back to Agent Command Center\n\n  enter continue · esc back · ^c quit\n";
    const MODEL: &str = "  >_ OpenAI Codex (v0.180.0)\n     /home/ana/notes\n\n\n\n\n  Select Model and Effort\n\n  1. GPT-6.2 Sol            Fast, go-to model for coding and everyday work.\n› 2. GPT-6.1 Sol (current)  Previous generation model for coding and everyday\n                            work.\n  3. GPT-6 Luna             Fast and affordable model for easier tasks.\n\n  enter select · esc back\n";
    const STATUS: &str = "› Hi\n\n• Hello.\n\n  >_ Session status                                        v0.180.0\n\n   Overview   Configuration   Session\n\n  Limits:              data not available yet\n\n  ←/→ tabs · ↑/↓/j/k select · c copy all · esc close\n";

    /// In a new home: a picture, and lines above and below the field, which stay.
    #[test]
    fn its_very_first_screen_is_at_rest() {
        let line = "─".repeat(60);
        let first = format!("\n  >_ OpenAI Codex (v0.180.0)\n     /home/ana/notes\n\n       ⣀⣤⣤⣀\n\n\n{line}\n› Ask Codex to do anything\n{line}\n  GPT-6.1 Sol default · /home/ana/notes\n  ← for agents · ? for shortcuts\n");
        assert!(here(&first) && typed(&first).is_none());
        assert_eq!(crate::status::classify(&first).0, crate::proto::Status::Idle);
        assert_eq!(crate::mode::read(&first), Some("default"));
        assert_eq!(typed(&first.replace("› Ask Codex to do anything", "› half a\n  thought")).as_deref(), Some("half a\nthought"));
        let ruled = WORKS.replace("› half a thought", &format!("{line}\n› half a thought")).replace("  on two lines\n", &format!("  on two lines\n{line}"));
        assert_eq!((works(&ruled), queue(&ruled), typed(&ruled)), (works(WORKS), queue(WORKS), typed(WORKS)));
        assert!(works(&ruled).is_some() && stopped(&first.replace("⣀⣤⣤⣀", "\n■ Conversation interrupted - tell the model what to do")));
        // Claude Code draws such lines too, with its own sign.
        assert!(!here(&first.replace('›', "❯")));
    }

    #[test]
    fn the_screens_of_the_others_are_not_its() {
        for who in ["claude", "agy"] {
            for f in std::fs::read_dir(Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures").join(who)).unwrap().flatten().filter(|f| f.path().extension().is_some_and(|x| x == "txt")) {
                assert!(!here(&std::fs::read_to_string(f.path()).unwrap()), "{who}: {:?}", f.file_name());
            }
        }
    }

    /// Over screens that were kept from the real program: `MARIGOLD_CODEX_SCREENS=<folder> cargo test real_screens -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn what_is_read_from_real_screens() {
        let all = std::env::var("MARIGOLD_CODEX_SCREENS").unwrap();
        let mut files: Vec<PathBuf> = all.split(':').flat_map(|d| std::fs::read_dir(d).unwrap().flatten()).map(|f| f.path()).filter(|p| p.extension().is_some_and(|x| x == "txt")).collect();
        files.sort();
        for f in files {
            let s = std::fs::read_to_string(&f).unwrap();
            let q = question(&s).map(|q| (q.pointer, q.choices.iter().map(|c| format!("{}={}", c.key, c.label)).collect::<Vec<_>>()));
            println!("{}/{} here={} {:?} q={q:?} menu={:?} typed={:?} queue={:?} mode={:?}", f.parent().unwrap().file_name().unwrap().to_string_lossy(), f.file_stem().unwrap().to_string_lossy(), here(&s), crate::status::classify(&s), menu(&s).map(|m| m.hint), typed(&s), queue(&s), mode(&s).map(|m| m.0));
        }
    }

    #[test]
    fn at_rest_it_takes_a_message() {
        assert_eq!(classify(REST).0, Status::Idle, "words in its last lines are no state");
        assert!(here(REST) && chat::question(REST).is_none() && chat::menu(REST).is_none() && chat::in_the_way("notes", REST).is_none());
        assert_eq!(typed(REST), None);
        assert_eq!(mode(REST).unwrap().0, "default");
        assert!(rests(REST) && !rests(WORKS) && !rests(MAY));
        assert!(REST.contains(&mode(REST).unwrap().1));
        let plan = REST.replace("                             ⚠ 2", "  Plan mode (shift+tab to cycle) · ⚠ 2");
        assert_eq!((mode(&plan).unwrap().0, crate::mode::read(&plan)), ("plan", Some("plan")));
        assert!(!here("────\n❯ \n────\n  ⏸ manual mode on"), "Claude's");
        assert!(!here("› quoted\n❯ 1. Yes\n  2. No\n\n  Enter to confirm · esc to cancel"));
    }

    #[test]
    fn at_work_it_says_so_and_what_waits() {
        assert_eq!(classify(WORKS), (Status::Working, "Working (1m 3s)".into()));
        assert_eq!(queue(WORKS), ["and then this"]);
        let checks = WORKS.replace("• Working (1m 3s • esc to interrupt)\n", "• Reviewing approval request (5s • esc to interrupt)\n  └ MCP send_message on marigold\n");
        assert_eq!(classify(&checks), (Status::Working, "Reviewing approval request (5s)".into()));
        let alone = checks.replace("• Queued follow-up inputs\n  ↳ and then this\n    shift+← edit last queued message", "");
        assert_eq!(classify(&alone).0, Status::Working);
        assert_eq!(typed(WORKS).as_deref(), Some("half a thought\non two lines"));
        let quoted = REST.replace("• Hello. 1. is a number, and › too.", "• It says (3s • esc to interrupt) while it works.");
        assert_eq!(classify(&quoted).0, Status::Idle);
        let off = WORKS.replace("• Working (1m 3s • esc to interrupt)\n\n• Queued follow-up inputs\n  ↳ and then this\n    shift+← edit last queued message", "■ Conversation interrupted - use /feedback if something went wrong");
        assert_eq!(classify(&off), (Status::Idle, "Interrupted".into()));
    }

    #[test]
    fn a_permission_has_its_command_and_its_buttons() {
        let q = chat::question(MAY).unwrap();
        assert!(q.text.starts_with("Would you like to run") && q.text.ends_with("$ touch /home/ana/list.txt"), "{}", q.text);
        assert_eq!(q.choices.iter().map(|c| (c.key.as_str(), c.label.as_str())).collect::<Vec<_>>(), [("1", "Yes, proceed"), ("2", "Yes, and don't ask again for commands that start with `touch /home/ana/list.txt`"), ("3", "No, and tell Codex what to do differently")]);
        assert_eq!(q.pointer, 0);
        assert!(MAY.contains(&q.anchor), "the keeper compares it with the screen");
        let coloured = MAY.replace("\n\n", "\n \n").lines().map(|l| if l.starts_with('›') { format!("{l:<118}") } else { l.to_string() }).collect::<Vec<_>>().join("\n");
        let there = question(&coloured).unwrap();
        assert!(coloured.contains(&there.anchor) && there.choices == q.choices && there.text == q.text, "also where the line you are on ends in spaces");
        assert_eq!(classify(MAY), (Status::Waiting, "Would you like to run the following command?".into()));
        assert!(chat::menu(MAY).is_none() && chat::in_the_way("notes", MAY).unwrap().contains("waiting for an answer"));
    }

    #[test]
    fn its_question_is_no_work_although_it_can_be_interrupted() {
        assert_eq!(classify(ASKS), (Status::Waiting, "Which colour do you want?".into()));
        let q = chat::question(ASKS).unwrap();
        assert_eq!(q.choices.iter().map(|c| (c.label.as_str(), c.detail.as_str())).collect::<Vec<_>>(), [("Red (Recommended)", "Warm"), ("Blue", "Cold"), ("None of the above", "Optionally, add details in notes (tab)")]);
        assert!(ASKS.contains(&q.anchor) && !q.text.contains("Which one?"));
    }

    #[test]
    fn a_new_folder_and_the_first_start_ask_too() {
        let q = chat::question(TRUST).unwrap();
        assert!(q.text.contains("/home/ana/notes") && q.choices.len() == 2);
        assert_eq!(classify(TRUST).0, Status::Waiting);
        let first = "\n  Welcome to Codex, OpenAI's command-line coding agent\n\n  Choose how you want to use Codex.\n\n> 1. Sign in with ChatGPT\n     Usage included with Plus, Pro, Business, and Enterprise plans\n\n  2. Sign in with Device Code\n     Sign in from another device with a one-time code\n\n  Press enter to continue\n";
        assert_eq!(classify(first).0, Status::Waiting);
        assert!(chat::in_the_way("notes", first).is_some());
        let hooks = "  Hooks need review\n  3 hooks are new or changed.\n\n› 1. Review hooks\n  2. Trust all and continue\n  3. Continue without trusting (hooks won't run)\n\n  enter confirm · esc skip\n";
        assert_eq!(chat::question(hooks).unwrap().choices[2].label, "Continue without trusting (hooks won't run)");
    }

    #[test]
    fn what_a_command_opened_is_a_menu() {
        let m = chat::menu(MODEL).unwrap();
        assert!(m.text.starts_with("Select Model and Effort") && m.hint == "enter select · esc back");
        let q = m.question.unwrap();
        assert_eq!((q.pointer, q.choices.len(), q.choices[1].label.as_str()), (1, 3, "GPT-6.1 Sol (current)"));
        assert_eq!(q.choices[1].detail, "Previous generation model for coding and everyday work.");
        assert!(q.choices.iter().all(|c| c.key.is_empty()) && MODEL.contains(&q.anchor));
        assert!(chat::question(MODEL).is_none() && classify(MODEL).0 == Status::Idle);
        let s = chat::menu(STATUS).unwrap();
        assert!(s.text.starts_with(">_ Session status") && s.question.is_none() && s.hint.ends_with("esc close"));
        assert!(chat::in_the_way("notes", STATUS).is_some(), "a letter typed there is a key: c copies");
        let long = MODEL.replace("tasks.\n", "tasks.\n↓\n");
        assert!(chat::menu(&long).is_some_and(|m| m.question.is_none()), "only a part of it");
    }

    #[test]
    fn a_word_at_the_end_doesnt_take_the_enter() {
        assert_eq!(message("look at @notes"), "look at @notes ");
        assert_eq!(message("use $imagegen"), "use $imagegen ");
        assert_eq!(message("mail ana@home"), "mail ana@home");
        assert_eq!(message("@a first"), "@a first");
    }

    #[test]
    fn a_conversation_is_found_by_its_day_or_by_looking() {
        let dir = std::env::temp_dir().join(format!("marigold-codex-{}", std::process::id()));
        let id = "01a2d612-fd59-7171-b25a-e1950fe6630f"; // made on 2 January 2027
        assert_eq!(date(20_820), (2027, 1, 2));
        for (day, id) in [("2027/01/02", id), ("2025/03/04", "11111111-2222-4333-8444-555555555555")] {
            std::fs::create_dir_all(dir.join(day)).unwrap();
            std::fs::write(dir.join(day).join(format!("rollout-x-{id}.jsonl")), "").unwrap();
            assert!(file_in(&dir, id).unwrap().starts_with(dir.join(day)), "{id}");
        }
        assert_eq!(file_in(&dir, "01a2d612-fd59-7171-b25a-000000000000"), None);
        assert_eq!(file_in(&dir, "../../../etc/passwd"), None);
        std::fs::remove_dir_all(dir).unwrap();
    }
}
