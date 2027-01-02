//! The Skills page: every skill Claude Code can load, and a switch for each; and those of agy (Gemini).
//!
//! - Your own skills (`~/.claude/skills/<name>/SKILL.md`) turn off through `skillOverrides` in
//!   `~/.claude/settings.json` (`"<name>": "off"`; no entry = on). Other values ("name-only",
//!   "user-invocable-only") are kept and shown as on.
//! - Marketplace plugins turn off as a whole, through `enabledPlugins["name@marketplace"]`: skillOverrides
//!   does not reach their skills. Their skills are listed under them.
//! - Skills and plugins synced from claude.ai are listed without a switch: they are managed there.
//!
//! Writing keeps every other key and their order, refuses a file that isn't plain JSON, copies the file
//! to `settings.json.before-marigold` first, and replaces it in one step. Claude Code reads the change in
//! new sessions (a running one: `/reload-skills`, `/reload-plugins`).

use anyhow::{Context, Result, bail};
use serde::Serialize;
use serde_json::{Map, Value};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Skill {
    pub name: String,
    pub description: String,
    pub on: bool,
    /// Has its own switch (your skills); else it follows its plugin or claude.ai.
    pub switch: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Group {
    /// "yours" | "plugin" | "synced" | "gemini" | "chatgpt"
    pub kind: &'static str,
    /// "Your skills", a plugin's name, or "From claude.ai".
    pub title: String,
    /// `name@marketplace` for a plugin with a switch.
    pub plugin: Option<String>,
    pub on: bool,
    pub skills: Vec<Skill>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Skills {
    pub groups: Vec<Group>,
    /// Why the switches can't be used (settings unreadable), if so.
    pub problem: Option<String>,
}

/// `name:` and `description:` from a SKILL.md front matter (single line, or `>`/`|` blocks).
pub fn front_matter(text: &str) -> Option<(String, String)> {
    let body = text.strip_prefix("---")?;
    let end = body.find("\n---")?;
    let (mut name, mut desc) = (None, String::new());
    let mut lines = body[..end].lines().peekable();
    while let Some(line) = lines.next() {
        let Some((key, value)) = line.split_once(':') else { continue };
        if line.starts_with([' ', '\t']) {
            continue;
        }
        let value = value.trim();
        let block = matches!(value, ">" | "|" | ">-" | "|-" | ">+" | "|+");
        let mut v = if block { String::new() } else { value.trim_matches(['"', '\'']).to_string() };
        if block || value.is_empty() {
            while let Some(next) = lines.peek().filter(|l| l.starts_with([' ', '\t'])) {
                v = format!("{v} {}", next.trim()).trim().to_string();
                lines.next();
            }
        }
        match key.trim() {
            "name" => name = Some(v),
            "description" => desc = v,
            _ => {}
        }
    }
    Some((name.filter(|n| !n.is_empty())?, desc))
}

fn skills_in(dir: &Path) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| front_matter(&std::fs::read_to_string(e.path().join("SKILL.md")).ok()?))
        .collect();
    out.sort_by(|a, b| a.0.cmp(&b.0));
    out
}

fn claude_dir() -> PathBuf {
    std::env::var_os("CLAUDE_CONFIG_DIR").map(PathBuf::from).unwrap_or_else(|| marigold_core::paths::home().join(".claude"))
}

/// The settings file the switches write: `MARIGOLD_CLAUDE_SETTINGS` (tests and trials), else `~/.claude/settings.json`.
pub fn settings_path() -> PathBuf {
    std::env::var_os("MARIGOLD_CLAUDE_SETTINGS").map(PathBuf::from).unwrap_or_else(|| claude_dir().join("settings.json"))
}

fn read_settings(path: &Path) -> Result<Map<String, Value>> {
    Ok(read_settings_found(path)?.0)
}

/// The settings, and whether the file was there (a missing file is empty settings).
fn read_settings_found(path: &Path) -> Result<(Map<String, Value>, bool)> {
    let text = match std::fs::read_to_string(path) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok((Map::new(), false)),
        Err(e) => return Err(e).with_context(|| format!("reading {}", path.display())),
    };
    match serde_json::from_str::<Value>(&text) {
        Ok(Value::Object(m)) => Ok((m, true)),
        Ok(_) => bail!("{} is not a JSON object, so it was left alone", path.display()),
        Err(e) => bail!("{} isn't plain JSON ({e}), so it was left alone", path.display()),
    }
}

/// A plugin's install folder (`installed_plugins.json`, version 2: `{"plugins": {"id": [{"installPath": ..}]}}`).
fn plugins(dir: &Path) -> Vec<(String, PathBuf)> {
    let Ok(text) = std::fs::read_to_string(dir.join("plugins/installed_plugins.json")) else { return Vec::new() };
    let Ok(v) = serde_json::from_str::<Value>(&text) else { return Vec::new() };
    let mut out: Vec<(String, PathBuf)> = v["plugins"]
        .as_object()
        .into_iter()
        .flatten()
        .filter_map(|(id, installs)| Some((id.clone(), marigold_core::paths::local(installs.get(0)?["installPath"].as_str()?))))
        .collect();
    out.sort();
    out
}

pub fn list() -> Skills {
    let dir = claude_dir();
    let (settings, problem) = match read_settings(&settings_path()) {
        Ok(s) => (s, None),
        Err(e) => (Map::new(), Some(format!("{e:#}"))),
    };
    let set_to = |name: &str| settings.get("skillOverrides").and_then(|o| o.get(name)).cloned();
    let off = |name: &str| set_to(name).as_ref().and_then(Value::as_str) == Some("off");
    // A skill set to something else ("name-only"…) by hand gets no switch: off-then-on would lose that value.
    let switch = |name: &str| set_to(name).is_none_or(|v| v.as_str() == Some("off"));
    let mut groups = vec![Group {
        kind: "yours",
        title: "Your skills".into(),
        plugin: None,
        on: true,
        skills: skills_in(&dir.join("skills")).into_iter().map(|(name, description)| Skill { on: !off(&name), switch: switch(&name), name, description }).collect(),
    }];
    for (id, path) in plugins(&dir) {
        let on = settings.get("enabledPlugins").and_then(|p| p.get(&id)).and_then(Value::as_bool).unwrap_or(false);
        let skills: Vec<Skill> = skills_in(&path.join("skills")).into_iter().map(|(name, description)| Skill { name, description, on, switch: false }).collect();
        let title = id.split('@').next().unwrap_or(&id).to_string();
        groups.push(Group { kind: "plugin", title, plugin: Some(id), on, skills });
    }
    // Synced from claude.ai: one folder per account, a skill per folder inside.
    let synced: Vec<Skill> = std::fs::read_dir(dir.join("skills/synced"))
        .into_iter()
        .flatten()
        .flatten()
        .flat_map(|account| skills_in(&account.path()))
        .map(|(name, description)| Skill { name, description, on: true, switch: false })
        .collect();
    if !synced.is_empty() {
        groups.push(Group { kind: "synced", title: "From claude.ai".into(), plugin: None, on: true, skills: synced });
    }
    groups.extend(gemini(&marigold_core::paths::home()));
    groups.extend(chatgpt(&marigold_core::paths::home(), &marigold_core::codex::home()));
    groups.retain(|g| !g.skills.is_empty() || g.plugin.is_some());
    Skills { groups, problem }
}

/// What agy (Gemini) loads, from the folders its /skills names. It has no setting to turn one off, so there are no switches.
fn chatgpt(home: &Path, codex: &Path) -> Option<Group> {
    if !codex.is_dir() { return None }
    let mut skills: Vec<Skill> = Vec::new();
    for dir in [home.join(".agents/skills"), codex.join("skills"), codex.join("skills/.system")] {
        for (name, description) in skills_in(&dir) {
            if !skills.iter().any(|s| s.name == name) { skills.push(Skill { name, description, on: true, switch: false }); }
        }
    }
    (!skills.is_empty()).then(|| Group { kind: "chatgpt", title: "ChatGPT".into(), plugin: None, on: true, skills })
}

fn gemini(home: &Path) -> Option<Group> {
    let agy = home.join(".gemini/antigravity-cli");
    if !agy.is_dir() {
        return None;
    }
    let mut skills: Vec<Skill> = Vec::new();
    for dir in [home.join(".agents/skills"), agy.join("skills"), home.join(".gemini/skills")] {
        for (name, description) in skills_in(&dir) {
            if !skills.iter().any(|s| s.name == name) {
                skills.push(Skill { name, description, on: true, switch: false });
            }
        }
    }
    Some(Group { kind: "gemini", title: "Gemini".into(), plugin: None, on: true, skills })
}

/// What changes in the settings: a skill of yours, or a plugin.
#[derive(Clone, Copy)]
pub enum Change<'a> {
    Skill(&'a str, bool),
    Plugin(&'a str, bool),
}

/// Apply `change` to the settings object (pure: tested without a file).
pub fn apply(settings: &mut Map<String, Value>, change: Change) {
    match change {
        Change::Skill(name, on) => {
            let o = settings.entry("skillOverrides").or_insert_with(|| Value::Object(Map::new()));
            if !o.is_object() {
                *o = Value::Object(Map::new());
            }
            let o = o.as_object_mut().unwrap();
            if on {
                // Only our "off" is taken back; a "name-only" someone chose stays.
                // shift_remove: with preserve_order, `remove` would move the last key into its place.
                if o.get(name).and_then(Value::as_str) == Some("off") {
                    o.shift_remove(name);
                }
            } else {
                o.insert(name.into(), Value::String("off".into()));
            }
            if o.is_empty() {
                settings.shift_remove("skillOverrides");
            }
        }
        Change::Plugin(id, on) => {
            let p = settings.entry("enabledPlugins").or_insert_with(|| Value::Object(Map::new()));
            if !p.is_object() {
                *p = Value::Object(Map::new());
            }
            p.as_object_mut().unwrap().insert(id.into(), Value::Bool(on));
        }
    }
}

/// Write one change to the settings file: backup first, every other key kept, replaced in one step.
/// One write at a time: two quick switches must not read the same file and overwrite each other.
static WRITING: std::sync::Mutex<()> = std::sync::Mutex::new(());
static TMP: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

pub fn set(change: Change) -> Result<()> {
    let _one = WRITING.lock().unwrap_or_else(|e| e.into_inner());
    let path = settings_path();
    // Claude Code writes this file too: if it changed between our read and our replace, start again from the new one.
    for _ in 0..3 {
        let (before, existed) = read_settings_found(&path)?;
        // A value set by hand ("name-only"…) is left alone: the page may have been opened before it was set.
        if let Change::Skill(name, _) = change
            && let Some(v) = before.get("skillOverrides").and_then(|o| o.get(name))
            && v.as_str() != Some("off")
        {
            bail!("{name} is set to {v} by hand in {}, so the switch leaves it alone", path.display());
        }
        let mut settings = before.clone();
        apply(&mut settings, change);
        let mut text = serde_json::to_string_pretty(&Value::Object(settings))?;
        text.push('\n');
        let tmp = path.with_extension(format!("json.marigold-{}-{}", std::process::id(), TMP.fetch_add(1, std::sync::atomic::Ordering::Relaxed)));
        std::fs::write(&tmp, text).context("writing the settings")?;
        // Still what we read? (Also: read as missing but there now, a folder out of reach for a moment.)
        match read_settings_found(&path) {
            Ok((now, there)) if now == before && there == existed => {}
            Ok(_) => {
                let _ = std::fs::remove_file(&tmp);
                continue;
            }
            Err(e) => {
                let _ = std::fs::remove_file(&tmp);
                return Err(e);
            }
        }
        if existed {
            std::fs::copy(&path, path.with_extension("json.before-marigold")).context("backing up the settings")?;
        }
        std::fs::rename(&tmp, &path).inspect_err(|_| drop(std::fs::remove_file(&tmp))).context("replacing the settings")?;
        return Ok(());
    }
    bail!("{} kept changing while it was being written, so nothing was changed; try again", path.display())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_front_matter() {
        assert_eq!(front_matter("---\nname: ui-ux\ndescription: The front door: for UI.\n---\n# x"), Some(("ui-ux".into(), "The front door: for UI.".into())));
        assert_eq!(front_matter("---\nname: a\ndescription: >\n  first line\n  second\nother: 1\n---\n"), Some(("a".into(), "first line second".into())));
        assert_eq!(front_matter("---\nname: \"q\"\n---\n"), Some(("q".into(), String::new())));
        assert_eq!(front_matter("# no front matter"), None);
        assert_eq!(front_matter("---\ndescription: no name\n---\n"), None);
    }

    #[test]
    fn geminis_skills_come_from_its_folders() {
        let home = std::env::temp_dir().join(format!("marigold-agy-skills-{}", std::process::id()));
        assert!(gemini(&home).is_none(), "no agy here");
        for (dir, name) in [(".agents/skills", "tdd"), (".gemini/antigravity-cli/skills", "tides"), (".gemini/skills", "tdd")] {
            let at = home.join(dir).join(name);
            std::fs::create_dir_all(&at).unwrap();
            std::fs::write(at.join("SKILL.md"), format!("---\nname: {name}\ndescription: from {dir}\n---\n")).unwrap();
        }
        let g = gemini(&home).unwrap();
        assert_eq!(g.skills.iter().map(|s| (s.name.as_str(), s.description.as_str(), s.switch)).collect::<Vec<_>>(), [("tdd", "from .agents/skills", false), ("tides", "from .gemini/antigravity-cli/skills", false)]);
        std::fs::remove_dir_all(&home).unwrap();
    }

    #[test]
    fn switches_keep_everything_else() {
        let mut s: Map<String, Value> = serde_json::from_str(r#"{"zeta": 1, "skillOverrides": {"keep": "name-only"}, "alpha": [2]}"#).unwrap();
        apply(&mut s, Change::Skill("tdd", false));
        assert_eq!(s["skillOverrides"]["tdd"], "off");
        apply(&mut s, Change::Skill("keep", true));
        assert_eq!(s["skillOverrides"]["keep"], "name-only", "a value we didn't write stays");
        apply(&mut s, Change::Skill("tdd", true));
        assert_eq!(serde_json::to_string(&s).unwrap(), r#"{"zeta":1,"skillOverrides":{"keep":"name-only"},"alpha":[2]}"#, "order kept, our entry gone");
        let mut e = Map::new();
        apply(&mut e, Change::Skill("x", false));
        apply(&mut e, Change::Skill("x", true));
        assert!(e.is_empty(), "no empty skillOverrides left behind");
        apply(&mut e, Change::Plugin("claude-mem@thedotmack", false));
        assert_eq!(e["enabledPlugins"]["claude-mem@thedotmack"], false);
        // A key in the middle goes without moving the others (plain `remove` would swap the last one into its place).
        let mut m: Map<String, Value> = serde_json::from_str(r#"{"model":"opus","skillOverrides":{"a":"off","tdd":"off","m":"off","z":"off"},"hooks":{},"permissions":{}}"#).unwrap();
        apply(&mut m, Change::Skill("tdd", true));
        assert_eq!(serde_json::to_string(&m["skillOverrides"]).unwrap(), r#"{"a":"off","m":"off","z":"off"}"#);
        apply(&mut m, Change::Skill("a", true));
        apply(&mut m, Change::Skill("m", true));
        apply(&mut m, Change::Skill("z", true));
        assert_eq!(m.keys().collect::<Vec<_>>(), ["model", "hooks", "permissions"], "order kept");
    }

    #[test]
    fn writes_a_copy_only_and_refuses_broken_files() {
        let dir = std::env::temp_dir().join(format!("marigold-skills-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("settings.json");
        std::fs::write(&file, "{\n  \"model\": \"opus\",\n  \"hooks\": {}\n}\n").unwrap();
        // SAFETY: this test is the only one that reads MARIGOLD_CLAUDE_SETTINGS.
        unsafe { std::env::set_var("MARIGOLD_CLAUDE_SETTINGS", &file) };
        set(Change::Skill("tdd", false)).unwrap();
        let text = std::fs::read_to_string(&file).unwrap();
        assert!(text.find("\"model\"").unwrap() < text.find("\"skillOverrides\"").unwrap());
        assert!(dir.join("settings.json.before-marigold").exists());
        std::fs::write(&file, "{ // a comment\n}").unwrap();
        let err = set(Change::Skill("tdd", true)).unwrap_err().to_string();
        assert!(err.contains("left alone"), "{err}");
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "{ // a comment\n}", "untouched");
        // Quick switches at once (the page sends each on its own thread): none is lost, the file stays JSON.
        std::fs::write(&file, "{\n  \"model\": \"opus\"\n}\n").unwrap();
        let names: Vec<String> = (0..12).map(|i| format!("skill-{i}")).collect();
        std::thread::scope(|sc| {
            for n in &names {
                sc.spawn(move || set(Change::Skill(n, false)).unwrap());
            }
        });
        let s = read_settings(&file).unwrap();
        assert_eq!(s["skillOverrides"].as_object().unwrap().len(), 12, "every switch kept");
        // A value set by hand after the page opened is not overwritten.
        std::fs::write(&file, "{\"skillOverrides\": {\"keep\": \"name-only\"}}\n").unwrap();
        let err = set(Change::Skill("keep", false)).unwrap_err().to_string();
        assert!(err.contains("by hand"), "{err}");
        assert_eq!(read_settings(&file).unwrap()["skillOverrides"]["keep"], "name-only");
        assert_eq!(std::fs::read_dir(&dir).unwrap().filter(|e| e.as_ref().unwrap().file_name().to_string_lossy().contains(".marigold-") && !e.as_ref().unwrap().file_name().to_string_lossy().ends_with("backup")).count(), 0, "no temp files left");
        unsafe { std::env::remove_var("MARIGOLD_CLAUDE_SETTINGS") };
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
