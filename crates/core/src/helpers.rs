//! Talking to one subagent of a session, and stopping one, through Claude Code's own screens (2.1.353).
//!
//! `/tasks` opens at once, also while Claude works. It lists what runs in the background; "f" brings the chosen subagent
//! to the front: the prompt then says "Message @general-purpose…" and carries its description in the line above.
//! **There, Esc stops the subagent.** So the way back to the session is the list under the prompt: down, "main", Enter.
//! With one thing running, `/tasks` opens its page instead of the list; its keys are the same.
//!
//! Nothing is pressed without seeing first what it would act on: every key goes with a piece of the screen that has to
//! be there still.
use crate::chat::{Menu, close_menu, menu, prompt_box};
use anyhow::{Result, bail};
use std::time::{Duration, Instant};

/// A session as this module sees it.
pub trait Screen {
    fn read(&mut self) -> Result<String>;
    /// Keys, only while `on` is on the screen.
    fn press(&mut self, keys: &str, on: &str) -> Result<()>;
    /// A message with Enter. `on` as above; None: to the session itself, refused while anything is in the way there.
    fn send(&mut self, text: &str, on: Option<&str>) -> Result<()>;
}

/// A session of the keeper, by its name.
pub struct Live<'a>(pub &'a str);
impl Live<'_> {
    fn input(&self, text: &str, enter: bool, on: Option<&str>) -> Result<()> {
        crate::client::request(&crate::proto::Request::Input { name: self.0.into(), text: text.into(), enter, expect: on.map(Into::into) }).map(drop)
    }
}
impl Screen for Live<'_> {
    fn read(&mut self) -> Result<String> {
        crate::chat::live_screen(self.0)
    }
    fn press(&mut self, keys: &str, on: &str) -> Result<()> {
        self.input(keys, false, Some(on))
    }
    fn send(&mut self, text: &str, on: Option<&str>) -> Result<()> {
        if on.is_none() && let Some(why) = crate::chat::in_the_way(self.0, &self.read()?) {
            bail!("{why}");
        }
        self.input(text, true, on)
    }
}

/// In the prompt while a subagent is in front.
const FRONT: &str = "Message @";
const STEP: Duration = Duration::from_millis(40);

fn wait<T>(s: &mut impl Screen, ms: u64, mut f: impl FnMut(&str) -> Option<T>) -> Result<Option<T>> {
    let end = Instant::now() + Duration::from_millis(ms);
    loop {
        if let Some(x) = f(&s.read()?) {
            return Ok(Some(x));
        }
        if Instant::now() > end {
            return Ok(None);
        }
        std::thread::sleep(STEP);
    }
}

/// The same thing, also when the screen had to cut its name.
fn same(shown: &str, name: &str) -> bool {
    let plain = |t: &str| t.split_whitespace().collect::<Vec<_>>().join(" ");
    let (a, b) = (plain(shown), plain(name));
    a == b || a.strip_suffix('…').is_some_and(|start| !start.is_empty() && b.starts_with(start.trim_end()))
}

/// A row of the `/tasks` list: its name, and whether the pointer is on it. The whole line is what a key is pressed on.
fn row(line: &str) -> Option<(&str, bool)> {
    let (rest, on) = match line.trim_start().strip_prefix('❯') {
        Some(r) => (r, true),
        None => (line, false),
    };
    let rest = rest.trim_start();
    let name = rest.strip_prefix(['●', '◯', '○', '✻', '✔', '✗'])?.trim_start();
    Some((name.split("  ").next().unwrap_or("").trim(), on))
}

/// Where the keys go now.
enum At {
    /// The one that was asked for is chosen; keys go with this piece of the screen.
    It(String),
    /// Something else is.
    Other(String),
}
fn at(m: &Menu, name: &str) -> Result<At> {
    let lines: Vec<&str> = m.text.lines().collect();
    if m.hint.starts_with('←') {
        // The page of one. It stays after it has ended, without its "x" ("✘ Stopped", 2.1.358).
        if !m.hint.contains("x to stop") {
            bail!("it isn't running any more");
        }
        let title = lines.iter().map(|l| l.trim()).find(|l| !l.is_empty()).unwrap_or("");
        return Ok(if same(title, name) { At::It(m.hint.clone()) } else { bail!("it isn't running any more") });
    }
    let rows: Vec<(&str, (&str, bool))> = lines.iter().filter_map(|l| Some((*l, row(l)?))).collect();
    if rows.iter().filter(|(_, (n, _))| same(n, name)).count() > 1 {
        bail!("two of them have the name \"{name}\", so it isn't sure which one it would be");
    }
    let pointed = lines.iter().find(|l| l.trim_start().starts_with('❯')).unwrap_or(&"").trim().to_string();
    Ok(if rows.iter().any(|(_, (n, on))| *on && same(n, name)) { At::It(pointed) } else { At::Other(pointed) })
}

/// Open the list and go to `name`. What a key for it goes with.
fn find(s: &mut impl Screen, name: &str) -> Result<String> {
    to_session(s)?;
    s.send("/tasks", None)?;
    let Some(mut now) = wait(s, 4000, menu)? else { bail!("nothing runs in the background any more") };
    let first = now.text.clone();
    for _ in 0..80 {
        match at(&now, name)? {
            At::It(on) => return Ok(on),
            At::Other(on) => {
                s.press("\x1b[B", &on)?;
                let Some(next) = wait(s, 1200, |t| menu(t).filter(|m| m.text != now.text))? else { break };
                now = next;
                if now.text == first {
                    break; // once round
                }
            }
        }
    }
    bail!("it isn't running any more")
}

/// The subagent that is in front, by its description. None: the session itself.
pub fn in_front(screen: &str) -> Option<String> {
    let lines: Vec<&str> = screen.lines().collect();
    let top = prompt_box(&lines)?;
    // With text in the prompt only the list below it tells: there the session's own dot is hollow.
    let asks = lines.get(top + 1)?.trim_start().strip_prefix('❯').is_some_and(|l| l.trim_start().starts_with(FRONT));
    let away = lines[top + 2..].iter().any(|l| l.trim().trim_start_matches('❯').split_whitespace().eq(["◯", "main"]));
    (asks || away).then(|| lines[top].trim_matches(|c: char| c == '─' || c.is_whitespace()).to_string())
}

/// The session in front again, if a subagent is: before a message or a stop that is meant for the session. Never with Esc: that stops the subagent.
pub fn to_session(s: &mut impl Screen) -> Result<()> {
    let pointed = |t: &str| {
        let lines: Vec<&str> = t.lines().collect();
        let below = prompt_box(&lines)? + 2;
        lines[below..].iter().find(|l| l.trim_start().starts_with('❯') && row(l).is_some()).map(|l| l.trim().to_string())
    };
    for _ in 0..40 {
        let now = s.read()?;
        if in_front(&now).is_none() {
            return Ok(());
        }
        match pointed(&now) {
            None => s.press("\x1b[B", FRONT)?,
            Some(l) if row(&l).is_some_and(|(n, _)| n == "main") => s.press("\r", &l)?,
            Some(l) => s.press("\x1b[A", &l)?,
        }
        wait(s, 1000, |t| (in_front(t).is_none() || pointed(t) != pointed(&now)).then_some(()))?;
    }
    bail!("the terminal is still showing the subagent. Open Claude's screen, press the down arrow, choose main and press Enter")
}

/// Bring the terminal back to its prompt after something went wrong on the way.
fn tidy(s: &mut impl Screen) {
    if s.read().is_ok_and(|t| in_front(&t).is_some()) {
        let _ = to_session(s);
    } else if s.read().is_ok_and(|t| menu(&t).is_some()) {
        let cell = std::cell::RefCell::new(s);
        let _ = close_menu(|| cell.borrow_mut().read(), |k, on| cell.borrow_mut().press(k, on));
    }
}

/// Send `text` to the running subagent described as `name`. It reads it at its next step.
pub fn say(s: &mut impl Screen, name: &str, text: &str) -> Result<()> {
    let sent = (|| {
        let on = find(s, name)?;
        s.press("f", &on)?;
        if wait(s, 3000, |t| in_front(t).filter(|n| same(n, name)))?.is_none() {
            bail!("it did not come to the front");
        }
        s.send(text, Some(FRONT))?;
        // It stands in the prompt for a moment before it is taken.
        wait(s, 3000, |t| t.contains(FRONT).then_some(()))?;
        Ok(())
    })();
    if sent.is_err() {
        tidy(s);
        return sent;
    }
    // It has the message: said to have failed, it would be sent twice. The next one is refused while a helper is in front.
    if to_session(s).is_err() {
        tidy(s);
    }
    Ok(())
}

/// Stop one thing that runs in the background: a subagent, a workflow (their names), or a command (its text).
pub fn stop(s: &mut impl Screen, name: &str) -> Result<()> {
    let done = (|| {
        let on = find(s, name)?;
        s.press("x", &on)?;
        let still = |t: &str| menu(t).is_some_and(|m| matches!(at(&m, name), Ok(At::It(_))));
        if wait(s, 3000, |t| (!still(t)).then_some(()))?.is_none() {
            bail!("it did not stop");
        }
        Ok(())
    })();
    tidy(s);
    done
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Claude Code's list and views, as captured from 2.1.353, played by a small machine.
    #[derive(Default)]
    struct Fake {
        rows: Vec<&'static str>,
        /// None: the prompt. Some(i): the list, with the pointer there.
        list: Option<usize>,
        front: Option<usize>,
        below: Option<usize>,
        got: Vec<(String, String)>,
        stopped: Vec<String>,
        /// The tasks end while the list is open.
        gone: bool,
    }
    const EDGE: &str = "▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔";
    impl Screen for Fake {
        fn read(&mut self) -> Result<String> {
            let line = "─".repeat(70);
            if let Some(at) = self.list {
                if self.rows.len() == 1 {
                    return Ok(format!("● OK\n{EDGE}\n  {}\n  general-purpose · 4s · 1 tool\n\n  Prompt\n  Run it\n\n  ← to go back · x to stop · f to foreground · enter/space to close · esc to close\n", self.rows[0]));
                }
                let rows: String = self.rows.iter().enumerate().map(|(i, r)| format!("  {} ● {r}   running · Haiku 5.5\n", if i == at { "❯" } else { " " })).collect();
                return Ok(format!("● OK\n{EDGE}\n  Background\n  {} background tasks\n\n    Background agents\n{rows}\n      Earlier in this session (0)\n\n  ↑/↓ to navigate · x to stop · f to foreground · enter to view · esc to close\n", self.rows.len()));
            }
            let (label, ask) = self.front.map_or(("marigold", ""), |i| (self.rows[i], "Message @general-purpose…"));
            let rows: String = std::iter::once("main").chain(self.rows.iter().map(|_| "general-purpose  Running it   30s")).enumerate().map(|(i, r)| format!("{} {} {r}\n", if self.below == Some(i) { "❯" } else { " " }, if self.front.map_or(0, |f| f + 1) == i { "●" } else { "◯" })).collect();
            Ok(format!("● OK\n\n{line} {label} ─\n❯ {ask}\n{line}\n  ⏵⏵ auto mode on · esc to stop · ↓ to manage\n{rows}"))
        }
        fn press(&mut self, keys: &str, on: &str) -> Result<()> {
            assert!(self.read()?.contains(on), "pressed {keys:?} on what isn't there: {on}");
            match (keys, self.list, self.front) {
                ("\x1b[B", Some(i), _) => self.list = Some((i + 1) % self.rows.len()),
                ("f", Some(i), _) => (self.list, self.front) = (None, Some(i)),
                ("x", Some(i), _) => {
                    let r = self.rows.remove(i);
                    self.stopped.push(r.into());
                    self.list = (!self.rows.is_empty()).then_some(0);
                }
                ("\x1b", Some(_), _) => self.list = None,
                ("\x1b", None, Some(i)) => panic!("Esc stops {}", self.rows[i]),
                ("\x1b[B", None, Some(_)) => self.below = Some(self.below.map_or(1, |b| b + 1)),
                ("\x1b[A", None, Some(_)) => self.below = self.below.map(|b| b - 1),
                ("\r", None, Some(_)) => {
                    assert_eq!(self.below, Some(0));
                    (self.front, self.below) = (None, None);
                }
                k => panic!("unexpected key {k:?}"),
            }
            Ok(())
        }
        fn send(&mut self, text: &str, on: Option<&str>) -> Result<()> {
            assert!(self.list.is_none() && self.front.is_some() == on.is_some());
            if text == "/tasks" {
                if self.gone {
                    self.rows.clear();
                }
                self.list = (!self.rows.is_empty()).then_some(0);
            } else {
                let to = self.front.map_or("the session", |i| self.rows[i]).to_string();
                self.got.push((to, text.into()));
            }
            Ok(())
        }
    }
    #[test]
    fn a_subagent_is_in_front_also_with_text_in_its_prompt() {
        let line = "─".repeat(50);
        let screen = |ask: &str, main: &str| format!("● OK\n{line} Waits a while ─\n❯ {ask}\n{line}\n  auto mode on\n  {main} main\n  ● general-purpose  Waits\n");
        assert_eq!(in_front(&screen("Message @general-purpose…", "◯")).as_deref(), Some("Waits a while"));
        assert_eq!(in_front(&screen("What is it?", "◯")).as_deref(), Some("Waits a while"));
        assert_eq!(in_front(&screen("What is it?", "●")), None);
    }

    fn at_rest(f: &mut Fake) -> bool {
        f.list.is_none() && f.front.is_none() && f.below.is_none()
    }

    #[test]
    fn a_message_goes_to_the_one_that_was_meant_and_the_terminal_is_as_before() {
        let mut f = Fake { rows: vec!["Counts slowly", "Waits a while", "Reads the plo…"], ..Default::default() };
        say(&mut f, "Reads the plot code and the notes", "hurry").unwrap();
        say(&mut f, "Counts slowly", "stop at ten\nplease").unwrap();
        assert_eq!(f.got, [("Reads the plo…".to_string(), "hurry".to_string()), ("Counts slowly".to_string(), "stop at ten\nplease".to_string())]);
        assert!(at_rest(&mut f));
        // One alone: its page opens instead of the list.
        let mut f = Fake { rows: vec!["Counts slowly"], ..Default::default() };
        say(&mut f, "Counts slowly", "hello").unwrap();
        assert_eq!(f.got.len(), 1);
        assert!(at_rest(&mut f));
    }

    #[test]
    fn nothing_is_sent_when_it_is_not_sure_who_gets_it() {
        for (rows, name) in [(vec!["Counts slowly", "Counts slowly"], "Counts slowly"), (vec!["Counts slowly", "Waits"], "Reads"), (vec!["Waits"], "Reads")] {
            let mut f = Fake { rows, ..Default::default() };
            assert!(say(&mut f, name, "hello").is_err());
            assert!(stop(&mut f, name).is_err());
            assert!(f.got.is_empty() && f.stopped.is_empty() && at_rest(&mut f), "{name}");
        }
        let mut f = Fake { rows: vec!["Waits"], gone: true, ..Default::default() };
        assert!(format!("{:#}", say(&mut f, "Waits", "hello").unwrap_err()).contains("any more"));
        assert!(f.got.is_empty());
    }

    #[test]
    fn one_is_stopped_and_the_others_run_on() {
        let mut f = Fake { rows: vec!["sleep 90", "Counts slowly", "try-out"], ..Default::default() };
        stop(&mut f, "Counts slowly").unwrap();
        assert_eq!((f.stopped.clone(), f.rows.len()), (vec!["Counts slowly".to_string()], 2));
        assert!(at_rest(&mut f));
        let mut f = Fake { rows: vec!["sleep 90"], ..Default::default() };
        stop(&mut f, "sleep 90").unwrap();
        assert!(at_rest(&mut f));
    }

    /// 2.1.358: with one thing running its page stands above the prompt, and it stays there when that has ended.
    #[test]
    fn the_page_of_one_above_the_prompt() {
        let page = include_str!("../tests/fixtures/claude/one-subagent-2.1.358.txt");
        assert!(matches!(at(&menu(page).unwrap(), "Run sleep 50 and report"), Ok(At::It(_))));
        let ended = page.replace("  general-purpose · 24s", "  ✘ Stopped · general-purpose · 24s").replace(" · x to stop", "");
        assert!(at(&menu(&ended).unwrap(), "Run sleep 50 and report").is_err());
    }
}
