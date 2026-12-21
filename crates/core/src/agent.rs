//! Which agent a session runs. Marigold treats Claude Code and Antigravity CLI
//! (`agy`, Google's Gemini agent) as equals; anything else is a plain program.
//!
//! Nothing is stored: the agent is read from the session's program (`argv[0]`),
//! so sessions started before this existed, or by `marigold new -- agy`, show right.

/// The `from` of a hub message typed in Marigold's Ask dialog. It has a
/// space, so no session can ever be called that (see `proto::valid_name`).
pub const APP_WINDOW: &str = "Marigold window";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Agent {
    #[default]
    Claude,
    /// Antigravity CLI, `agy` (it replaced Gemini CLI for personal Google accounts).
    Gemini,
    /// Any other program (a shell, a script).
    Other,
}

impl Agent {
    /// The agents offered when starting a session.
    pub const CHOICES: [Agent; 2] = [Agent::Claude, Agent::Gemini];

    /// The agent of a session started with `argv` (empty = the keeper's default, Claude).
    pub fn of(argv: &[String]) -> Agent {
        let Some(first) = argv.first() else { return Agent::Claude };
        match first.rsplit(['/', '\\']).next().unwrap_or(first).trim_end_matches(".exe") {
            "claude" => Agent::Claude,
            "agy" => Agent::Gemini,
            _ => Agent::Other,
        }
    }

    /// The conversation a Gemini session was started to go on with (`agy --conversation <id>`, or its aliases). Its
    /// hooks say so too, but only after the first message.
    pub fn conversation(argv: &[String]) -> Option<&str> {
        (Agent::of(argv) == Agent::Gemini)
            .then(|| argv.windows(2).find(|w| matches!(w[0].as_str(), "--conversation" | "--resume" | "-r")).map(|w| w[1].as_str()))
            .flatten()
    }

    pub fn label(self) -> &'static str {
        match self {
            Agent::Claude => "Claude",
            Agent::Gemini => "Gemini",
            Agent::Other => "Program",
        }
    }

    /// The program to start. Claude: empty, so the keeper runs `claude --name
    /// <name>` and handles `resume` itself. Gemini: `agy` with a one-run
    /// status line (`--settings`, not saved; it records Google's real quota
    /// numbers, see `gemini_usage`), resuming with `--conversation <id>`.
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
        }
    }
}

/// The argv that restarts `argv` in its own conversation `id`; without an id,
/// the newest one in its folder. Other programs restart as they were.
pub fn restart_argv(argv: &[String], id: Option<&str>) -> Vec<String> {
    let by_id = match Agent::of(argv) {
        Agent::Claude => "--resume",
        Agent::Gemini => "--conversation",
        Agent::Other => return argv.to_vec(),
    };
    if argv.is_empty() {
        return Vec::new();
    }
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
