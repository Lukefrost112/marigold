//! Who may do what: the owner's choices, kept in `shares.json`, and the one function that answers "may the guest?".
use anyhow::Result;
use marigold_core::agent::Agent;
use marigold_core::live::{self, HookRecord};
use marigold_core::prefs::SessionPrefs;
use marigold_core::proto::{SessionInfo, Status};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet, HashMap};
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

/// `key`: whose computer it was said about. `until`: off by itself then; None: until the owner ends it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Trust {
    pub key: String,
    pub until: Option<u64>,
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
    /// The guest decides like the owner ([`marigold_core::remote::trusted`] reads it for the sessions).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub trust: Option<Trust>,
    /// Projects in whose folder they may start sessions. Said apart from everything else, full control too.
    pub new_in: BTreeSet<String>,
    /// Folders whose files may go to the guest's computer, for a job there. Said apart from everything else.
    pub lend: BTreeSet<String>,
    /// The key of the guest all of this was said about. For somebody else it starts from nothing.
    pub whose: Option<String>,
    /// They see how much of the owner's week is used.
    pub limits: bool,
    /// They may write in ChatGPT sessions, which run on the owner's own OpenAI account. Until the owner says so they only read there,
    /// whatever is said about the session, full control and trust too.
    pub chatgpt: bool,
    /// Who the private ones are (program, when it was made): one that gets another name stays private.
    pub ids: BTreeMap<String, Id>,
    /// The conversations of the private ones, and the name each had: one that is ended and opened again under another name stays private.
    pub talks: BTreeMap<String, String>,
    /// Not private, the owner said, about this program (`ids`), wherever it comes from, while it is in these conversations: another private
    /// session can have one of them, a fork.
    pub opened: Vec<(Id, BTreeSet<String>)>,
    /// Which conversation these go on with isn't known yet, so it can be a private one: not there until it is.
    #[serde(skip)]
    pub unsure: BTreeSet<String>,
}

/// A session's program: its number, and when the session was made.
type Id = (u32, u64);
fn id(s: &SessionInfo) -> Option<Id> {
    s.pid.map(|p| (p, s.created))
}

/// The conversation it is in: until its hooks tell, the one it was started with. Not the one that a fork comes from.
fn mine(t: &live::Talk) -> BTreeSet<String> {
    match &t.now { Some(n) => [n.clone()].into(), None if t.fork => BTreeSet::new(), None => t.from.iter().cloned().collect() }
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

    pub fn trusts(&self, now: u64) -> bool {
        self.is_on(now) && self.trust.as_ref().is_some_and(|t| self.whose.as_ref() == Some(&t.key) && t.until.is_none_or(|u| now < u))
    }

    /// Everything the guest may do in this session now. Empty: for them it isn't there.
    pub fn of(&self, s: &SessionInfo, prefs: &SessionPrefs, now: u64) -> BTreeSet<Can> {
        let mut can = self.given(s, prefs, now);
        if self.account_shut(s) { can.retain(|c| ![Write, Answer, Approve].contains(c)); }
        can
    }

    /// Would what they write there run on an account of the owner's that isn't open to them?
    pub fn account_shut(&self, s: &SessionInfo) -> bool {
        !self.chatgpt && Agent::of(&s.argv) == Agent::ChatGPT
    }

    fn given(&self, s: &SessionInfo, prefs: &SessionPrefs, now: u64) -> BTreeSet<Can> {
        if !self.is_on(now) || s.status == Status::Exited || self.private.contains(&s.name) || self.unsure.contains(&s.name) {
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
    pub fn follow(&mut self, all: &[SessionInfo], records: &HashMap<String, HookRecord>) -> bool {
        let was = (self.private.clone(), self.ids.clone(), self.talks.clone(), self.opened.clone());
        // A program that is gone: its number can become another's. Its conversations stay.
        self.ids.retain(|_, i| all.iter().any(|s| id(s) == Some(*i)));
        self.opened.retain(|(i, _)| all.iter().any(|s| id(s) == Some(*i)));
        self.unsure.clear();
        for s in all {
            let (me, t) = (id(s), live::talk(&s.argv, live::record_for(records, s)));
            let opened = self.opened.iter().find(|(i, _)| Some(*i) == me).map(|(_, o)| o);
            let same = me.is_some() && self.ids.values().any(|i| Some(*i) == me);
            let now = t.now.as_ref().is_some_and(|n| self.talks.contains_key(n) && opened.is_none_or(|o| !o.contains(n)));
            let from = opened.is_none() && t.from.iter().any(|f| self.talks.contains_key(f));
            let open = opened.is_none() && t.open && !self.private.is_empty();
            // A fork never tells which one it comes from: private until the owner says otherwise.
            if same || now || from || (open && t.fork && t.now.is_some()) { self.private.insert(s.name.clone()); }
            if !self.private.contains(&s.name) {
                if open && t.now.is_none() { self.unsure.insert(s.name.clone()); }
                continue;
            }
            if let Some(me) = me { self.ids.insert(s.name.clone(), me); }
            for c in mine(&t) { self.talks.insert(c, s.name.clone()); }
        }
        was != (self.private.clone(), self.ids.clone(), self.talks.clone(), self.opened.clone())
    }

    /// The owner says that it isn't private any more: this program, under every name it had, and the conversation it is in. Others that were
    /// private under the same name, or that it comes from, stay so. One that doesn't run: everything that had the name.
    pub fn open_up(&mut self, name: &str, all: &[SessionInfo], records: &HashMap<String, HookRecord>) {
        let s = all.iter().find(|s| s.name == name && s.status != Status::Exited);
        let me = s.and_then(id);
        let names: BTreeSet<String> = self.ids.iter().filter(|(_, i)| me == Some(**i)).map(|(n, _)| n.clone()).chain([name.into()]).collect();
        self.private.retain(|n| !names.contains(n));
        self.ids.retain(|n, _| !names.contains(n));
        let Some(s) = s else { return self.talks.retain(|_, n| n != name) };
        let its = mine(&live::talk(&s.argv, live::record_for(records, s)));
        self.talks.retain(|t, _| !its.contains(t));
        if let Some(me) = me {
            self.opened.retain(|(i, _)| *i != me);
            self.opened.push((me, its));
        }
    }

    /// The owner says that it is private.
    pub fn close(&mut self, name: String, all: &[SessionInfo]) {
        let me = all.iter().find(|s| s.name == name).and_then(id);
        self.opened.retain(|(i, _)| Some(*i) != me);
        self.private.insert(name);
    }

    /// The one place that says yes.
    pub fn may<'a>(&self, all: &'a [SessionInfo], prefs: &SessionPrefs, name: &str, what: Can, now: u64) -> Result<&'a SessionInfo, &'static str> {
        let s = all.iter().find(|s| s.name == name).ok_or(NOT_SHARED)?;
        let can = self.of(s, prefs, now);
        match what {
            _ if can.is_empty() => Err(NOT_SHARED),
            _ if can.contains(&what) => Ok(s),
            Write | Answer | Approve if self.account_shut(s) => Err("the owner hasn't opened ChatGPT sessions for you: you can read there"),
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
        let none = HashMap::new();
        assert!(r.follow(&all, &none) && !r.follow(&all, &none));
        all[0].name = "z".into();
        assert!(r.follow(&all, &none));
        assert_eq!(r.may(&all, &p, "z", See, 0), Err(NOT_SHARED), "still private");
        assert!(r.may(&all, &p, "y", See, 0).is_ok());
    }

    #[test]
    fn private_is_the_conversation() {
        const T: &str = "11111111-1111-1111-1111-111111111111";
        let start = |name: &str, pid: u32, argv: &[&str]| SessionInfo { pid: Some(pid), argv: argv.iter().map(|a| a.to_string()).collect(), ..s(name, "/p/x") };
        let tells = |pid: u32, id: &str| HashMap::from([(format!("r{pid}"), HookRecord { pids: vec![pid], session_id: Some(id.into()), ..Default::default() })]);
        let none = HashMap::new();
        let mut r = Rights { on: true, full_until: Some(100), private: ["sec".to_string()].into(), ..Default::default() };
        r.follow(&[start("sec", 7, &["claude"])], &tells(7, T));
        let sees = |r: &Rights, s: &SessionInfo| !r.of(s, &prefs(), 0).is_empty();
        for (n, argv) in [("a", &["claude", "--resume", T][..]), ("b", &["claude", "--fork-session", "-r", T]), ("c", &["claude", "--resume=11111111-1111-1111-1111-111111111111"])] {
            let (mut r, x) = (r.clone(), start(n, 8, argv));
            assert!(r.follow(std::slice::from_ref(&x), &none) && !sees(&r, &x), "{argv:?}");
            // Its fork's own conversation is private from then on.
            r.follow(std::slice::from_ref(&x), &tells(8, "new"));
            assert!(r.talks.contains_key("new"));
            r.open_up(n, std::slice::from_ref(&x), &none);
            r.follow(std::slice::from_ref(&x), &none);
            assert!(sees(&r, &x), "the owner says so: {argv:?}");
            // Only this one, and only while it is in it: not the one that a fork comes from.
            if n == "b" {
                r.follow(std::slice::from_ref(&x), &tells(8, T));
                assert!(!sees(&r, &x), "chosen inside its fork");
                let y = start("back", 11, &["claude", "--resume", T]);
                r.follow(std::slice::from_ref(&y), &none);
                assert!(!sees(&r, &y), "opened again");
            }
        }
        // Chosen inside another session.
        let x = start("open", 9, &["claude"]);
        let mut o = r.clone();
        o.follow(std::slice::from_ref(&x), &tells(9, "other"));
        assert!(sees(&o, &x));
        o.follow(std::slice::from_ref(&x), &tells(9, T));
        assert!(!sees(&o, &x));
        // "The last one": not there until it is known which that is.
        for argv in [&["claude", "--continue"][..], &["claude", "-r"], &["claude", "--resume", "my taxes"]] {
            let (mut r, x) = (r.clone(), start("d", 10, argv));
            r.follow(std::slice::from_ref(&x), &none);
            assert!(!sees(&r, &x), "{argv:?}");
            r.follow(std::slice::from_ref(&x), &tells(10, "other"));
            assert!(sees(&r, &x), "{argv:?}");
        }
        // The last one of a fork is never told.
        let (mut f, x) = (r.clone(), start("e", 12, &["claude", "-c", "--fork-session"]));
        f.follow(std::slice::from_ref(&x), &tells(12, "e1"));
        assert!(!sees(&f, &x));
        f.open_up("e", std::slice::from_ref(&x), &tells(12, "e1"));
        f.follow(std::slice::from_ref(&x), &tells(12, "e1"));
        assert!(sees(&f, &x));
        // Another program's flag, and a public one with a private fork.
        let (x, y) = (start("sh", 13, &["sh", "-c", "sleep 9"]), start("pub", 14, &["claude", "--resume", "44444444-1111-1111-1111-111111111111"]));
        let fork = start("sec", 15, &["claude", "--fork-session", "--resume", "44444444-1111-1111-1111-111111111111"]);
        f.follow(&[x.clone(), y.clone(), fork.clone()], &tells(15, "f1"));
        assert!(sees(&f, &x) && sees(&f, &y) && !sees(&f, &fork));
        // A new one under the old private name is opened up: the old conversation stays private.
        let (mut f, x) = (r.clone(), start("sec", 16, &["claude"]));
        f.follow(std::slice::from_ref(&x), &tells(16, "n"));
        assert!(!sees(&f, &x));
        f.open_up("sec", std::slice::from_ref(&x), &tells(16, "n"));
        f.follow(std::slice::from_ref(&x), &tells(16, "n"));
        let y = start("old", 17, &["claude", "--resume", T]);
        assert!(sees(&f, &x));
        f.follow(&[x, y.clone()], &tells(16, "n"));
        assert!(!sees(&f, &y));
        // Renamed, then opened up in one go.
        let x = start("tax", 7, &["claude"]);
        r.follow(std::slice::from_ref(&x), &tells(7, T));
        r.open_up("tax", std::slice::from_ref(&x), &tells(7, T));
        r.follow(std::slice::from_ref(&x), &tells(7, T));
        assert!(sees(&r, &x) && r.private.is_empty() && r.talks.is_empty());
    }

    #[test]
    fn trusted_for_a_time_and_for_one() {
        let mut r = Rights { on: true, whose: Some("k".into()), trust: Some(Trust { key: "k".into(), until: Some(10) }), ..Default::default() };
        assert!(r.trusts(9) && !r.trusts(10));
        r.trust = Some(Trust { key: "k".into(), until: None });
        assert!(r.trusts(99));
        assert!(!Rights { on: false, ..r.clone() }.trusts(9) && !Rights { whose: Some("j".into()), ..r.clone() }.trusts(9) && !Rights { whose: None, ..r }.trusts(9));
    }

    #[test]
    fn chatgpt_sessions_are_only_read_until_the_owner_opens_them() {
        let (all, p) = ([SessionInfo { argv: Agent::ChatGPT.argv(None), ..s("a", "/a") }, s("b", "/b")], prefs());
        let mut r = Rights { on: true, full_until: Some(100), ..Default::default() };
        assert_eq!(r.of(&all[0], &p, 1), [See, Run, Files, Pages].into(), "full control doesn't open the owner's account");
        assert!(r.may(&all, &p, "a", Write, 1).unwrap_err().contains("ChatGPT") && r.may(&all, &p, "b", Write, 1).is_ok());
        r.chatgpt = true;
        assert_eq!(r.of(&all[0], &p, 1), ALL.into());
        r.full_until = None;
        assert!(r.of(&all[0], &p, 1).is_empty(), "the switch shares nothing by itself");
        assert!(!serde_json::from_str::<Rights>("{\"on\":true}").unwrap().chatgpt, "off for everybody who had Marigold before");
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
