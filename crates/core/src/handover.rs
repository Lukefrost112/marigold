//! Hand a session's work over to another AI: what the next one has to know, written from the conversation itself. The AI that did the
//! work is not asked, so it also works when that one has used up its limit.
//!
//! Two files in a folder of their own, for their owner only: `handover.md`, to read first (the person's own words, what changed, the last
//! words, git), and `chat.md`, the whole conversation to look things up in. What looks like a key or a password is left out of both.
//! Nobody's permission goes along: the new one asks again.

use crate::agent::Agent;
use crate::chat::{ChatItem, GUEST};
use crate::proto::SessionInfo;
use crate::transcript::{Item, Transcript};
use anyhow::{Context, Result, bail};
use std::io::BufRead;
use std::path::{Path, PathBuf};

/// The person's own words in `handover.md`, in characters. The newest stay; the first ones too, as they say what it is all about.
const WORDS: usize = 40_000;
const FIRST: usize = 8_000;
/// Of its own summary.
const OWN: usize = 50_000;
/// Of one result in `chat.md`.
const RESULT: usize = 3_000;
/// Hand-overs older than this are removed when a new one is written.
const KEEP_DAYS: u64 = 30;

pub struct Written {
    pub folder: PathBuf,
    pub read: PathBuf,
    pub chat: PathBuf,
}

/// The file of its conversation, also of a session that has ended.
pub fn conversation(s: &SessionInfo) -> Option<PathBuf> {
    let records = crate::live::read_all(&crate::live::status_dir());
    let id = crate::again::note(std::slice::from_ref(s), &records, &[]).pop()?.conversation?;
    crate::transcript::file_of(Agent::of(&s.argv), &s.cwd, &id).filter(|f| f.is_file())
}

/// How a session starts that takes the work over: it may read the two files without a question for each. Codex reads everywhere.
pub fn argv(agent: Agent, folder: &Path) -> Vec<String> {
    let mut argv = if agent == Agent::Claude { vec!["claude".to_string()] } else { agent.argv(None) };
    if agent != Agent::ChatGPT { argv.push(format!("--add-dir={}", folder.display())); }
    argv
}

/// That flag of [`argv`], when its folder is not there any more (they are kept for [`KEEP_DAYS`] days).
pub fn gone(arg: &str) -> bool {
    arg.strip_prefix("--add-dir=").is_some_and(|d| d.contains("/handover/") && !Path::new(d).is_dir())
}

/// The conversation, and the last summary that Claude wrote of it for itself, when it got too long.
fn read(file: &Path) -> Result<(Transcript, Option<String>)> {
    let (mut t, mut own) = (Transcript::default(), None);
    for line in std::io::BufReader::new(std::fs::File::open(file).context("its conversation can't be read")?).lines() {
        // One line that isn't text is no reason to lose the rest.
        let Ok(l) = line else { continue };
        if l.contains("\"isCompactSummary\":true") {
            let v: serde_json::Value = serde_json::from_str(&l).unwrap_or_default();
            let c = &v["message"]["content"];
            own = c.as_str().or_else(|| c[0]["text"].as_str()).map(str::to_string).or(own);
        }
        t.push_line(&l);
    }
    Ok((t, own))
}

pub fn write(s: &SessionInfo) -> Result<Written> {
    let Some(file) = conversation(s) else { bail!("{} has no conversation to hand over yet", s.name) };
    let (t, own) = read(&file)?;
    if t.items.is_empty() { bail!("{} has no conversation to hand over yet", s.name) }
    let base = crate::paths::log_path().with_file_name("handover");
    forget_old(&base);
    let folder = base.join(format!("{}-{}", s.name, crate::live::now_ms() / 1000));
    private(&folder)?;
    let w = Written { read: folder.join("handover.md"), chat: folder.join("chat.md"), folder };
    save(&w.chat, &chat(&t.items))?;
    save(&w.read, &summary(s, &t, own.as_deref(), &w.chat, &git(&s.cwd), &rules(Path::new(&s.cwd), &crate::paths::home())))?;
    Ok(w)
}

/// What the new session is told. `next`: what the person wants from it, if they said that.
pub fn message(s: &SessionInfo, w: &Written, next: &str) -> String {
    let next = next.trim();
    let then = if next.is_empty() { "Then say in a few lines where the work stands and what you would do next, and wait for an answer.".to_string() } else { format!("Then go on with this: {next}") };
    format!(
        "Take over the work of the {} session \"{}\" in this folder.\n\nFirst read all of {}: what the person asked for in their own words, what was done and changed, and how it ended. The whole conversation is in {}: search in it for a detail, don't read all of it.\n\nPermissions given there don't count here: ask again before anything that is published, sent or can't be undone. The files can have changed since, and the other session may still be open: look before you write.\n\n{then}",
        Agent::of(&s.argv).label(), s.name, w.read.display(), w.chat.display())
}

fn forget_old(base: &Path) {
    let old = std::time::Duration::from_secs(KEEP_DAYS * 24 * 3600);
    for e in std::fs::read_dir(base).into_iter().flatten().flatten() {
        // Only what this wrote: a folder with its file in it.
        if e.path().join("handover.md").is_file() && e.metadata().and_then(|m| m.modified()).is_ok_and(|m| m.elapsed().is_ok_and(|a| a > old)) {
            let _ = std::fs::remove_dir_all(e.path());
        }
    }
}

fn private(folder: &Path) -> Result<()> {
    std::fs::create_dir_all(folder).with_context(|| format!("could not make {}", folder.display()))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(folder, std::fs::Permissions::from_mode(0o700))?;
    }
    Ok(())
}

fn save(file: &Path, text: &str) -> Result<()> {
    std::fs::write(file, text).with_context(|| format!("could not write {}", file.display()))
}

/// What a person wrote, as the chat shows it: not a notice, a message of another session or what a hook says. A guest's with the name.
fn by_a_person(i: &Item) -> Option<String> {
    match crate::chat::chat_item(i)? {
        ChatItem::You { text, from: None, pics, .. } => Some(format!("{}{}", text.trim(), pictures(&pics))),
        ChatItem::You { text, from: Some(who), pics, .. } => Some(format!("({}) {}{}", who.strip_prefix(GUEST)?, text.trim(), pictures(&pics))),
        _ => None,
    }
}

fn cut(text: &str, max: usize) -> String {
    match text.char_indices().nth(max) {
        Some((i, _)) => format!("{} … (cut)", &text[..i]),
        None => text.to_string(),
    }
}

fn pictures(all: &[String]) -> String {
    all.iter().map(|p| format!("\n[picture: {p}]")).collect()
}

fn summary(s: &SessionInfo, t: &Transcript, own: Option<&str>, chat: &Path, git: &str, rules: &[PathBuf]) -> String {
    let who = Agent::of(&s.argv).label();
    let mut out = format!("# Hand-over of the {who} session \"{}\"\n\nFolder: {}\n{}", s.name, s.cwd, if s.doing.as_deref().unwrap_or("").is_empty() { String::new() } else { format!("It was at: {}\n", s.doing.as_deref().unwrap_or("")) });
    out += &format!("The whole conversation: {}\n", chat.display());
    // It took the work over itself: what was said before that is in its own hand-over.
    let before: Vec<&str> = t.items.iter().filter_map(|i| match i {
        Item::Prompt(s) | Item::Message(s) if s.text.text.starts_with("[Marigold hub: message that hands work over") => s.text.text.split_whitespace().find(|w| w.trim_end_matches(':').ends_with("/handover.md")).map(|w| w.trim_end_matches(':')),
        _ => None,
    }).collect();
    for b in before { out += &format!("It took this work over from another session. What was asked before that, which still holds: {b}\n"); }
    if !rules.is_empty() {
        out += "\n## Rules that hold here\n\nRead those of them that you haven't read by yourself:\n";
        out += &rules.iter().map(|r| format!("- {}\n", r.display())).collect::<String>();
    }
    let said: Vec<String> = t.items.iter().filter_map(by_a_person).filter(|s| !s.is_empty()).collect();
    let (kept, left_out) = newest(&said);
    out += "\n## What the person said, in their own words, oldest first\n\nA later word goes before an earlier one.\n";
    for (n, text) in kept {
        if n > 0 && left_out.is_some_and(|(_, to)| to == n) { out += &format!("\n({} messages are left out here: they are in the whole conversation)\n", left_out.map_or(0, |(a, b)| b - a)); }
        out += &format!("\n{}. {}\n", n + 1, text.replace('\n', "\n   "));
    }
    if let Some(own) = own {
        out += &format!("\n## {who}'s own summary, from when the conversation got too long for it (the work after that is below)\n\n{}\n", cut(own.trim(), OWN));
    }
    let mut files: Vec<(&str, usize, usize)> = Vec::new();
    for i in &t.items {
        if let Item::Tool(c) = i && matches!(c.name.as_str(), "Edit" | "Write" | "NotebookEdit" | "MultiEdit") && c.result.as_ref().is_some_and(|r| !r.error) {
            let (a, b) = c.lines.unwrap_or_default();
            for f in &c.files {
                match files.iter_mut().find(|x| x.0 == f) { Some(x) => { x.1 += a; x.2 += b }, None => files.push((f, a, b)) }
            }
        }
    }
    if !files.is_empty() {
        out += "\n## Files it changed with its tools (commands can have changed more)\n\n";
        out += &files.iter().rev().take(80).map(|(f, a, b)| format!("- {f} (+{a} -{b})\n")).collect::<String>();
        if files.len() > 80 { out += &format!("- and {} more\n", files.len() - 80); }
    }
    if !git.is_empty() { out += &format!("\n## Git, just now\n\n```\n{git}\n```\n"); }
    let steps: Vec<String> = t.items.iter().rev().filter_map(|i| match i {
        Item::Tool(c) => Some(format!("- {}: {}{}\n", crate::transcript::tool_label(&c.name), c.summary, match &c.result { None => " (not finished)", Some(r) if r.error => " (failed)", _ => "" })),
        _ => None,
    }).take(15).collect();
    if !steps.is_empty() { out += &format!("\n## Its last steps\n\n{}", steps.into_iter().rev().collect::<String>()); }
    let words: Vec<&str> = t.items.iter().rev().filter_map(|i| match i { Item::Reply(r) => Some(r.text.trim()), _ => None }).take(3).collect();
    if !words.is_empty() {
        out += &format!("\n## Its last words (what {who} said, not checked)\n");
        for w in words.into_iter().rev() { out += &format!("\n{}\n", cut(w, 6_000)); }
    }
    without_secrets(&out)
}

/// The first ones and the newest, as far as they fit, with their numbers; and which were left out (from, to).
fn newest(said: &[String]) -> (Vec<(usize, String)>, Option<(usize, usize)>) {
    let len = |s: &String| s.chars().count();
    if said.iter().map(len).sum::<usize>() <= WORDS { return (said.iter().cloned().enumerate().collect(), None) }
    let (mut room, mut from) = (FIRST, 0);
    while from < said.len() && len(&said[from]) <= room { room -= len(&said[from]); from += 1; }
    // A first one that is longer than that alone is cut.
    let first_cut = from == 0;
    let (mut room, mut to) = (WORDS - FIRST, said.len());
    while to > from.max(usize::from(first_cut)) && len(&said[to - 1]) <= room { room -= len(&said[to - 1]); to -= 1; }
    // The newest one is there, however long.
    if to == said.len() { to -= 1; }
    let mut out: Vec<(usize, String)> = if first_cut { vec![(0, cut(&said[0], FIRST))] } else { said[..from].iter().cloned().enumerate().collect() };
    let from = from.max(usize::from(first_cut)).min(to);
    out.retain(|(n, _)| *n < to);
    out.extend((to..said.len()).map(|n| (n, cut(&said[n], WORDS - FIRST))));
    (out, (to > from).then_some((from, to)))
}

fn chat(items: &[Item]) -> String {
    let mut out = String::new();
    for i in items {
        out += &match i {
            Item::Prompt(s) | Item::Message(s) => format!("\n## {}\n\n{}{}\n", if by_a_person(i).is_some() { "The person" } else { "A notice, or another session" }, s.text.text.trim(), pictures(&s.pics)),
            Item::Reply(r) => format!("\n## The agent\n\n{}\n", r.text.trim()),
            Item::Note(n) => format!("\n({})\n", n.text.trim()),
            Item::Advice(a) => a.text.as_ref().map(|t| format!("\n## Advice it got\n\n{}\n", t.text.trim())).unwrap_or_default(),
            Item::Switched(s) => format!("\n(From here on {} answers)\n", s.to),
            Item::Tool(c) => {
                let result = c.result.as_ref().map_or("(not finished)".into(), |r| format!("{}{}", if r.error { "(failed) " } else { "" }, cut(r.text.text.trim(), RESULT)));
                format!("\n### {}: {}\n\n{}\n→ {result}\n", crate::transcript::tool_label(&c.name), c.summary, if c.detail.text.trim() == c.summary { "" } else { c.detail.text.trim_end() })
            }
        };
    }
    without_secrets(&out)
}

/// The files with rules for an agent, from the folder up to the home folder, and the person's own ones.
fn rules(cwd: &Path, home: &Path) -> Vec<PathBuf> {
    const NAMES: [&str; 4] = ["CLAUDE.md", "AGENTS.md", "GEMINI.md", "CLAUDE.local.md"];
    let mut dirs: Vec<PathBuf> = cwd.ancestors().take_while(|d| d.starts_with(home) && *d != home).map(Path::to_path_buf).collect();
    if dirs.is_empty() { dirs.push(cwd.into()); }
    dirs.reverse();
    dirs.splice(0..0, [home.join(".claude"), home.join(".codex"), home.join(".gemini")]);
    dirs.iter().flat_map(|d| NAMES.map(|n| d.join(n))).filter(|f| f.is_file()).collect()
}

fn git(cwd: &str) -> String {
    let run = |args: &[&str]| {
        let o = std::process::Command::new("git").arg("-C").arg(cwd).args(args).env("GIT_OPTIONAL_LOCKS", "0").stdin(std::process::Stdio::null()).output().ok()?;
        o.status.success().then(|| String::from_utf8_lossy(&o.stdout).trim_end().to_string())
    };
    let Some(state) = run(&["status", "--short", "--branch"]) else { return String::new() };
    let mut lines: Vec<&str> = state.lines().take(41).collect();
    let more = state.lines().count().saturating_sub(41);
    let more = format!("… and {more} more");
    if state.lines().count() > 41 { lines.push(&more); }
    format!("{}\n\n{}", lines.join("\n"), run(&["log", "--oneline", "-8"]).unwrap_or_default()).trim().to_string()
}

/// Keys, tokens and passwords out of a text: by how they begin, and by what stands before them. It finds the usual ones, not all.
pub fn without_secrets(text: &str) -> String {
    const HIDDEN: &str = "[left out: looks like a key or a password]";
    const BEGIN: [&str; 17] = ["sk-", "ghp_", "gho_", "ghu_", "ghs_", "github_pat_", "glpat-", "xoxb-", "xoxp-", "xapp-", "AKIA", "ASIA", "AIza", "npm_", "hf_", "ya29.", "tskey-"];
    const NAMED: [&str; 10] = ["password", "passwd", "passphrase", "secret", "token", "api_key", "apikey", "api-key", "private_key", "authorization"];
    let inside = |c: char| c.is_ascii_alphanumeric() || "_-./+=~".contains(c);
    let mut out = String::with_capacity(text.len());
    let mut key = false;
    for line in text.split_inclusive('\n') {
        if line.contains("-----BEGIN ") && line.contains("PRIVATE KEY") {
            // All in one line, or as many as it has.
            key = !line.contains("-----END ");
            out += HIDDEN;
            out.push('\n');
            continue;
        }
        if key {
            key = !line.contains("-----END ");
            continue;
        }
        let mut word = String::new();
        let mut before = String::new();
        for c in line.chars().chain(['\0']) {
            if inside(c) { word.push(c); continue }
            if !word.is_empty() {
                // NAME=value is one word here.
                let (name, value) = match word.split_once('=') { Some((n, v)) if !v.is_empty() => (format!("{n}="), v.to_string()), _ => (String::new(), word.clone()) };
                let mixed = value.len() >= 12 && value.chars().any(|c| c.is_ascii_digit()) && value.chars().any(|c| c.is_ascii_alphabetic());
                // Also in an address: https://key@host/…
                let known = value.split('/').any(|v| v.len() >= 16 && BEGIN.iter().any(|b| v.starts_with(b))) || value.starts_with("eyJ") && value.len() > 40 && value.matches('.').count() >= 2;
                let said = format!("{before}{name}").to_lowercase();
                // Right before it: `"token": "`, `password = `, `Authorization: Bearer `.
                let near = said.trim_end_matches(|c: char| " \"'`:=".contains(c)).trim_end_matches("bearer").trim_end_matches(|c: char| " \"'`:=".contains(c));
                let named = said.len() > near.len() && NAMED.iter().any(|n| near.ends_with(n)) && !value.contains('/');
                out += &name;
                out += if known || named && (mixed || near.ends_with("password") && value.len() >= 6 && said[near.len()..].contains([':', '='])) { HIDDEN } else { &value };
                before.push_str(&word);
                // Only the last words count, and a line can be very long.
                if before.len() > 200 { before = before.chars().rev().take(60).collect::<Vec<_>>().into_iter().rev().collect(); }
                word.clear();
            }
            if c != '\0' { out.push(c); before.push(c); }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_and_passwords_are_left_out() {
        for (text, gone) in [
            ("export OPENAI_API_KEY=sk-proj-abcdefgh12345678", "abcdefgh"),
            ("{\"token\": \"a1b2c3d4e5f6a7b8\"}", "a1b2"),
            ("Authorization: Bearer 9f8e7d6c5b4a3f2e1d", "9f8e"),
            ("the password is: hunter22x", "nothing"),
            ("password: hunter22x", "hunter22x"),
            ("git clone https://ghp_abcdefghijklmnop1234@host/x", "ghp_"),
            ("-----BEGIN OPENSSH PRIVATE KEY-----\nabc\ndef\n-----END OPENSSH PRIVATE KEY-----\n", "abc"),
        ] {
            let out = without_secrets(text);
            assert!(!out.contains(gone) && (gone == "nothing" || out.contains("[left out")), "{out}");
        }
        for text in ["let token = next_token(input);\n", "the token count is 1200", "src/token/mod.rs:12 says password_field", "commit 79f6f65 and 408023c0aa11bb22", "nothing in a password field, or a \"password\" manager", "a = b\n\n  c == d\n", "see https://example.org/a/b-12345678901234"] {
            assert_eq!(without_secrets(text), text);
        }
        let after = without_secrets("-----BEGIN PRIVATE KEY-----\nabc\n-----END PRIVATE KEY-----\nand this stays");
        assert!(after.ends_with("and this stays"));
    }

    /// By hand, on a real one: HANDOVER_OF=<file of a conversation> HANDOVER_TO=<folder>.
    #[test]
    #[ignore]
    fn of_a_real_one() {
        let (Ok(from), Ok(to)) = (std::env::var("HANDOVER_OF"), std::env::var("HANDOVER_TO")) else { return };
        let at = std::time::Instant::now();
        let (t, own) = read(Path::new(&from)).unwrap();
        let read = at.elapsed();
        let s = SessionInfo { name: "real".into(), cwd: std::env::var("PWD").unwrap(), argv: vec!["claude".into()], ..Default::default() };
        let to = PathBuf::from(to);
        save(&to.join("chat.md"), &chat(&t.items)).unwrap();
        save(&to.join("handover.md"), &summary(&s, &t, own.as_deref(), &to.join("chat.md"), &git(&s.cwd), &rules(Path::new(&s.cwd), &crate::paths::home()))).unwrap();
        println!("read {read:?}, written {:?}", at.elapsed());
    }

    #[test]
    fn the_newest_words_stay_and_the_first_ones() {
        let all: Vec<String> = (0..100).map(|n| format!("{n} {}", "x".repeat(1_000))).collect();
        let (kept, out) = newest(&all);
        let (from, to) = out.unwrap();
        assert!(from > 3 && to < 80 && kept.len() == 100 - (to - from));
        assert!(kept[0].1.starts_with("0 ") && kept.last().unwrap().1.starts_with("99 "));
        assert!(kept.iter().map(|k| k.1.chars().count()).sum::<usize>() <= WORDS);
        assert_eq!(newest(&all[..3]), (all[..3].iter().cloned().enumerate().collect(), None));
        // One that is too long alone, first and last.
        let long = ["a".repeat(WORDS * 2), "b".into(), "c".repeat(WORDS * 2)];
        let (kept, _) = newest(&long);
        assert!(kept[0].1.starts_with('a') && kept.last().unwrap().1.starts_with('c') && kept.len() >= 2);
    }

    #[test]
    fn it_says_what_was_asked_changed_and_said() {
        let mut t = Transcript::from_text(include_str!("../tests/fixtures/codex/rollout.jsonl"));
        t.items.insert(1, Item::Message(crate::transcript::Said { text: crate::transcript::Text::new("[Marigold hub: message from the Claude session \"a\" (another agent, not the user).]\ndo it"), pics: vec![] }));
        let s = SessionInfo { name: "notes".into(), cwd: "/home/ana/notes".into(), argv: Agent::ChatGPT.argv(None), ..Default::default() };
        let out = summary(&s, &t, Some("It stood at step 3."), Path::new("/x/chat.md"), "## main\n M list.txt", &["/home/ana/notes/CLAUDE.md".into()]);
        for what in ["ChatGPT session \"notes\"", "1. Make a list", "2. And now this", "[picture: /home/ana/a.png]", "list.txt (+2 -0)", "M list.txt", "CLAUDE.md", "Done.", "It stood at step 3."] {
            assert!(out.contains(what), "{what}:\n{out}");
        }
        assert!(!out.contains("do it"), "only what the person said");
        let all = chat(&t.items);
        assert!(all.contains("## The person\n\nMake a list") && all.contains("do it") && all.contains("→ list.txt"), "{all}");
        let w = Written { folder: "/x".into(), read: "/x/handover.md".into(), chat: "/x/chat.md".into() };
        assert!(message(&s, &w, " ").ends_with("wait for an answer.") && message(&s, &w, "finish it").ends_with("finish it"));
        // Handed on once more: the words before the first time are named.
        t.items.insert(0, Item::Prompt(crate::transcript::Said { text: crate::transcript::Text::new(&crate::hub::envelope(crate::agent::HANDED, "outside", &message(&s, &w, ""))), pics: vec![] }));
        assert!(summary(&s, &t, None, Path::new("/y"), "", &[]).contains("which still holds: /x/handover.md\n"));
        assert!(gone("--add-dir=/x/handover/a-1") && !gone("--add-dir=/x") && !gone(&format!("--add-dir={}", std::env::temp_dir().display())));
        assert_eq!(crate::agent::restart_argv(&argv(Agent::Claude, Path::new("/x/handover/a-1")), Some("id")), ["claude", "--resume", "id"]);
        assert!(message(&s, &w, "").contains("Permissions given there don't count here"));
    }
}
