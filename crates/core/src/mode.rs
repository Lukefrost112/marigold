//! What an agent may do without asking: its permission mode. Claude Code, agy (Gemini) and Codex (ChatGPT) say it under their
//! prompt and go to the next one with Shift+Tab. Which ones a session has, and in what order, differs: Claude's
//! has no plan mode where `/plan` opens its sidebar (2.1.346 and later, 110 columns or more). So the key is pressed once,
//! the screen is read, and so on. Over a question Shift+Tab can mean yes: it goes only with the prompt's own last lines
//! on the screen, which are gone then.
use anyhow::{bail, Result};
use serde::Serialize;
use std::time::{Duration, Instant};

const SHIFT_TAB: &str = "\x1b[Z";

/// What stands under a prompt that can take a key.
#[derive(Debug, PartialEq)]
struct Shown {
    /// None: it doesn't say (Claude's tips can stand there at the start; agy's status line can be the person's own).
    mode: Option<&'static str>,
    /// The rule under the prompt and all below it, as on the screen.
    under: String,
    /// agy with nothing in its prompt: it names every mode there but the one that asks.
    bare: bool,
}

/// The mode a session's screen says it is in.
pub fn read(screen: &str) -> Option<&'static str> {
    look(screen)?.mode
}

/// What stands under the open message box: while that is there, keys go into the box and answer nothing.
pub(crate) fn under_the_box(screen: &str) -> Option<String> {
    look(screen).filter(|s| s.mode.is_some() && crate::status::box_open(screen)).map(|s| s.under)
}

fn look(screen: &str) -> Option<Shown> {
    if crate::chat::in_the_way("", screen).is_some() {
        return None;
    }
    if crate::codex::here(screen) {
        return crate::codex::mode(screen).map(|(mode, under)| Shown { mode: Some(mode), under, bare: false });
    }
    let raw: Vec<&str> = screen.lines().collect();
    let lines: Vec<&str> = raw.iter().map(|l| l.trim_end()).collect();
    let last = lines.iter().rposition(|l| !l.is_empty())?;
    let under = |bottom: usize| raw[bottom..=last].join("\n");
    if let Some((top, bottom)) = crate::chat::agy_prompt(&lines).filter(|_| !lines.iter().any(|l| l.starts_with('❯'))) {
        let first = lines[top.map_or(0, |t| t + 1)][1..].trim();
        let mode = lines[bottom + 1..].iter().rev().find_map(|l| agy_line(l)).or_else(|| agy_hint(first));
        return Some(Shown { mode, under: under(bottom), bare: first.is_empty() });
    }
    let top = crate::chat::prompt_box(&lines)?;
    let bottom = top + 1 + lines[top + 1..].iter().position(|l| l.trim_start().starts_with("────"))?;
    let mode = lines[bottom + 1..].iter().find_map(|l| claude_line(l));
    // Without its line, a list to choose from could look like a prompt.
    (mode.is_some() || crate::chat::question(screen).is_none()).then(|| Shown { mode, under: under(bottom), bare: false })
}

/// "  ⏵⏵ auto mode on (shift+tab to cycle) · esc to interrupt"
fn claude_line(l: &str) -> Option<&'static str> {
    let l = l.trim_start();
    let says = l.strip_prefix("⏵⏵ ").or_else(|| l.strip_prefix("⏸ "))?;
    [("manual mode on", "manual"), ("accept edits on", "edits"), ("plan mode on", "plan"), ("auto mode on", "auto"), ("bypass permissions on", "bypass"), ("don't ask on", "dontask"), ("don’t ask on", "dontask")]
        .into_iter()
        .find_map(|(words, mode)| says.starts_with(words).then_some(mode))
}

/// agy's own line, "? for shortcuts      plan · Orchestrator · Gemini Neon · high", which leaves the mode out when it asks; and
/// Marigold's status line in its place, "plan · Orchestrator (Neon) · week 29%" ([`agy_word`]).
fn agy_line(l: &str) -> Option<&'static str> {
    let (own, says) = match l.trim_start().rsplit_once("  ") {
        Some((left, right)) => (["? for shortcuts", "esc to cancel", "Press up to edit"].iter().any(|s| left.trim_start().starts_with(s)), right),
        None => (false, l.trim_start()),
    };
    let (first, _) = says.split_once(" · ")?;
    agy_name(first).or_else(|| own.then_some("manual"))
}

fn agy_name(word: &str) -> Option<&'static str> {
    Some(match word {
        "accept-edits" => "edits",
        "plan" => "plan",
        "auto" => "auto",
        "manual" => "manual",
        _ => return None,
    })
}

/// What an empty prompt says for a while: "Plan mode: research & plan only (shift+tab to cycle)".
fn agy_hint(first: &str) -> Option<&'static str> {
    [("Accept-edits mode: ", "edits"), ("Plan mode: ", "plan"), ("Auto mode: ", "auto")].into_iter().find_map(|(words, mode)| first.starts_with(words).then_some(mode))
}

/// How Marigold's own status line says agy's mode. agy leaves `cycle_mode` out when it asks; versions from before 1.6.2
/// might not have it at all, so there nothing is said.
pub fn agy_word(line: &serde_json::Value) -> Option<String> {
    if let Some(m) = line.get("cycle_mode").and_then(|m| m.as_str()) {
        return (!m.is_empty()).then(|| m.to_string());
    }
    let version: Vec<u32> = line.get("version")?.as_str()?.trim_start_matches('v').split('.').map_while(|n| n.parse().ok()).collect();
    (version >= vec![1, 6, 2]).then(|| "manual".to_string())
}

#[derive(Debug, PartialEq, Serialize)]
pub struct Turned {
    /// The one it is in now.
    pub mode: &'static str,
    /// False: this session doesn't have the one that was asked for.
    pub found: bool,
}

/// To the mode `to`, or to the next one. `keys` types only while the given text is on the screen.
pub fn turn(to: Option<&str>, mut screen: impl FnMut() -> Result<String>, mut keys: impl FnMut(&str, &str) -> Result<()>) -> Result<Turned> {
    let mut first = screen()?;
    let codex = crate::codex::here(&first);
    // It takes no Shift+Tab while it works, and says nothing about that (0.180). Its hook says "done" a moment before its screen.
    let asked = Instant::now();
    while codex && crate::codex::works(&first).is_some() && to != look(&first).and_then(|s| s.mode) {
        if asked.elapsed() > Duration::from_secs(1) {
            bail!("ChatGPT changes its mode only between two turns: when it is done, or after a stop");
        }
        std::thread::sleep(Duration::from_millis(50));
        first = screen()?;
    }
    let mut see = move || Ok::<_, anyhow::Error>(look(&screen()?));
    let Some(mut now) = look(&first) else { bail!("The mode can be changed when nothing is open: answer or close what it shows first") };
    let start = now.mode;
    if let Some(mode) = start.filter(|m| to == Some(*m)) {
        return Ok(Turned { mode, found: true });
    }
    let mut seen: Vec<&str> = start.into_iter().collect();
    for _ in 0..12 {
        // What stands under the prompt can change just then ("↓ 2 agents"). Nothing was typed in that case.
        let mut tries = 0;
        while let Err(e) = keys(SHIFT_TAB, &now.under) {
            tries += 1;
            if tries == 5 {
                return Err(e);
            }
            std::thread::sleep(Duration::from_millis(60));
            now = match see()? { Some(s) => s, None => bail!("Something opened in between, so the mode was left as it was") };
        }
        let pressed = Instant::now();
        // Its turn is said to be over a moment before it is.
        let mut again = codex;
        let mode = loop {
            std::thread::sleep(Duration::from_millis(30));
            let Some(s) = see()? else { bail!("Something opened in between: look at the mode again when it is answered") };
            // Without a line of its own to read, agy that names no mode is in the one that asks.
            let mode = s.mode.or_else(|| (s.bare && !now.bare && pressed.elapsed() > Duration::from_millis(500)).then_some("manual"));
            if let Some(m) = mode.filter(|m| Some(*m) != now.mode) {
                now = Shown { mode, ..s };
                break m;
            }
            if again && pressed.elapsed() > Duration::from_millis(700) {
                again = false;
                keys(SHIFT_TAB, &now.under)?;
            }
            if pressed.elapsed() > Duration::from_secs(2) {
                bail!("It doesn't say which mode it is in: change it in the terminal, with Shift+Tab");
            }
        };
        if to.is_none_or(|t| t == mode) {
            return Ok(Turned { mode, found: true });
        }
        let round = seen.contains(&mode);
        seen.push(mode);
        // All round, and it isn't there: back where it was, or where it asks if that wasn't known.
        if round && (start.is_some() || mode == "manual" || !seen.contains(&"manual")) {
            return Ok(Turned { mode, found: false });
        }
    }
    bail!("the mode doesn't settle: change it in the terminal, with Shift+Tab")
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::{Cell, RefCell};

    const LINE: &str = "────────────────────";
    fn claude(under: &str) -> String {
        format!("● Done. ⏵⏵ auto mode on\n\n{LINE} Tides ─\n❯ half a thought\n{LINE}\n  {under}\n")
    }
    fn agy(prompt: &str, under: &str) -> String {
        format!("● Done.\n\n{LINE}\n> {prompt}\n{LINE}\n{under}\n")
    }

    /// Codex drops the key while it works, and for a moment after.
    #[test]
    fn codex_changes_its_mode_between_turns() {
        let screen = |mode: &str, works: bool| format!("› Hi\n\n{}\n\n\n› Ask Codex to do anything\n\n  GPT-6.1 Sol default · /home/ana/notes\n  ← for agents · ? for shortcuts{mode}\n", if works { "• Working (3s • esc to interrupt)" } else { "• Hello." });
        let typed = Cell::new(0);
        let none = turn(Some("plan"), || Ok(screen("", true)), |_, _| { typed.set(1); Ok(()) });
        assert!(none.unwrap_err().to_string().contains("between two turns") && typed.get() == 0);
        // The first is dropped, the second is taken.
        let r = turn(Some("plan"), || Ok(screen(if typed.get() > 1 { "     Plan mode (shift+tab to cycle)" } else { "" }, false)), |_, _| { typed.set(typed.get() + 1); Ok(()) });
        assert_eq!((r.unwrap(), typed.get()), (Turned { mode: "plan", found: true }, 2));
    }

    #[test]
    fn claude_says_it_under_its_prompt() {
        for (line, mode) in [
            ("⏸ manual mode on", "manual"),
            ("⏵⏵ accept edits on (shift+tab to cycle) · esc to interrupt", "edits"),
            ("⏸ plan mode on", "plan"),
            ("⏵⏵ auto mode on (shift+tab to cycle) · ← 4 agents\n  ● main\n  ○ general-purpose  Waits", "auto"),
            ("my own status line\n  ⏵⏵ bypass permissions on", "bypass"),
            ("⏵⏵ don't ask on", "dontask"),
        ] {
            assert_eq!(read(&claude(line)), Some(mode), "{line}");
        }
        // Tips can stand in its place at the start: not known, though a key can go there.
        let tips = claude("• 14 new features · /changelog · ↓ to see all");
        assert_eq!((read(&tips), look(&tips).is_some()), (None, true));
        // Shift+Tab says yes to both of these (2.1.355).
        for f in ["plan-approve", "permission-write"] {
            assert_eq!(look(&std::fs::read_to_string(format!("{}/tests/fixtures/claude/{f}.txt", env!("CARGO_MANIFEST_DIR"))).unwrap()), None, "{f}");
        }
        // The question whether it may: no place for a key, whatever the chat above says.
        assert_eq!(look(&format!("  ⏵⏵ auto mode on\n{LINE}\n Bash command\n\n Do you want to proceed?\n ❯ 1. Yes\n   2. No\n\n esc to cancel")), None);
    }

    #[test]
    fn agy_says_it_in_its_line_in_marigolds_or_in_its_prompt() {
        for (prompt, line, mode) in [
            ("", "? for shortcuts                accept-edits · Orchestrator · Gemini Neon · high", Some("edits")),
            ("", "? for shortcuts                Orchestrator · Gemini Neon · high", Some("manual")),
            ("", "esc to cancel                  auto · Orchestrator", Some("auto")),
            ("", "  Press up to edit queued messages     plan · Orchestrator · Gemini Neon · high", Some("plan")),
            ("", "plan · Orchestrator (Neon) · 5h 6% · week 29%", Some("plan")),
            ("", "manual · Orchestrator (Neon)", Some("manual")),
            ("Plan mode: research & plan only (shift+tab t...", "one\ntwo", Some("plan")),
            ("", "Orchestrator (Neon) · 5h 6%", None),
            ("", "one  two · three", None),
        ] {
            assert_eq!(read(&agy(prompt, line)), mode, "{line}");
        }
        let fixture = |f: &str| std::fs::read_to_string(format!("{}/tests/fixtures/agy/{f}.txt", env!("CARGO_MANIFEST_DIR"))).unwrap();
        assert_eq!((read(&fixture("idle-with-list")), read(&fixture("working")), read(&fixture("queue"))), (Some("edits"), Some("manual"), Some("auto")));
        for f in ["ask", "ask-ticks", "ask-write", "permission", "model", "model-own-line", "panel-config", "login"] {
            assert_eq!(look(&fixture(f)), None, "{f}: no place for a key");
        }
    }

    #[test]
    fn marigolds_line_says_it_only_where_agy_does() {
        let v = |s| agy_word(&serde_json::from_str(s).unwrap());
        assert_eq!(v(r#"{"cycle_mode":"accept-edits","version":"1.6.2"}"#).as_deref(), Some("accept-edits"));
        assert_eq!(v(r#"{"version":"1.6.2"}"#).as_deref(), Some("manual"));
        assert_eq!((v(r#"{"version":"1.5.25"}"#), v("{}")), (None, None));
    }

    /// An agent that goes round `cycle`. `ask`: after this many keys a question stands there.
    fn go(cycle: &[&str], at: usize, to: Option<&str>, draw: impl Fn(&str) -> String, ask: usize) -> (Result<Turned>, usize) {
        let (at, n) = (Cell::new(at), RefCell::new(0));
        let screen = || if *n.borrow() >= ask { "Do you want to proceed?\n ❯ 1. Yes\n   2. No\n".to_string() } else { draw(cycle[at.get()]) };
        let r = turn(to, || Ok(screen()), |k, under| {
            assert_eq!(k, SHIFT_TAB);
            assert!(screen().contains(under));
            at.set((at.get() + 1) % cycle.len());
            *n.borrow_mut() += 1;
            Ok(())
        });
        (r, n.into_inner())
    }

    #[test]
    fn it_goes_on_until_the_screen_says_so_and_never_over_a_question() {
        let line = |m: &str| claude(match m { "manual" => "⏸ manual mode on", "edits" => "⏵⏵ accept edits on", "plan" => "⏸ plan mode on", "auto" => "⏵⏵ auto mode on", _ => "• 14 new features" });
        let is = |mode, found| Turned { mode, found };
        let all = ["manual", "edits", "plan", "auto"];
        let (r, n) = go(&all, 2, Some("manual"), line, 99);
        assert_eq!((r.unwrap(), n), (is("manual", true), 2));
        assert_eq!(go(&all, 1, Some("edits"), line, 99).1, 0, "there already");
        assert_eq!(go(&all, 3, None, line, 99).0.unwrap(), is("manual", true));
        // The sidebar's sessions have no plan mode: once round, and it is as it was.
        let (r, n) = go(&["manual", "edits", "auto"], 2, Some("plan"), line, 99);
        assert_eq!((r.unwrap(), n), (is("auto", false), 3));
        // Not known at the start, and not there: left where it asks.
        let tips = Cell::new(2); // looked at, and typed over
        let (r, _) = go(&["manual", "edits", "auto"], 0, Some("plan"), |m| if tips.replace(tips.get().max(1) - 1) > 0 { line("tips") } else { line(m) }, 99);
        assert_eq!(r.unwrap(), is("manual", false));
        let (r, n) = go(&all, 0, Some("auto"), line, 1);
        assert_eq!((r.is_err(), n), (true, 1), "no key once something is asked");
    }

    #[test]
    fn agy_with_a_line_of_the_persons_own() {
        let draw = |m: &str| agy(match m { "edits" => "Accept-edits mode: file edits auto-approved", "auto" => "Auto mode: edits", "plan" => "Plan mode: research", _ => "" }, "mine");
        let (r, n) = go(&["manual", "edits", "auto", "plan"], 2, Some("manual"), draw, 99);
        assert_eq!((r.unwrap(), n), (Turned { mode: "manual", found: true }, 2));
    }
}
