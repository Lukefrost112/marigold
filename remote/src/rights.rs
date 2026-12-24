//! Who may do what: the owner's choices, kept in `shares.json`, and the one function that answers "may the guest?".
use anyhow::Result;
use marigold_core::prefs::SessionPrefs;
use marigold_core::proto::{SessionInfo, Status};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::io::Write;
use std::path::Path;

/// The same answer for one that isn't shared and one that doesn't exist.
pub const NOT_SHARED: &str = "that session isn't shared with you";

pub use crate::can::Can;
use Can::*;
/// What full control gives. Not in it, on purpose: a terminal, a new shell, another mode, the owner's settings.
pub const ALL: [Can; 7] = [See, Write, Answer, Approve, Run, Files, Pages];

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Of {
    /// Only while it runs in this folder: another session that takes the name later isn't it.
    Session { name: String, cwd: String },
    /// The sessions of a project ([`Share::knew`]).
    Project { name: String },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Share {
    pub of: Of,
    pub can: BTreeSet<Can>,
    /// Of a project: the sessions it was said about. One that comes later isn't shared until the owner says so. None: all of them.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub knew: Option<BTreeSet<String>>,
}

/// When a session needs the owner and they are away.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Away {
    #[default]
    Wait,
    Go,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Rights {
    pub on: bool,
    /// Off by itself then (Unix seconds).
    pub until: Option<u64>,
    pub shares: Vec<Share>,
    /// Beats everything, full control too.
    pub private: BTreeSet<String>,
    pub away: Away,
    pub full_until: Option<u64>,
    /// Projects in whose folder they may start sessions. Said apart from everything else, full control too.
    pub new_in: BTreeSet<String>,
    /// Folders whose files may go to the guest's computer, for a job there. Said apart from everything else.
    pub lend: BTreeSet<String>,
    /// The key of the guest all of this was said about. For somebody else it starts from nothing.
    pub whose: Option<String>,
    /// They see how much of the owner's week is used.
    pub limits: bool,
    /// Who the private ones are (program, when it was made): one that gets another name stays private.
    pub ids: BTreeMap<String, (u32, u64)>,
}

impl Rights {
    /// Nothing there: nothing shared. Something unreadable: an error, and nothing shared either.
    pub fn read(path: &Path) -> Result<Self> {
        match std::fs::read(path) {
            Ok(b) => Ok(serde_json::from_slice(&b)?),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Self::default()),
            Err(e) => Err(e.into()),
        }
    }

    pub fn save(&self, path: &Path) -> Result<()> {
        let part = path.with_extension("part");
        let _ = std::fs::remove_file(&part);
        let mut o = std::fs::OpenOptions::new();
        std::os::unix::fs::OpenOptionsExt::mode(&mut o, 0o600);
        let mut f = o.write(true).create_new(true).open(&part)?;
        f.write_all(&serde_json::to_vec_pretty(self)?)?;
        f.sync_all()?;
        Ok(std::fs::rename(part, path)?)
    }

    pub fn is_on(&self, now: u64) -> bool {
        self.on && self.until.is_none_or(|t| now < t)
    }

    pub fn full(&self, now: u64) -> bool {
        self.full_until.is_some_and(|t| now < t)
    }

    /// Everything the guest may do in this session now. Empty: for them it isn't there.
    pub fn of(&self, s: &SessionInfo, prefs: &SessionPrefs, now: u64) -> BTreeSet<Can> {
        if !self.is_on(now) || s.status == Status::Exited || self.private.contains(&s.name) {
            return BTreeSet::new();
        }
        if self.full(now) {
            return ALL.into();
        }
        // What is said about the session itself counts, not what its project says: less there is less.
        let own = self.shares.iter().find(|x| matches!(&x.of, Of::Session { name, cwd } if *name == s.name && *cwd == s.cwd));
        let project = || prefs.project_of(&s.name, &s.cwd).and_then(|p| self.shares.iter().find(|x| matches!(&x.of, Of::Project { name } if name == p) && x.knew.as_ref().is_none_or(|k| k.contains(&s.name))));
        let can = own.or_else(project).map(|x| x.can.clone()).unwrap_or_default();
        // Nothing else means anything without it.
        if can.contains(&See) { can } else { BTreeSet::new() }
    }

    /// The private ones under the names they have now. True: something is new, and to be kept.
    pub fn follow(&mut self, all: &[SessionInfo]) -> bool {
        let mut new = false;
        for s in all {
            let Some(id) = s.pid.map(|p| (p, s.created)) else { continue };
            if !self.private.contains(&s.name) && self.ids.values().any(|i| *i == id) { self.private.insert(s.name.clone()); }
            if self.private.contains(&s.name) && self.ids.get(&s.name) != Some(&id) { self.ids.insert(s.name.clone(), id); new = true; }
        }
        new
    }

    /// The one place that says yes.
    pub fn may<'a>(&self, all: &'a [SessionInfo], prefs: &SessionPrefs, name: &str, what: Can, now: u64) -> Result<&'a SessionInfo, &'static str> {
        let s = all.iter().find(|s| s.name == name).ok_or(NOT_SHARED)?;
        let can = self.of(s, prefs, now);
        match what {
            _ if can.is_empty() => Err(NOT_SHARED),
            _ if can.contains(&what) => Ok(s),
            Write => Err("you can read this session, not write in it"),
            Answer | Approve => Err("only the owner answers this one"),
            _ => Err("the owner hasn't shared that"),
        }
    }

    /// The folder a new session of theirs would be in. What is shared of it is what the project gives.
    /// Full control alone gives none where they see no session, or where a private one is: its files would come along.
    pub fn new_folder<'a>(&self, all: &[SessionInfo], prefs: &'a SessionPrefs, project: &str, now: u64) -> Option<&'a str> {
        let shared = self.shares.iter().any(|s| matches!(&s.of, Of::Project { name } if name == project) && s.can.contains(&See) && s.can.contains(&Write));
        let folder = prefs.projects.iter().find(|p| p.name == project)?.folder.as_deref()?;
        let there = || all.iter().filter(|s| s.status != Status::Exited && (prefs.project_of(&s.name, &s.cwd) == Some(project) || Path::new(&s.cwd).starts_with(folder)));
        let full = || self.full(now) && there().next().is_some() && !there().any(|s| self.private.contains(&s.name));
        (self.is_on(now) && (shared && self.new_in.contains(project) || full())).then_some(folder)
    }

    /// `now`: the sessions a project has.
    pub fn give(&mut self, of: Of, can: BTreeSet<Can>, now: BTreeSet<String>) {
        // Another choice for the same project says nothing about what came since.
        let had = self.shares.iter().find(|s| s.of == of && s.can.contains(&See)).map(|s| s.knew.clone());
        let knew = if matches!(of, Of::Project { .. }) { had.unwrap_or(Some(now)) } else { None };
        self.shares.retain(|s| match (&s.of, &of) {
            (Of::Session { name: a, .. }, Of::Session { name: b, .. }) | (Of::Project { name: a }, Of::Project { name: b }) => a != b,
            _ => true,
        });
        // Kept when it is empty: a session taken out of a shared project.
        self.shares.push(Share { of, can, knew });
    }

    /// One more of a project's: the guest started it themselves, or (None) all that come.
    pub fn know(&mut self, project: &str, name: Option<&str>) {
        for s in self.shares.iter_mut().filter(|s| matches!(&s.of, Of::Project { name } if name == project)) {
            match (name, &mut s.knew) { (Some(n), Some(k)) => { k.insert(n.into()); } (None, k) => *k = None, _ => {} }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s(name: &str, cwd: &str) -> SessionInfo {
        SessionInfo { name: name.into(), cwd: cwd.into(), status: Status::Idle, ..Default::default() }
    }
    fn prefs() -> SessionPrefs {
        serde_json::from_value(serde_json::json!({ "projects": [{ "name": "P", "folder": "/p" }] })).unwrap()
    }
    fn one(name: &str) -> Of {
        Of::Session { name: name.into(), cwd: format!("/{name}") }
    }

    #[test]
    fn nothing_until_it_is_on_and_given() {
        let (all, p) = ([s("a", "/a")], prefs());
        let mut r = Rights::default();
        r.give(one("a"), [See, Write].into(), BTreeSet::new());
        assert_eq!(r.may(&all, &p, "a", See, 10), Err(NOT_SHARED));
        r.on = true;
        assert!(r.may(&all, &p, "a", Write, 10).is_ok());
        assert!(r.may(&all, &p, "a", Approve, 10).is_err());
        r.until = Some(10);
        assert_eq!(r.may(&all, &p, "a", See, 10), Err(NOT_SHARED), "its time is over");
    }

    #[test]
    fn not_shared_and_not_there_are_one_answer() {
        let (all, p) = ([s("a", "/a"), s("secret", "/s")], prefs());
        let mut r = Rights { on: true, ..Default::default() };
        r.give(one("a"), [See].into(), BTreeSet::new());
        for n in ["secret", "nothing", "A", "a ", "", "a\0", "../a"] {
            for c in ALL { assert_eq!(r.may(&all, &p, n, c, 0), Err(NOT_SHARED), "{n:?}"); }
        }
        assert_eq!(r.may(&[s("a", "/elsewhere")], &p, "a", See, 0), Err(NOT_SHARED), "another one with its name");
        assert_eq!(r.may(&[SessionInfo { status: Status::Exited, ..s("a", "/a") }], &p, "a", See, 0), Err(NOT_SHARED));
    }

    #[test]
    fn private_beats_everything() {
        let (all, p) = ([s("a", "/a"), s("b", "/p/b")], prefs());
        let mut r = Rights { on: true, full_until: Some(100), private: ["a".to_string()].into(), ..Default::default() };
        r.give(one("a"), ALL.into(), BTreeSet::new());
        assert_eq!(r.may(&all, &p, "a", See, 0), Err(NOT_SHARED));
        assert!(r.may(&all, &p, "b", Approve, 0).is_ok(), "full control: all the others");
        assert_eq!(r.may(&all, &p, "b", See, 100), Err(NOT_SHARED), "and it ends by itself");
    }

    #[test]
    fn one_that_comes_later_or_gets_another_name() {
        let (mut all, p) = ([s("x", "/p/x"), s("y", "/p/y")], prefs());
        let mut r = Rights { on: true, ..Default::default() };
        let of = || Of::Project { name: "P".into() };
        r.give(of(), [See].into(), ["x".into()].into());
        assert_eq!(r.may(&all, &p, "y", See, 0), Err(NOT_SHARED), "it came later");
        r.give(of(), [See, Write].into(), ["x".into(), "y".into()].into());
        assert_eq!(r.may(&all, &p, "y", See, 0), Err(NOT_SHARED), "another choice doesn't take it in");
        r.know("P", Some("y"));
        assert!(r.may(&all, &p, "y", Write, 0).is_ok());
        r.know("P", None);
        r.private.insert("x".into());
        (all[0].pid, all[1].pid) = (Some(7), Some(8));
        assert!(r.follow(&all) && !r.follow(&all));
        all[0].name = "z".into();
        assert!(r.follow(&all));
        assert_eq!(r.may(&all, &p, "z", See, 0), Err(NOT_SHARED), "still private");
        assert!(r.may(&all, &p, "y", See, 0).is_ok());
    }

    #[test]
    fn a_project_and_one_of_its_sessions() {
        let (all, p) = ([s("x", "/p/x"), s("y", "/p/y")], prefs());
        let mut r = Rights { on: true, ..Default::default() };
        r.give(Of::Project { name: "P".into() }, [See, Write].into(), ["x".into(), "y".into()].into());
        assert!(r.may(&all, &p, "x", Write, 0).is_ok());
        r.give(Of::Session { name: "x".into(), cwd: "/p/x".into() }, [See].into(), BTreeSet::new());
        assert!(r.may(&all, &p, "x", Write, 0).is_err() && r.may(&all, &p, "x", See, 0).is_ok(), "less for one is less");
        r.give(Of::Session { name: "x".into(), cwd: "/p/x".into() }, [].into(), BTreeSet::new());
        assert_eq!(r.may(&all, &p, "x", See, 0), Err(NOT_SHARED), "taken out of it");
        r.give(Of::Session { name: "y".into(), cwd: "/p/y".into() }, [Write].into(), BTreeSet::new());
        assert_eq!(r.may(&all, &p, "y", Write, 0), Err(NOT_SHARED), "no writing without seeing");
    }

    #[test]
    fn new_sessions_only_where_it_was_said() {
        let p = prefs();
        let mut r = Rights { on: true, full_until: Some(100), ..Default::default() };
        let all = [s("x", "/p/x")];
        assert_eq!(r.new_folder(&all, &p, "P", 0), Some("/p"), "full control: where they see a session");
        assert_eq!(r.new_folder(&[], &p, "P", 0), None);
        r.private.insert("y".into());
        assert_eq!(r.new_folder(&[s("y", "/p/y")], &p, "P", 0), None, "only a private one: they don't know of it");
        assert_eq!(r.new_folder(&[s("x", "/p/x"), s("y", "/p/y")], &p, "P", 0), None, "its files would come along");
        r.full_until = None;
        r.new_in.insert("P".into());
        assert_eq!(r.new_folder(&[], &p, "P", 0), None, "nor where they could not write");
        r.give(Of::Project { name: "P".into() }, [See, Write].into(), ["x".into(), "y".into()].into());
        assert_eq!(r.new_folder(&[], &p, "P", 0), Some("/p"));
        assert_eq!(r.new_folder(&[], &p, "Q", 0), None);
        r.on = false;
        assert_eq!(r.new_folder(&[], &p, "P", 0), None);
    }

    #[test]
    fn kept_privately_and_never_guessed() {
        use std::os::unix::fs::PermissionsExt;
        let d = std::env::temp_dir().join(format!("marigold-rights-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let f = d.join("shares.json");
        assert_eq!(Rights::read(&f).unwrap(), Rights::default());
        let mut r = Rights { on: true, ..Default::default() };
        r.give(one("a"), [See].into(), BTreeSet::new());
        r.save(&f).unwrap();
        assert_eq!(Rights::read(&f).unwrap(), r);
        assert_eq!(std::fs::metadata(&f).unwrap().permissions().mode() & 0o777, 0o600);
        std::fs::write(&f, "{\"on\":tr").unwrap();
        assert!(Rights::read(&f).is_err());
        std::fs::remove_dir_all(&d).unwrap();
    }
}
