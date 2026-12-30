//! What the owner arranges per session: order, colour, icon, pins and projects.
//!
//! One small JSON file, `$XDG_CONFIG_HOME/marigold/desk-sessions.json` (`MARIGOLD_PREFS` overrides it), shared by the
//! Marigold window, its overlay, Marigold and `marigold icon`. Every change goes through [`SessionPrefs::edit`].
//!
//! Entries are keyed by session name. A rename made in a window moves them; a rename made elsewhere (`marigold rename`)
//! is found by the session's identity (program pid + creation time, both unchanged by a rename).

use crate::proto::{SessionInfo, Status};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::Duration;

/// A muted colour tag. Desaturated so it reads as a label, never as a status
/// (the solid amber "Needs you" and the orange accent stay the loudest marks).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TagColor {
    Slate,
    Red,
    Orange,
    Amber,
    Green,
    Teal,
    Blue,
    Violet,
}

impl TagColor {
    pub const ALL: [TagColor; 8] = [
        TagColor::Slate,
        TagColor::Red,
        TagColor::Orange,
        TagColor::Amber,
        TagColor::Green,
        TagColor::Teal,
        TagColor::Blue,
        TagColor::Violet,
    ];

    pub fn name(self) -> &'static str {
        match self {
            TagColor::Slate => "Slate",
            TagColor::Red => "Red",
            TagColor::Orange => "Orange",
            TagColor::Amber => "Amber",
            TagColor::Green => "Green",
            TagColor::Teal => "Teal",
            TagColor::Blue => "Blue",
            TagColor::Violet => "Violet",
        }
    }
}

#[derive(Default, Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SessionPrefs {
    /// Session names in the owner's order. Names not listed come after, in the
    /// keeper's (creation) order.
    pub order: Vec<String>,
    pub colors: BTreeMap<String, TagColor>,
    /// name -> (program pid, created): finds sessions renamed outside the desk.
    pub ids: BTreeMap<String, (u32, u64)>,
    /// Marigold: kept at the top of its sidebar.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub pinned: Vec<String>,
    /// Marigold: the picture a session goes by, one of [`ICONS`].
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub icons: BTreeMap<String, String>,
    /// Marigold: the owner's projects, in their order.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub projects: Vec<Project>,
    /// Session -> project, set by hand. An empty name: in none, whatever its folder says.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub members: BTreeMap<String, String>,
    /// Session -> when it asked at the end of an answer (Unix ms), and the owner said that needs no reply.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub let_be: BTreeMap<String, u64>,
    /// What a newer version wrote: kept as it is.
    #[serde(flatten)]
    pub rest: serde_json::Map<String, serde_json::Value>,
}

/// A group of sessions in Marigold's sidebar. Sessions in its folder (or below) belong to it by themselves.
#[derive(Default, Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Project {
    pub name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub folder: Option<String>,
    #[serde(flatten)]
    pub rest: serde_json::Map<String, serde_json::Value>,
}

/// Pictures a session can go by (Marigold's `src/icons.ts` draws exactly these; a test compares the two).
pub const ICONS: [&str; 41] = [
    "book", "brain", "brush", "bug", "calculator", "calendar", "camera", "chart", "chat", "clock", "cloud", "code", "compass", "database",
    "dice", "file", "flask", "flower", "gamepad", "gear", "globe", "hammer", "heart", "home", "key", "leaf", "lightbulb", "lock", "mail", "map",
    "music", "package", "pen", "phone", "puzzle", "robot", "rocket", "search", "server", "student", "terminal",
];

/// One thing the owner changed in Marigold.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(tag = "do", rename_all = "snake_case")]
pub enum Change {
    /// Put `name` just before or just after another session; `pinned` and `project` when it landed in another part
    /// of the sidebar (project "": none).
    Place { name: String, before: Option<String>, after: Option<String>, pinned: Option<bool>, project: Option<String> },
    /// What it asked at the end of its answer (then) needs no reply.
    LetBe { name: String, asked: u64 },
    Pin { name: String, on: bool },
    Color { name: String, color: Option<TagColor> },
    Icon { name: String, icon: Option<String> },
    /// `project` "": in none.
    Project { name: String, project: String },
    /// A new project, with this session in it when one is given.
    NewProject { project: String, folder: Option<String>, name: Option<String> },
    EditProject { project: String, to: String, folder: Option<String> },
    /// Its sessions stay; only the group goes.
    RemoveProject { project: String },
    /// One place up (-1) or down (1) among the projects.
    MoveProject { project: String, by: i32 },
}

/// Keep at most this many names for sessions that are gone.
const MAX_STALE: usize = 64;

impl SessionPrefs {
    /// `sessions` in the custom order (stable: unlisted ones keep keeper order).
    pub fn ordered(&self, sessions: &[SessionInfo]) -> Vec<SessionInfo> {
        let mut v: Vec<(usize, usize, &SessionInfo)> = sessions
            .iter()
            .enumerate()
            .map(|(i, s)| (self.order.iter().position(|n| *n == s.name).unwrap_or(usize::MAX), i, s))
            .collect();
        v.sort_by_key(|&(p, i, _)| (p, i));
        v.into_iter().map(|(_, _, s)| s.clone()).collect()
    }

    pub fn color(&self, name: &str) -> Option<TagColor> {
        self.colors.get(name).copied()
    }

    pub fn set_color(&mut self, name: &str, color: Option<TagColor>) -> bool {
        let before = self.color(name);
        match color {
            Some(c) => self.colors.insert(name.to_string(), c),
            None => self.colors.remove(name),
        };
        before != color
    }

    /// Move `name` inside its `group` (names in display order) so it lands
    /// before the card now at `slot` (`slot == group.len()`: after the last).
    /// `ordered` = every current session name in custom order. Returns true
    /// when the order changed.
    pub fn move_to_slot(&mut self, ordered: &[String], group: &[String], name: &str, slot: usize) -> bool {
        let slot = slot.min(group.len());
        let Some(from) = group.iter().position(|n| n == name) else { return false };
        if slot == from || slot == from + 1 {
            return false;
        }
        let mut full: Vec<String> = ordered.to_vec();
        full.retain(|n| n != name);
        let at = match group[slot..].iter().find(|n| *n != name) {
            Some(next) => full.iter().position(|n| n == next),
            None => group[..slot].iter().rev().find(|n| *n != name).and_then(|prev| full.iter().position(|n| n == prev).map(|i| i + 1)),
        };
        let Some(at) = at else { return false };
        full.insert(at, name.to_string());
        // Names of sessions that are gone keep their place at the end.
        let mut stale: Vec<String> = self.order.iter().filter(|n| !full.contains(n)).cloned().collect();
        stale.truncate(MAX_STALE);
        full.extend(stale);
        let changed = full != self.order;
        self.order = full;
        changed
    }

    /// Alt+Up / Alt+Down: move `name` one place up (`delta < 0`) or down in its group.
    pub fn move_by(&mut self, ordered: &[String], group: &[String], name: &str, delta: isize) -> bool {
        let Some(i) = group.iter().position(|n| n == name) else { return false };
        let slot = if delta < 0 {
            match i.checked_sub(1) {
                Some(s) => s,
                None => return false,
            }
        } else {
            if i + 1 >= group.len() {
                return false;
            }
            i + 2
        };
        self.move_to_slot(ordered, group, name, slot)
    }

    /// Carry a session's place, colour and identity over to its new name.
    pub fn rename(&mut self, old: &str, new: &str) -> bool {
        let mut changed = false;
        for n in self.order.iter_mut().filter(|n| *n == old) {
            *n = new.to_string();
            changed = true;
        }
        if let Some(c) = self.colors.remove(old) {
            self.colors.insert(new.to_string(), c);
            changed = true;
        }
        if let Some(id) = self.ids.remove(old) {
            self.ids.insert(new.to_string(), id);
            changed = true;
        }
        for n in self.pinned.iter_mut().filter(|n| *n == old) {
            *n = new.to_string();
            changed = true;
        }
        for map in [&mut self.icons, &mut self.members] {
            if let Some(v) = map.remove(old) {
                map.insert(new.to_string(), v);
                changed = true;
            }
        }
        if let Some(at) = self.let_be.remove(old) {
            self.let_be.insert(new.to_string(), at);
            changed = true;
        }
        changed
    }

    /// The session was stopped or removed on purpose: forget its entries so a
    /// new session that reuses the name starts plain.
    pub fn forget(&mut self, name: &str) -> bool {
        let n = self.order.len() + self.pinned.len();
        self.order.retain(|x| x != name);
        self.pinned.retain(|x| x != name);
        let a = self.colors.remove(name).is_some() | self.icons.remove(name).is_some() | self.members.remove(name).is_some() | self.let_be.remove(name).is_some();
        let b = self.ids.remove(name).is_some();
        a || b || n != self.order.len() + self.pinned.len()
    }

    /// Follow renames made outside the desk and remember who is who. Returns
    /// true when something changed (worth saving).
    pub fn reconcile(&mut self, sessions: &[SessionInfo]) -> bool {
        let mut changed = false;
        let current = |n: &str| sessions.iter().any(|s| s.name == n);
        for s in sessions {
            let Some(pid) = s.pid else { continue };
            let id = (pid, s.created);
            if !self.ids.contains_key(&s.name) {
                let old = self.ids.iter().find(|(n, v)| **v == id && !current(n)).map(|(n, _)| n.clone());
                if let Some(old) = old {
                    changed |= self.rename(&old, &s.name);
                }
            }
            if self.ids.get(&s.name) != Some(&id) && s.status != Status::Exited {
                self.ids.insert(s.name.clone(), id);
                changed = true;
            }
        }
        // Identities of sessions that are gone and carry nothing else.
        let before = self.ids.len();
        let keep: Vec<String> = self.ids.keys().filter(|n| current(n) || self.colors.contains_key(*n) || self.order.contains(n) || self.pinned.contains(n) || self.icons.contains_key(*n) || self.members.contains_key(*n)).cloned().collect();
        self.ids.retain(|n, _| keep.contains(n));
        changed || before != self.ids.len()
    }

    pub fn path() -> PathBuf {
        if let Some(p) = std::env::var_os("MARIGOLD_PREFS") {
            return PathBuf::from(p);
        }
        crate::paths::config_dir().join("desk-sessions.json")
    }

    /// Read the file; a missing or broken file is an empty set of prefs.
    pub fn load(path: &Path) -> Self {
        std::fs::read(path).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
    }

    /// The file as it is; `None` when it is there but can't be read or understood (a caller must not take that for
    /// "nothing arranged" and write it back).
    pub fn read(path: &Path) -> Option<Self> {
        match std::fs::read(path) {
            Ok(b) => serde_json::from_slice(&b).ok(),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Some(Self::default()),
            Err(_) => None,
        }
    }

    /// Write atomically (temp file + rename), so nobody reads half a file.
    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        static N: AtomicU32 = AtomicU32::new(0);
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let tmp = path.with_extension(format!("json.{}-{}.tmp", std::process::id(), N.fetch_add(1, Ordering::Relaxed)));
        std::fs::write(&tmp, serde_json::to_vec_pretty(self).map_err(std::io::Error::other)?)?;
        // On Windows a reader that has the file open makes the rename fail for a moment.
        for _ in 0..10 {
            if std::fs::rename(&tmp, path).is_ok() {
                return Ok(());
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        std::fs::rename(&tmp, path).inspect_err(|_| drop(std::fs::remove_file(&tmp)))
    }

    /// Change the file: read what is there now, apply `f`, write. The Marigold window, Marigold and `marigold icon` all go
    /// through here, one at a time, so none undoes what another just did. `f` says whether anything changed.
    pub fn edit(path: &Path, f: impl FnOnce(&mut Self) -> bool) -> std::io::Result<Self> {
        let _one = Lock::take(path);
        let mut now = Self::read(path).ok_or_else(|| std::io::Error::other(format!("{} can't be read, so it was left alone", path.display())))?;
        if f(&mut now) {
            now.save(path)?;
        }
        Ok(now)
    }

    /// The project a session shows under: the one it was put in, else the one whose folder it is in (the deepest).
    pub fn project_of(&self, name: &str, cwd: &str) -> Option<&str> {
        if let Some(p) = self.members.get(name)
            && (p.is_empty() || self.projects.iter().any(|x| x.name == *p))
        {
            return (!p.is_empty()).then_some(p);
        }
        let inside = |f: &str| {
            let f = f.trim_end_matches('/');
            !f.is_empty() && cwd.strip_prefix(f).is_some_and(|r| r.is_empty() || r.starts_with('/'))
        };
        self.projects.iter().filter(|p| p.folder.as_deref().is_some_and(inside)).max_by_key(|p| p.folder.as_ref().map(String::len)).map(|p| p.name.as_str())
    }

    /// Apply one change. `current` = every session's name in the custom order now. `Err`: why not, in words.
    pub fn apply(&mut self, change: Change, current: &[String]) -> Result<bool, String> {
        let before = self.clone();
        let put = |map: &mut BTreeMap<String, String>, name: String, v: Option<String>| match v {
            Some(v) => drop(map.insert(name, v)),
            None => drop(map.remove(&name)),
        };
        let pin = |list: &mut Vec<String>, name: &str, on: bool| {
            if on != list.iter().any(|n| n == name) {
                list.retain(|n| n != name);
                if on {
                    list.push(name.to_string());
                }
            }
        };
        let free = |all: &[Project], name: &str, but: Option<&str>| match name.trim() {
            "" => Err("Give the project a name.".to_string()),
            n if n.chars().count() > 40 => Err("That name is too long: at most 40 letters.".to_string()),
            n if all.iter().any(|p| p.name.to_lowercase() == n.to_lowercase() && Some(p.name.as_str()) != but) => Err(format!("There is already a project called {n}.")),
            n => Ok(n.to_string()),
        };
        let clean = |f: Option<String>| f.map(|f| f.trim().trim_end_matches('/').to_string()).filter(|f| !f.is_empty());
        let missing = |p: &str| format!("{p} is not in the list any more");
        match change {
            Change::Place { name, before, after, pinned, project } => {
                let beside = before.as_ref().or(after.as_ref());
                if let Some(beside) = beside.filter(|b| **b != name) {
                    let mut full: Vec<String> = current.iter().filter(|n| **n != name).cloned().collect();
                    let at = full.iter().position(|n| n == beside).ok_or_else(|| missing(beside))?;
                    full.insert(at + before.is_none() as usize, name.clone());
                    // Sessions that are gone keep their place at the end.
                    let stale: Vec<String> = self.order.iter().filter(|n| !full.contains(n)).take(MAX_STALE).cloned().collect();
                    full.extend(stale);
                    self.order = full;
                }
                if let Some(on) = pinned {
                    pin(&mut self.pinned, &name, on);
                }
                if let Some(p) = project {
                    self.members.insert(name, p);
                }
            }
            Change::LetBe { name, asked } => drop(self.let_be.insert(name, asked)),
            Change::Pin { name, on } => pin(&mut self.pinned, &name, on),
            Change::Color { name, color } => drop(self.set_color(&name, color)),
            Change::Icon { name, icon } => {
                if let Some(i) = icon.as_deref().filter(|i| !ICONS.contains(i)) {
                    return Err(format!("There is no icon called {i}. Choose one of: {}", ICONS.join(", ")));
                }
                put(&mut self.icons, name, icon);
            }
            Change::Project { name, project } => {
                if !project.is_empty() && !self.projects.iter().any(|p| p.name == project) {
                    return Err(missing(&project));
                }
                self.members.insert(name, project);
            }
            Change::NewProject { project, folder, name } => {
                let project = free(&self.projects, &project, None)?;
                self.projects.push(Project { name: project.clone(), folder: clean(folder), ..Default::default() });
                if let Some(name) = name {
                    self.members.insert(name, project);
                }
            }
            Change::EditProject { project, to, folder } => {
                let to = free(&self.projects, &to, Some(&project))?;
                let p = self.projects.iter_mut().find(|p| p.name == project).ok_or_else(|| missing(&project))?;
                p.name = to.clone();
                p.folder = clean(folder);
                self.members.values_mut().filter(|m| **m == project).for_each(|m| *m = to.clone());
            }
            Change::RemoveProject { project } => {
                self.projects.retain(|p| p.name != project);
                self.members.retain(|_, m| *m != project);
            }
            Change::MoveProject { project, by } => {
                let i = self.projects.iter().position(|p| p.name == project).ok_or_else(|| missing(&project))?;
                let to = (i as i64 + by as i64).clamp(0, self.projects.len() as i64 - 1) as usize;
                let p = self.projects.remove(i);
                self.projects.insert(to, p);
            }
        }
        Ok(*self != before)
    }

    /// The name a program goes by now, from its own pid or a parent's: `MARIGOLD_SESSION` keeps the name it was started with.
    pub fn name_by_pid(&self, pids: &[u32]) -> Option<&str> {
        self.ids.iter().find(|(_, id)| pids.contains(&id.0)).map(|(n, _)| n.as_str())
    }
}

/// `<file>.lock`, made only if it isn't there: works between Linux and Windows programs on the same file, which
/// `flock` does not. One left behind by a program that died counts for 5 s; after that nobody waits for it.
struct Lock(Option<PathBuf>);

impl Lock {
    fn take(path: &Path) -> Self {
        let lock = path.with_extension("json.lock");
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        for _ in 0..100 {
            match std::fs::OpenOptions::new().write(true).create_new(true).open(&lock) {
                Ok(_) => return Lock(Some(lock)),
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
                    let old = std::fs::metadata(&lock).and_then(|m| m.modified()).ok().and_then(|t| t.elapsed().ok()).is_some_and(|d| d > Duration::from_secs(5));
                    if old {
                        let _ = std::fs::remove_file(&lock);
                    } else {
                        std::thread::sleep(Duration::from_millis(20));
                    }
                }
                Err(_) => std::thread::sleep(Duration::from_millis(20)),
            }
        }
        Lock(None) // better an edit without the lock than none
    }
}

impl Drop for Lock {
    fn drop(&mut self) {
        if let Some(p) = &self.0 {
            let _ = std::fs::remove_file(p);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(v: &[&str]) -> Vec<String> {
        v.iter().map(|s| s.to_string()).collect()
    }
    fn change(v: serde_json::Value) -> Change {
        serde_json::from_value(v).unwrap()
    }

    #[test]
    fn placing_moves_one_session_and_leaves_the_rest() {
        let now = names(&["a", "b", "c", "d"]);
        let mut p = SessionPrefs { order: names(&["a", "b", "gone"]), ..Default::default() };
        assert_eq!(p.apply(change(serde_json::json!({"do": "place", "name": "d", "before": "b"})), &now), Ok(true));
        assert_eq!(p.order, names(&["a", "d", "b", "c", "gone"]));
        p.apply(change(serde_json::json!({"do": "place", "name": "a", "after": "c", "pinned": true, "project": ""})), &names(&["a", "d", "b", "c"])).unwrap();
        assert_eq!(p.order, names(&["d", "b", "c", "a", "gone"]));
        assert_eq!(p.pinned, names(&["a"]));
        assert!(p.apply(change(serde_json::json!({"do": "place", "name": "a", "before": "nope"})), &now).is_err());
    }

    #[test]
    fn projects_take_sessions_by_folder_and_by_hand() {
        let mut p = SessionPrefs::default();
        let mut go = |v| p.apply(change(v), &[]);
        go(serde_json::json!({"do": "new_project", "project": " Beam ", "folder": "/p/beam/"})).unwrap();
        go(serde_json::json!({"do": "new_project", "project": "Beam docs", "folder": "/p/beam/docs", "name": "other"})).unwrap();
        assert!(go(serde_json::json!({"do": "new_project", "project": "beam"})).unwrap_err().contains("already"));
        assert!(go(serde_json::json!({"do": "new_project", "project": " "})).is_err());
        go(serde_json::json!({"do": "project", "name": "out", "project": ""})).unwrap();
        assert_eq!(p.project_of("x", "/p/beam"), Some("Beam"));
        assert_eq!(p.project_of("x", "/p/beam/docs/a"), Some("Beam docs"), "the deepest folder");
        assert_eq!(p.project_of("x", "/p/beam-2"), None, "a folder that only starts the same");
        assert_eq!(p.project_of("other", "/else"), Some("Beam docs"), "put there by hand");
        assert_eq!(p.project_of("out", "/p/beam"), None, "taken out by hand");
        p.apply(change(serde_json::json!({"do": "edit_project", "project": "Beam docs", "to": "Docs", "folder": null})), &[]).unwrap();
        assert_eq!(p.project_of("other", "/else"), Some("Docs"));
        p.apply(change(serde_json::json!({"do": "move_project", "project": "Docs", "by": -1})), &[]).unwrap();
        assert_eq!(p.projects[0].name, "Docs");
        p.apply(change(serde_json::json!({"do": "remove_project", "project": "Docs"})), &[]).unwrap();
        assert_eq!(p.project_of("other", "/else"), None);
    }

    #[test]
    fn a_rename_and_a_removal_take_everything_along() {
        let mut p = SessionPrefs::default();
        p.apply(change(serde_json::json!({"do": "pin", "name": "a", "on": true})), &[]).unwrap();
        p.apply(change(serde_json::json!({"do": "icon", "name": "a", "icon": "flask"})), &[]).unwrap();
        p.apply(change(serde_json::json!({"do": "color", "name": "a", "color": "teal"})), &[]).unwrap();
        p.apply(change(serde_json::json!({"do": "new_project", "project": "P", "name": "a"})), &[]).unwrap();
        assert!(p.apply(change(serde_json::json!({"do": "icon", "name": "a", "icon": "dragon"})), &[]).unwrap_err().contains("flask"));
        p.apply(change(serde_json::json!({"do": "let_be", "name": "a", "asked": 7})), &[]).unwrap();
        let p2: SessionPrefs = serde_json::from_str(&serde_json::to_string(&p).unwrap()).unwrap();
        assert_eq!(p2.let_be.get("a"), Some(&7), "still known after a restart");
        assert!(p.rename("a", "b"));
        assert_eq!(p.let_be.get("b"), Some(&7));
        assert_eq!((p.pinned.clone(), p.icons.get("b").map(String::as_str), p.color("b"), p.project_of("b", "/")), (names(&["b"]), Some("flask"), Some(TagColor::Teal), Some("P")));
        assert!(p.forget("b"));
        assert_eq!((p.pinned.len(), p.icons.len(), p.colors.len(), p.members.len(), p.let_be.len()), (0, 0, 0, 0, 0));
    }

    #[test]
    fn edits_keep_what_others_wrote_and_what_they_do_not_know() {
        let dir = std::env::temp_dir().join(format!("marigold-prefs-edit-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("p.json");
        std::fs::write(&path, r#"{"order":["a"],"from_the_future":{"x":1}}"#).unwrap();
        // Many writers at once: every edit is there at the end.
        std::thread::scope(|s| {
            for i in 0..8 {
                let path = &path;
                s.spawn(move || SessionPrefs::edit(path, |p| (p.pinned.push(format!("s{i}")), true).1).unwrap());
            }
        });
        let v: serde_json::Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
        assert_eq!(v["pinned"].as_array().unwrap().len(), 8);
        assert_eq!(v["from_the_future"]["x"], 1);
        // A file that isn't JSON is left alone, not emptied.
        std::fs::write(&path, "{ half").unwrap();
        assert!(SessionPrefs::edit(&path, |p| p.set_color("a", Some(TagColor::Red))).is_err());
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "{ half");
        assert!(SessionPrefs::read(&path).is_none());
        let left: Vec<_> = std::fs::read_dir(&dir).unwrap().flatten().map(|e| e.file_name()).collect();
        assert_eq!(left, ["p.json"], "no lock or temp file left behind");
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
