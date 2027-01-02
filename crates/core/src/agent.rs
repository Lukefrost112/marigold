//! Which agent a session runs. Marigold treats Claude Code, Antigravity CLI (`agy`, Google's
//! Gemini agent) and Codex (`codex`, OpenAI's, on a ChatGPT plan) as equals; anything else is a plain program.
//!
//! Nothing is stored: the agent is read from the session's program (`argv[0]`),
//! so sessions started before this existed, or by `marigold new -- agy`, show right.

/// The `from` of a hub message typed in Marigold's Ask dialog. It has a
/// space, so no session can ever be called that (see `proto::valid_name`).
pub const APP_WINDOW: &str = "Marigold window";

/// The same for work that is handed over there ([`crate::handover`]).
pub const HANDED: &str = "Marigold hand-over";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Agent {
    #[default]
    Claude,
    /// Antigravity CLI, `agy` (it replaced Gemini CLI for personal Google accounts).
    Gemini,
    /// Codex CLI, `codex`. Called by the name of the plan that it runs on, as the two others are.
    ChatGPT,
    /// Any other program (a shell, a script).
    Other,
}

impl Agent {
    /// The agents offered when starting a session.
    pub const CHOICES: [Agent; 3] = [Agent::Claude, Agent::Gemini, Agent::ChatGPT];

    /// The agent of a session started with `argv` (empty = the keeper's default, Claude).
    pub fn of(argv: &[String]) -> Agent {
        let Some(first) = argv.first() else { return Agent::Claude };
        match first.rsplit(['/', '\\']).next().unwrap_or(first).trim_end_matches(".exe") {
            "claude" => Agent::Claude,
            "agy" => Agent::Gemini,
            "codex" => Agent::ChatGPT,
            _ => Agent::Other,
        }
    }

    /// The conversation a Gemini or ChatGPT session was started to go on with (`agy --conversation <id>` or its aliases,
    /// `codex resume <id>`). Their hooks say so too, but only after the first message.
    pub fn conversation(argv: &[String]) -> Option<&str> {
        let after = |is: fn(&str) -> bool| argv.windows(2).find(|w| is(&w[0])).map(|w| w[1].as_str());
        match Agent::of(argv) {
            Agent::Gemini => after(|a| matches!(a, "--conversation" | "--resume" | "-r")),
            Agent::ChatGPT => after(|a| a == "resume").filter(|id| crate::codex::is_id(id)),
            Agent::Claude | Agent::Other => None,
        }
    }

    /// The one with this name, as it is written in files and sent by the page ("gemini").
    pub fn named(name: &str) -> Option<Agent> {
        Agent::CHOICES.into_iter().find(|a| a.label().eq_ignore_ascii_case(name))
    }

    pub fn label(self) -> &'static str {
        match self {
            Agent::Claude => "Claude",
            Agent::Gemini => "Gemini",
            Agent::ChatGPT => "ChatGPT",
            Agent::Other => "Program",
        }
    }

    /// The program to start. Claude: empty, so the keeper runs `claude --name
    /// <name>` and handles `resume` itself. Gemini: `agy` with a one-run
    /// status line (`--settings`, not saved; it records Google's real quota
    /// numbers, see `gemini_usage`), resuming with `--conversation <id>`.
    /// ChatGPT: `codex --no-daemon`, resuming with `resume <id>`. Without that
    /// flag all its sessions live in one program, whose hooks know only the
    /// first session's name.
    pub fn argv(self, resume: Option<&str>) -> Vec<String> {
        match self {
            Agent::Claude | Agent::Other => Vec::new(),
            Agent::Gemini => {
                let mut v = vec!["agy".to_string(), "--settings".to_string(), crate::gemini_usage::settings_arg()];
                if let Some(id) = resume {
                    v.extend(["--conversation".to_string(), id.to_string()]);
                }
                v
            }
            Agent::ChatGPT => {
                let mut v = vec!["codex".to_string()];
                if let Some(id) = resume {
                    v.extend(["resume".to_string(), id.to_string()]);
                }
                v.push("--no-daemon".into());
                v
            }
        }
    }
}

/// `codex [resume <id>] <flags>` with the conversation `id`, or the one it was started with. Without one it starts a new one: "the
/// last one" (`resume --last`) could be another session's.
fn restart_codex(argv: &[String], id: Option<&str>) -> Vec<String> {
    let id = id.or_else(|| Agent::conversation(argv)).map(str::to_string);
    let mut out = vec![argv[0].clone()];
    if let Some(id) = id {
        out.extend(["resume".into(), id]);
    }
    let mut rest = argv[1..].iter().peekable();
    while let Some(a) = rest.next() {
        if a == "resume" {
            rest.next_if(|v| !v.starts_with('-'));
        } else if a != "--last" {
            out.push(a.clone());
        }
    }
    out
}

/// The argv that restarts `argv` in its own conversation `id`; without an id,
/// the newest one in its folder. Other programs restart as they were.
pub fn restart_argv(argv: &[String], id: Option<&str>) -> Vec<String> {
    let by_id = match Agent::of(argv) {
        Agent::Claude => "--resume",
        Agent::Gemini => "--conversation",
        Agent::ChatGPT => return restart_codex(argv, id),
        Agent::Other => return argv.to_vec(),
    };
    if argv.is_empty() {
        return Vec::new();
    }
    let argv: Vec<String> = argv.iter().filter(|a| !crate::handover::gone(a)).cloned().collect();
    const WITH_ID: [&str; 4] = ["--resume", "-r", "--conversation", "--session-id"];
    let mut out = Vec::new();
    let mut had_id = None;
    let mut rest = argv.iter().peekable();
    while let Some(a) = rest.next() {
        if a == "--continue" || a == "-c" {
            continue;
        }
        if WITH_ID.contains(&a.as_str()) {
            had_id = rest.next_if(|v| !v.starts_with('-')).cloned().or(had_id);
            continue;
        }
        if let Some((flag, v)) = a.split_once('=')
            && WITH_ID.contains(&flag)
        {
            had_id = Some(v.to_string());
            continue;
        }
        out.push(a.clone());
    }
    match id.map(str::to_string).or(had_id) {
        Some(id) => out.extend([by_id.to_string(), id]),
        None => out.push("--continue".into()),
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn v(a: &[&str]) -> Vec<String> {
        a.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn codex_is_started_alone_and_goes_on_by_its_id() {
        let v = |a: &[&str]| a.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        let (one, two) = ("01a2d612-fd59-7171-b25a-e1950fe6630f", "01a2d612-fd59-7171-b25a-000000000002");
        assert_eq!(Agent::ChatGPT.argv(Some(one)), v(&["codex", "resume", one, "--no-daemon"]));
        assert_eq!(Agent::conversation(&Agent::ChatGPT.argv(Some(one))), Some(one));
        assert_eq!(Agent::conversation(&v(&["codex", "resume", "--last"])), None);
        assert_eq!(restart_argv(&v(&["codex", "--no-daemon", "-m", "gpt-6.1-sol"]), Some(two)), v(&["codex", "resume", two, "--no-daemon", "-m", "gpt-6.1-sol"]));
        assert_eq!(restart_argv(&v(&["codex", "resume", one, "--no-daemon"]), Some(two)), v(&["codex", "resume", two, "--no-daemon"]), "after /clear it has another one");
        assert_eq!(restart_argv(&v(&["codex", "resume", one, "--no-daemon"]), None), v(&["codex", "resume", one, "--no-daemon"]));
        assert_eq!(restart_argv(&v(&["codex", "resume", "--last", "--no-daemon"]), None), v(&["codex", "--no-daemon"]), "the last one could be somebody else's");
        assert_eq!((Agent::named("chatgpt"), Agent::named("ChatGPT"), Agent::named("program")), (Some(Agent::ChatGPT), Some(Agent::ChatGPT), None));
    }

    #[test]
    fn a_resumed_gemini_session_knows_its_conversation() {
        assert_eq!(Agent::conversation(&v(&["agy", "--settings", "{}", "--conversation", "g1"])), Some("g1"));
        assert_eq!(Agent::conversation(&v(&["/home/a/.local/bin/agy", "-r", "g2"])), Some("g2"));
        assert_eq!(Agent::conversation(&v(&["agy", "--settings", "{}"])), None);
        assert_eq!(Agent::conversation(&v(&["claude", "--resume", "a1"])), None, "Claude's comes from its hooks");
    }

    #[test]
    fn a_restart_goes_back_to_its_own_conversation() {
        let claude = v(&["claude", "--name", "notes"]);
        assert_eq!(restart_argv(&claude, Some("a1")), v(&["claude", "--name", "notes", "--resume", "a1"]));
        assert_eq!(restart_argv(&claude, None), v(&["claude", "--name", "notes", "--continue"]));
        // The id it has now wins over the one it was started with (after /clear).
        assert_eq!(restart_argv(&v(&["claude", "--resume", "old", "--name", "n"]), Some("new")), v(&["claude", "--name", "n", "--resume", "new"]));
        assert_eq!(restart_argv(&v(&["claude", "--resume=old"]), None), v(&["claude", "--resume", "old"]));
        assert_eq!(restart_argv(&v(&["claude", "-c"]), None), v(&["claude", "--continue"]));
        let agy = v(&["/home/a/.local/bin/agy", "--settings", "{}"]);
        assert_eq!(restart_argv(&agy, Some("g1")), v(&["/home/a/.local/bin/agy", "--settings", "{}", "--conversation", "g1"]));
        assert_eq!(restart_argv(&agy, None), v(&["/home/a/.local/bin/agy", "--settings", "{}", "--continue"]));
        let shell = v(&["bash", "-c", "ls"]);
        assert_eq!(restart_argv(&shell, Some("x")), shell, "a plain program restarts as it was");
    }

    #[test]
    fn the_agent_comes_from_the_program() {
        assert_eq!(Agent::of(&[]), Agent::Claude, "the keeper's default");
        assert_eq!(Agent::of(&v(&["claude", "--name", "x"])), Agent::Claude);
        assert_eq!(Agent::of(&v(&["/home/a/.local/bin/agy"])), Agent::Gemini);
        assert_eq!(Agent::of(&v(&["bash"])), Agent::Other);
    }

    #[test]
    fn starting_and_resuming() {
        assert!(Agent::Claude.argv(Some("abc")).is_empty(), "Claude resumes through the keeper");
        let s = crate::gemini_usage::settings_arg();
        assert_eq!(Agent::Gemini.argv(None), v(&["agy", "--settings", &s]));
        assert_eq!(Agent::Gemini.argv(Some("c1")), v(&["agy", "--settings", &s, "--conversation", "c1"]));
        for a in Agent::CHOICES {
            assert_eq!(Agent::of(&a.argv(None)), a, "round trip");
        }
    }
}
