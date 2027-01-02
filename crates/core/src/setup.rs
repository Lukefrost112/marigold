//! `marigold setup`: Claude Code reports to Marigold through its hooks (`~/.claude/settings.json`, or
//! `$CLAUDE_CONFIG_DIR`), and Antigravity's `agy` (Gemini) through one entry of its own in
//! `~/.gemini/config/hooks.json`. Only an agent that is here (or whose file is) gets them. They are added
//! next to what is there, with a copy of the file first, and `marigold setup --remove` takes out exactly
//! these. `marigold where` says what is on this machine.

use anyhow::{Context, Result, bail};
use serde::Serialize;
use serde_json::{Map, Value, json};
use std::path::{Path, PathBuf};

/// What Claude Code tells: enough to know what a session does, whom it waits for and what still runs.
pub const EVENTS: [&str; 14] = [
    "SessionStart", "SessionEnd", "UserPromptSubmit", "PreToolUse", "PostToolUse", "PostToolUseFailure", "PermissionRequest",
    "Notification", "SubagentStart", "SubagentStop", "PreCompact", "PostCompact", "Stop", "StopFailure",
];

#[derive(Debug, Clone, Serialize)]
pub struct Here {
    pub distro: String,
    pub home: String,
    pub runtime: String,
    pub version: &'static str,
    /// Where `claude` and `agy` are; null: not installed.
    pub claude: Option<PathBuf>,
    pub agy: Option<PathBuf>,
    /// Claude Code's own first start is done (its look, and signing in).
    pub signed_in: bool,
    /// Claude Code reports to Marigold.
    pub hooks: bool,
    /// agy (Gemini) reports to Marigold.
    pub agy_hooks: bool,
    /// Codex (ChatGPT): where it is, whether somebody signed in to it, whether it reports to Marigold, and whether its person has
    /// allowed that in Codex itself. Until then it doesn't run the hooks.
    pub codex: Option<PathBuf>,
    pub codex_signed_in: bool,
    pub codex_hooks: bool,
    pub codex_trusted: bool,
    /// Something to write down what you say (Whisper).
    pub voice: bool,
}

pub fn here() -> Here {
    let find = |name| crate::paths::find_program_as_you(name).map(|p| p.0);
    let home = crate::paths::linux_home();
    Here {
        distro: std::env::var("WSL_DISTRO_NAME").unwrap_or_default(),
        runtime: crate::paths::runtime_dir().display().to_string(),
        version: env!("CARGO_PKG_VERSION"),
        claude: find("claude"),
        agy: find("agy"),
        signed_in: signed_in(&home),
        hooks: read(&settings_path()).is_ok_and(|s| reports(&s)),
        agy_hooks: read(&agy_hooks_path()).is_ok_and(|s| agy_reports(&s)),
        codex: find("codex"),
        codex_signed_in: crate::codex::signed_in(),
        codex_hooks: read(&codex_hooks_path()).is_ok_and(|s| CODEX_NEEDS.iter().all(|e| has(&s, e))),
        codex_trusted: codex_trusted(),
        voice: crate::paths::find_program("whisper-server").is_some(),
        home,
    }
}

fn signed_in(home: &str) -> bool {
    // With CLAUDE_CONFIG_DIR it is in there, else beside ~/.claude.
    let file = std::env::var_os("CLAUDE_CONFIG_DIR").map(PathBuf::from).unwrap_or_else(|| home.into()).join(".claude.json");
    read(&file).is_ok_and(|c| c.get("hasCompletedOnboarding") == Some(&Value::Bool(true)))
}

pub fn settings_path() -> PathBuf {
    if let Some(p) = std::env::var_os("MARIGOLD_CLAUDE_SETTINGS") {
        return p.into();
    }
    std::env::var_os("CLAUDE_CONFIG_DIR").map(PathBuf::from).unwrap_or_else(|| crate::paths::home().join(".claude")).join("settings.json")
}

/// agy's hooks: `~/.gemini/config/hooks.json`.
pub fn agy_hooks_path() -> PathBuf {
    if let Some(p) = std::env::var_os("MARIGOLD_AGY_HOOKS") {
        return p.into();
    }
    crate::paths::home().join(".gemini/config/hooks.json")
}

/// Codex's hooks: `hooks.json` in its folder.
pub fn codex_hooks_path() -> PathBuf {
    std::env::var_os("MARIGOLD_CODEX_HOOKS").map(PathBuf::from).unwrap_or_else(|| crate::codex::home().join("hooks.json"))
}

const CODEX_EVENTS: [&str; 12] = ["SessionStart", "UserPromptSubmit", "PreToolUse", "PermissionRequest", "PostToolUse", "Stop", "Interrupt", "SubagentStart", "SubagentStop", "PreCompact", "PostCompact", "SessionEnd"];
const CODEX_NEEDS: [&str; 3] = ["UserPromptSubmit", "PermissionRequest", "Stop"];

/// Codex runs a hook only after its person has looked at it there, and writes that down by its place in the file:
/// `[hooks.state."/…/hooks.json:user_prompt_submit:0:0"]`. Marigold only reads that. It never says yes for them.
pub fn codex_trusted() -> bool {
    let path = codex_hooks_path();
    let config = std::fs::read_to_string(crate::codex::home().join("config.toml")).unwrap_or_default();
    read(&path).is_ok_and(|hooks| trusted_in(&config, &path.to_string_lossy(), &hooks))
}

fn trusted_in(config: &str, path: &str, hooks: &Map<String, Value>) -> bool {
    CODEX_NEEDS.iter().all(|event| {
        let groups = hooks.get("hooks").and_then(|h| h.get(event)).and_then(Value::as_array);
        let at = groups.and_then(|g| g.iter().enumerate().find_map(|(i, g)| Some((i, g.get("hooks")?.as_array()?.iter().position(ours)?))));
        // UserPromptSubmit → user_prompt_submit
        let name: String = event.char_indices().map(|(i, c)| if c.is_uppercase() && i > 0 { format!("_{}", c.to_lowercase()) } else { c.to_lowercase().to_string() }).collect();
        at.is_some_and(|(g, h)| config.split_once(&format!("[hooks.state.\"{path}:{name}:{g}:{h}\"]")).is_some_and(|(_, rest)| rest.split("\n[").next().unwrap_or("").contains("trusted_hash")))
    })
}

/// Marigold's one entry in agy's hooks: what is said, never a permission (so no PreToolUse, see `live::from_antigravity`).
const AGY_ENTRY: &str = "marigold-status";

fn agy_entry(command: &str) -> Value {
    let hook = json!({ "type": "command", "command": command, "timeout": 5 });
    json!({
        "SessionStart": [hook],
        "PreInvocation": [hook],
        "PostToolUse": [{ "matcher": "*", "hooks": [hook] }],
        "Stop": [hook],
    })
}

/// agy says enough to show who works and who is done.
pub fn agy_reports(hooks: &Map<String, Value>) -> bool {
    hooks.get(AGY_ENTRY).and_then(Value::as_object).is_some_and(|e| ["PreInvocation", "Stop"].iter().all(|k| e.contains_key(*k)))
}

/// Ours in, by the name of today. false: it was there already.
pub fn agy_add(hooks: &mut Map<String, Value>, command: &str) -> bool {
    let entry = agy_entry(command);
    if hooks.get(AGY_ENTRY) == Some(&entry) {
        return false;
    }
    hooks.insert(AGY_ENTRY.into(), entry);
    true
}

pub fn agy_remove(hooks: &mut Map<String, Value>) -> bool {
    hooks.shift_remove(AGY_ENTRY).is_some()
}

fn read(path: &Path) -> Result<Map<String, Value>> {
    match std::fs::read_to_string(path) {
        Ok(t) if t.trim().is_empty() => Ok(Map::new()),
        Ok(t) => match serde_json::from_str(&t) {
            Ok(Value::Object(m)) => Ok(m),
            Ok(_) => bail!("{} is not a list of settings, so nothing was changed", path.display()),
            Err(e) => bail!("{} can't be read as JSON ({e}), so nothing was changed", path.display()),
        },
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Map::new()),
        Err(e) => Err(e).with_context(|| format!("reading {}", path.display())),
    }
}

/// One of ours, also by the program's first name.
fn ours(hook: &Value) -> bool {
    let name = program_of(hook);
    name == "marigold" || crate::before::is_us(name)
}

/// The program of a hook that says `<program> hook`, without its folder; else nothing.
fn program_of(hook: &Value) -> &str {
    let command = hook.get("command").and_then(Value::as_str).unwrap_or("");
    let (program, rest) = match command.trim_start().strip_prefix('"').and_then(|c| c.split_once('"')) {
        Some(quoted) => quoted,
        None => command.trim_start().split_once(' ').unwrap_or((command, "")),
    };
    let name = program.rsplit('/').next().unwrap_or("");
    if rest.split_whitespace().next() == Some("hook") { name } else { "" }
}

fn has(settings: &Map<String, Value>, event: &str) -> bool {
    let groups = settings.get("hooks").and_then(|h| h.get(event)).and_then(Value::as_array);
    groups.is_some_and(|g| g.iter().filter_map(|g| g.get("hooks")?.as_array()).flatten().any(ours))
}

/// Enough of them to say who needs you.
pub fn reports(settings: &Map<String, Value>) -> bool {
    ["UserPromptSubmit", "Notification", "Stop"].iter().all(|e| has(settings, e))
}

/// Add what is missing, and call ours by the name of today. `Err`: the file holds something else where the hooks belong.
pub fn add(settings: &mut Map<String, Value>, command: &str) -> Result<usize> {
    add_for(settings, command, &EVENTS)
}

/// Always behind what is there: Codex knows a hook it may run by its place, so one put before somebody's own would take its leave away.
fn add_for(settings: &mut Map<String, Value>, command: &str, events: &[&str]) -> Result<usize> {
    let mut added = 0;
    let groups = settings.get_mut("hooks").and_then(Value::as_object_mut).into_iter().flat_map(|h| h.values_mut()).filter_map(Value::as_array_mut).flatten();
    for hook in groups.filter_map(|g| g.get_mut("hooks")?.as_array_mut()).flatten() {
        if crate::before::is_us(program_of(hook)) {
            hook["command"] = json!(command);
            added += 1;
        }
    }
    for &event in events {
        if has(settings, event) {
            continue;
        }
        let hooks = settings.entry("hooks").or_insert_with(|| json!({})).as_object_mut().context("\"hooks\" in the settings is not what Claude Code expects, so nothing was changed")?;
        let groups = hooks.entry(event).or_insert_with(|| json!([])).as_array_mut().with_context(|| format!("\"{event}\" in the settings is not what Claude Code expects, so nothing was changed"))?;
        groups.push(json!({ "hooks": [{ "type": "command", "command": command, "timeout": 2 }] }));
        added += 1;
    }
    Ok(added)
}

/// Take ours out, and what is empty because of that.
pub fn remove(settings: &mut Map<String, Value>) -> usize {
    let mut gone = 0;
    let Some(hooks) = settings.get_mut("hooks").and_then(Value::as_object_mut) else { return 0 };
    for groups in hooks.values_mut().filter_map(Value::as_array_mut) {
        groups.retain_mut(|g| {
            let Some(list) = g.get_mut("hooks").and_then(Value::as_array_mut) else { return true };
            let before = list.len();
            list.retain(|h| !ours(h));
            gone += before - list.len();
            before == list.len() || !list.is_empty()
        });
    }
    if gone > 0 {
        hooks.retain(|_, g| g.as_array().is_none_or(|g| !g.is_empty()));
        if hooks.is_empty() {
            settings.remove("hooks");
        }
    }
    gone
}

/// Is anything of ours in there?
fn touched(settings: &Map<String, Value>) -> bool {
    let mut s = settings.clone();
    remove(&mut s) > 0 || remove_statusline(&mut s)
}

/// Replace the file in one step, with a copy beside it of how it was without Marigold. Later changes leave that copy alone.
fn write(path: &Path, before: &Map<String, Value>, settings: Map<String, Value>, ours_before: bool) -> Result<()> {
    // A link (dotfiles kept elsewhere) stays a link.
    let path = &std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    let dir = path.parent().context("no folder for the settings")?;
    std::fs::create_dir_all(dir)?;
    let tmp = path.with_extension(format!("json.marigold-{}", std::process::id()));
    std::fs::write(&tmp, serde_json::to_string_pretty(&Value::Object(settings))? + "\n")?;
    if let Ok(m) = std::fs::metadata(path) {
        std::fs::set_permissions(&tmp, m.permissions())?;
    }
    // The agent writes this file too.
    if read(path)? != *before {
        std::fs::remove_file(&tmp)?;
        bail!("{} changed at the same moment, so nothing was written; run it again", path.display());
    }
    let copy = path.with_extension("json.before-marigold");
    if path.exists() && (!copy.exists() || !ours_before) {
        std::fs::copy(path, copy).context("copying the settings first")?;
    }
    std::fs::rename(&tmp, path).context("replacing the settings")
}

/// One word for a shell, whatever is in it.
fn quoted(s: &str) -> String {
    format!("'{}'", s.replace('\'', r"'\''"))
}

/// Between Claude Code and your own status line, if you have one: `marigold statusline --then 'your command'`.
fn add_statusline(settings: &mut Map<String, Value>, exe: &str) -> bool {
    let old = settings.get("statusLine").and_then(|l| l.get("command")).and_then(Value::as_str).map(str::to_string);
    if old.as_deref().is_some_and(|c| c.contains("marigold") && c.contains(" statusline")) {
        return false;
    }
    let mut line = settings.get("statusLine").and_then(Value::as_object).cloned().unwrap_or_default();
    line.insert("type".into(), json!("command"));
    line.insert("command".into(), json!(match old {
        Some(c) => format!("{exe} statusline --then {}", quoted(&c)),
        None => format!("{exe} statusline"),
    }));
    settings.insert("statusLine".into(), Value::Object(line));
    true
}

fn remove_statusline(settings: &mut Map<String, Value>) -> bool {
    let Some(c) = settings.get("statusLine").and_then(|l| l.get("command")).and_then(Value::as_str) else { return false };
    if !(c.contains("marigold") && c.contains(" statusline")) {
        return false;
    }
    match c.split_once(" --then ").and_then(|(_, q)| q.strip_prefix('\'')?.strip_suffix('\'')) {
        Some(q) => {
            let own = q.replace(r"'\''", "'");
            settings["statusLine"]["command"] = json!(own);
        }
        None => drop(settings.shift_remove("statusLine")),
    }
    true
}

/// `marigold statusline`: note how much of the week is used, then say what your own status line says, or the model.
pub fn statusline(args: &[String]) {
    use std::io::{Read, Write};
    let mut said = String::new();
    let _ = std::io::stdin().read_to_string(&mut said);
    let v: Value = serde_json::from_str(&said).unwrap_or_default();
    if let Some(p) = v.pointer("/rate_limits/seven_day/used_percentage").and_then(Value::as_f64) {
        let file = crate::usage::path();
        let text = json!({ "seven_day": { "percent": p, "resets_at": v.pointer("/rate_limits/seven_day/resets_at") } }).to_string();
        let tmp = file.with_extension(format!("json.{}", std::process::id()));
        if file.parent().is_some_and(|d| std::fs::create_dir_all(d).is_ok()) && std::fs::write(&tmp, text).is_ok() {
            let _ = std::fs::rename(&tmp, &file);
        }
    }
    if let [then, command] = args && then == "--then" {
        if let Ok(mut c) = std::process::Command::new("sh").args(["-c", command]).stdin(std::process::Stdio::piped()).spawn() {
            if let Some(mut i) = c.stdin.take() {
                let _ = i.write_all(said.as_bytes());
            }
            let _ = c.wait();
        }
        return;
    }
    println!("{}", v.pointer("/model/display_name").and_then(Value::as_str).unwrap_or("Claude"));
}

pub fn run(args: &[String]) -> Result<String> {
    if let Some(a) = args.iter().find(|a| !["--remove", "--limits"].contains(&a.as_str())) {
        bail!("marigold setup doesn't know {a}");
    }
    let remove = args.iter().any(|a| a == "--remove");
    let find = |name| crate::paths::find_program_as_you(name).is_some();
    let (claude, agy, codex) = (settings_path(), agy_hooks_path(), codex_hooks_path());
    // Only for an agent that is here, or whose settings are: a Gemini-only computer gets no Claude settings.
    let mut said = String::new();
    if remove || find("claude") || claude.exists() {
        said += &run_claude(args, remove)?;
    }
    if remove || find("agy") || agy.exists() {
        said += &run_agy(&agy, remove)?;
    }
    if remove || find("codex") || codex.exists() {
        said += &run_codex(&codex, remove)?;
    }
    if said.is_empty() {
        said = "None of Claude Code, Antigravity (agy) and Codex is here yet, so nothing was changed. Install one, then run marigold setup again.\n".into();
    }
    Ok(said)
}

fn command(then: &str) -> Result<String> {
    let exe = std::env::current_exe()?;
    let exe = exe.to_str().context("the path of this program can't be written down")?;
    Ok(if exe.contains(' ') { format!("\"{exe}\" {then}") } else { format!("{exe} {then}") })
}

fn run_agy(path: &Path, out: bool) -> Result<String> {
    let before = read(path)?;
    let mut hooks = before.clone();
    let had = before.contains_key(AGY_ENTRY);
    if out {
        if !agy_remove(&mut hooks) {
            return Ok(String::new());
        }
        write(path, &before, hooks, had)?;
        let copy = path.with_extension("json.before-marigold").exists();
        return Ok(format!("Taken out of {} (agy).{}\n", path.display(), if copy { " The file from before Marigold: hooks.json.before-marigold" } else { "" }));
    }
    if !agy_add(&mut hooks, &command("hook --agy")?) {
        return Ok("Antigravity (agy) reports to Marigold already.\n".into());
    }
    let copy = path.exists();
    write(path, &before, hooks, had)?;
    Ok(format!("Antigravity (agy) reports to Marigold now ({}).{}\n", path.display(), if copy { " The file from before Marigold: hooks.json.before-marigold" } else { "" }))
}

fn run_codex(path: &Path, out: bool) -> Result<String> {
    let before = read(path)?;
    let mut hooks = before.clone();
    let had = touched(&before);
    if out {
        if remove(&mut hooks) == 0 {
            return Ok(String::new());
        }
        write(path, &before, hooks, had)?;
        return Ok(format!("Taken out of {} (Codex).\n", path.display()));
    }
    const TRUST: &str = "Codex asks once whether it may run Marigold's hooks: choose \"Trust all and continue\", or look at them first. Until then Marigold sees only its screen.\n";
    if add_for(&mut hooks, &command("hook --codex")?, &CODEX_EVENTS)? == 0 {
        return Ok(format!("Codex (ChatGPT) reports to Marigold already.\n{}{}", if codex_trusted() { "" } else { TRUST }, codex_hub()));
    }
    let copy = path.exists();
    write(path, &before, hooks, had)?;
    Ok(format!("Codex (ChatGPT) reports to Marigold now ({}).{}\n{TRUST}{}", path.display(), if copy { " The file from before Marigold: hooks.json.before-marigold" } else { "" }, codex_hub()))
}

/// Without this step a ChatGPT session gets messages from the others and can't answer them. Its settings are its person's: only said here.
fn codex_hub() -> &'static str {
    let config = std::fs::read_to_string(crate::codex::home().join("config.toml")).unwrap_or_default();
    if has_hub(&config) { "" } else { "So that ChatGPT can write to your other sessions too:  codex mcp add marigold -- marigold mcp\n" }
}

fn has_hub(config: &str) -> bool {
    config.lines().any(|l| l.trim().starts_with("[mcp_servers.marigold]"))
}

fn run_claude(args: &[String], out: bool) -> Result<String> {
    let path = settings_path();
    let before = read(&path)?;
    let mut settings = before.clone();
    let had = touched(&before);
    if out {
        let line = remove_statusline(&mut settings);
        let n = remove(&mut settings);
        if n == 0 && !line {
            return Ok(if path.exists() { format!("Claude Code wasn't reporting to Marigold ({}).\n", path.display()) } else { String::new() });
        }
        write(&path, &before, settings, had)?;
        return Ok(format!("Taken out of {} ({n} hooks). The file from before Marigold: settings.json.before-marigold\n", path.display()));
    }
    let command = command("hook")?;
    let n = add(&mut settings, &command)?;
    let line = args.iter().any(|a| a == "--limits") && add_statusline(&mut settings, command.trim_end_matches(" hook"));
    if n == 0 && line {
        write(&path, &before, settings, had)?;
        return Ok("The week's use shows in Marigold after the next answer. The file from before Marigold: settings.json.before-marigold\n".into());
    }
    if n == 0 {
        return Ok("Claude Code reports to Marigold already.\n".into());
    }
    let copy = path.exists();
    write(&path, &before, settings, had)?;
    Ok(format!("Claude Code reports to Marigold now ({n} hooks in {}).{}\nSessions that run already begin to do so when they are started again.\n", path.display(), if copy { " The file from before Marigold: settings.json.before-marigold" } else { "" }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_knows_whether_codex_has_the_hub() {
        assert!(has_hub("[tui]\na = true\n\n[mcp_servers.marigold]\ncommand = \"marigold\"\n"));
        assert!(!has_hub("# [mcp_servers.marigold]\n[mcp_servers.other]\n") && !has_hub(""));
    }

    fn map(v: Value) -> Map<String, Value> {
        v.as_object().unwrap().clone()
    }

    #[test]
    fn hooks_go_in_next_to_others_and_out_again() {
        let mine = json!({ "matcher": "compact", "hooks": [{ "type": "command", "command": "cat notes" }] });
        let start = map(json!({ "theme": "dark", "hooks": { "SessionStart": [mine], "Stop": [] }, "model": "opus" }));
        let mut s = start.clone();
        assert!(!reports(&s));
        assert_eq!(add(&mut s, "/home/ana/.local/bin/marigold hook").unwrap(), EVENTS.len());
        assert!(reports(&s));
        assert_eq!(s["hooks"]["SessionStart"].as_array().unwrap().len(), 2, "beside the other one");
        assert_eq!(add(&mut s, "x hook").unwrap(), 0, "a second time adds nothing");
        assert_eq!(remove(&mut s), EVENTS.len());
        assert_eq!(s["hooks"], json!({ "SessionStart": [mine] }));
        assert_eq!((&s["theme"], &s["model"]), (&json!("dark"), &json!("opus")));
        let mut none = Map::new();
        add(&mut none, "\"/home/a b/marigold\" hook").unwrap();
        remove(&mut none);
        assert!(none.is_empty(), "as before: {none:?}");
    }

    #[test]
    fn your_own_status_line_stays_and_comes_back() {
        let own = "~/bin/line.sh --a 'b c' | head -1";
        let start = map(json!({ "statusLine": { "type": "command", "command": own, "padding": 1 } }));
        let mut s = start.clone();
        assert!(add_statusline(&mut s, "/x/marigold") && !add_statusline(&mut s, "/x/marigold"));
        assert_eq!(s["statusLine"]["command"], r"/x/marigold statusline --then '~/bin/line.sh --a '\''b c'\'' | head -1'");
        assert!(remove_statusline(&mut s));
        assert_eq!(s, start);
        let mut none = Map::new();
        add_statusline(&mut none, "/x/marigold");
        assert!(remove_statusline(&mut none) && none.is_empty() && !remove_statusline(&mut none));
        let mut other = map(json!({ "statusLine": { "command": "mine" } }));
        assert!(!remove_statusline(&mut other));
    }

    #[test]
    fn only_ours_are_ours() {
        for (c, yes) in [("marigold hook", true), (crate::before::HOOK, true), ("/home/ana/.local/bin/marigold hook", true), ("\"/home/a b/marigold\" hook", true), ("marigold ls", false), ("other hook", false), ("echo marigold hook", false), ("", false)] {
            assert_eq!(ours(&json!({ "command": c })), yes, "{c}");
        }
        // One group with ours and another's: only ours goes.
        let mut s = map(json!({ "hooks": { "Stop": [{ "hooks": [{ "command": crate::before::HOOK }, { "command": "ding" }] }] } }));
        let mut named = s.clone();
        assert_eq!(add(&mut named, "marigold hook").unwrap(), EVENTS.len(), "one renamed, the others new");
        assert_eq!(named["hooks"]["Stop"], json!([{ "hooks": [{ "command": "marigold hook" }, { "command": "ding" }] }]));
        assert_eq!(remove(&mut s), 1);
        assert_eq!(s["hooks"]["Stop"][0]["hooks"], json!([{ "command": "ding" }]));
    }

    #[test]
    fn in_codex_ours_come_last_and_count_once_they_are_allowed() {
        let own = json!({ "hooks": { "Stop": [{ "hooks": [{ "type": "command", "command": "ding" }] }] } });
        let mut h = map(own.clone());
        assert_eq!(add_for(&mut h, "/x/marigold hook --codex", &CODEX_EVENTS).unwrap(), CODEX_EVENTS.len());
        assert_eq!(h["hooks"]["Stop"][0], own["hooks"]["Stop"][0], "the first stays the first");
        assert_eq!(add_for(&mut h, "/x/marigold hook --codex", &CODEX_EVENTS).unwrap(), 0);
        let state = |e: &str, g: u8| format!("[hooks.state.\"/c/hooks.json:{e}:{g}:0\"]\ntrusted_hash = \"sha256:0\"\n\n");
        let asked = state("user_prompt_submit", 0) + &state("permission_request", 0);
        assert!(trusted_in(&(asked.clone() + &state("stop", 1)), "/c/hooks.json", &h));
        assert!(!trusted_in(&(asked.clone() + &state("stop", 0)), "/c/hooks.json", &h), "that is somebody else's");
        assert!(!trusted_in(&(asked + "[hooks.state.\"/c/hooks.json:stop:1:0\"]\n[other]\ntrusted_hash = 1"), "/c/hooks.json", &h));
        assert_eq!(remove(&mut h), CODEX_EVENTS.len());
        assert_eq!(Value::Object(h), own);
    }

    #[test]
    fn a_file_we_do_not_understand_is_left_alone() {
        let dir = std::env::temp_dir().join(format!("marigold-setup-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let p = dir.join("settings.json");
        for text in ["{ // a comment\n}", "[1]"] {
            std::fs::write(&p, text).unwrap();
            assert!(read(&p).is_err());
        }
        assert!(add(&mut map(json!({ "hooks": [] })), "x").is_err());
        std::fs::write(&p, "{\"b\":1,\"a\":2}").unwrap();
        let before = read(&p).unwrap();
        let mut now = before.clone();
        add(&mut now, "marigold hook").unwrap();
        write(&p, &before, now, false).unwrap();
        let text = std::fs::read_to_string(&p).unwrap();
        assert!(text.find("\"b\"").unwrap() < text.find("\"a\"").unwrap(), "in the order they were: {text}");
        assert_eq!(std::fs::read_to_string(dir.join("settings.json.before-marigold")).unwrap(), "{\"b\":1,\"a\":2}");
        assert!(write(&p, &before, Map::new(), false).is_err(), "changed meanwhile");
        // Taking it out again, or a second change, keeps the first copy.
        let with = read(&p).unwrap();
        let mut out = with.clone();
        assert!(remove(&mut out) > 0);
        write(&p, &with, out, true).unwrap();
        assert_eq!(std::fs::read_to_string(dir.join("settings.json.before-marigold")).unwrap(), "{\"b\":1,\"a\":2}");
        // From a file without anything of ours it's made anew.
        let clean = read(&p).unwrap();
        let mut again = clean.clone();
        again.insert("c".into(), json!(3));
        add(&mut again, "marigold hook").unwrap();
        write(&p, &clean, again, false).unwrap();
        assert!(!std::fs::read_to_string(dir.join("settings.json.before-marigold")).unwrap().contains("hook"));
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn agy_gets_one_entry_beside_the_others_and_loses_it_again() {
        let theirs = json!({ "SessionStart": [{ "type": "command", "command": "notify-send hi" }] });
        let start = map(json!({ "mine": theirs }));
        let mut h = start.clone();
        assert!(!agy_reports(&h));
        assert!(agy_add(&mut h, "/home/ana/.local/bin/marigold hook --agy"));
        assert!(agy_reports(&h) && !agy_add(&mut h, "/home/ana/.local/bin/marigold hook --agy"), "a second time adds nothing");
        assert_eq!(h["mine"], theirs);
        let e = &h[AGY_ENTRY];
        assert!(e.get("PreToolUse").is_none(), "never a permission hook");
        assert_eq!(e["PostToolUse"][0]["hooks"][0]["command"], "/home/ana/.local/bin/marigold hook --agy");
        assert_eq!(e["Stop"][0]["command"], "/home/ana/.local/bin/marigold hook --agy");
        assert!(agy_add(&mut h, "/opt/marigold hook --agy"), "a moved program is called by its new name");
        assert!(agy_remove(&mut h) && !agy_remove(&mut h));
        assert_eq!(h, start);
    }
}
