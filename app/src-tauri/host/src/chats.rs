//! The chats that were read already, kept: going back to a session shows it at once, and only what was written since
//! has to be read. Reading a long one through `\\wsl.localhost` takes a second or more.

use marigold_core::chat::Tail;
use std::path::Path;

/// So many are kept; the one that was looked at longest ago makes room.
pub const KEPT: usize = 12;

/// Which reading of a file (it is read anew from further back, or after it was dropped), and how many updates of it went out.
/// A page that has this one has all of it.
pub type Stamp = (u64, u64);

#[derive(Default)]
pub struct Chats {
    tails: Vec<(u64, Tail)>,
    last: u64,
}

impl Chats {
    pub fn has(&self, path: &Path) -> bool {
        self.tails.iter().any(|(_, t)| t.path() == path)
    }

    pub fn full(&self) -> bool {
        self.tails.len() >= KEPT
    }

    /// Kept, but with too little in it.
    pub fn is_short(&self, path: &Path) -> bool {
        self.tails.iter().any(|(_, t)| t.path() == path && t.is_short())
    }

    /// In place of an older reading of the same file.
    pub fn put(&mut self, tail: Tail) {
        self.last += 1;
        self.tails.retain(|(_, t)| t.path() != tail.path());
        self.tails.truncate(KEPT - 1);
        self.tails.insert(0, (self.last, tail));
    }

    /// Read ahead: it doesn't push out one that was looked at.
    pub fn put_ahead(&mut self, tail: Tail) {
        if self.has(tail.path()) || self.full() {
            return;
        }
        self.last += 1;
        self.tails.push((self.last, tail));
    }

    pub fn get(&mut self, path: &Path) -> Option<(u64, &mut Tail)> {
        let i = self.tails.iter().position(|(_, t)| t.path() == path)?;
        let it = self.tails.remove(i);
        self.tails.insert(0, it);
        self.tails.first_mut().map(|(id, t)| (*id, t))
    }

    /// Somebody turns to this chat and has `have` of it: the next poll gives the rest, or all of it.
    pub fn turn_to(&mut self, path: &Path, have: Option<Stamp>) {
        let Some((id, t)) = self.get(path) else { return };
        t.catch_up();
        if have == Some((id, t.given())) { t.resume() } else { t.again() }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn said(text: &str) -> String {
        format!("{}\n", serde_json::json!({ "type": "user", "uuid": text, "timestamp": "2026-12-21T10:00:00Z", "message": { "role": "user", "content": text } }))
    }

    #[test]
    fn going_back_gives_only_what_is_new() {
        let dir = std::env::temp_dir().join(format!("chats-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("a.jsonl");
        std::fs::write(&path, said("one") + &said("two")).unwrap();
        let mut c = Chats::default();
        c.put(Tail::quick(path.clone()));
        assert!(c.has(&path) && !c.is_short(&path));
        c.turn_to(&path, None);
        let (id, t) = c.get(&path).unwrap();
        let u = t.poll().unwrap();
        assert_eq!((u.from, u.items.len()), (0, 2));
        let have = (id, t.given());

        // Something is said while another session is shown.
        std::fs::File::options().append(true).open(&path).unwrap().write_all(said("three").as_bytes()).unwrap();
        c.turn_to(&path, Some(have));
        let (_, t) = c.get(&path).unwrap();
        let u = t.poll().unwrap();
        assert_eq!((u.from, u.items.len()), (2, 1));
        assert!(t.poll().is_none());
        let have = (id, t.given());

        // Nothing new: it still answers, so the page knows that this is all.
        c.turn_to(&path, Some(have));
        let u = c.get(&path).unwrap().1.poll().unwrap();
        assert_eq!((u.from, u.items.len()), (3, 0));

        // One update got lost, or the file was read anew: all of it.
        c.turn_to(&path, Some(have));
        assert_eq!(c.get(&path).unwrap().1.poll().unwrap().from, 0);
        let have = (id, c.get(&path).unwrap().1.given());
        c.put(Tail::recent(path.clone()));
        c.turn_to(&path, Some(have));
        assert_eq!(c.get(&path).unwrap().1.poll().unwrap().items.len(), 3);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn the_oldest_makes_room_and_reading_ahead_pushes_nobody_out() {
        let mut c = Chats::default();
        for i in 0..KEPT + 1 {
            c.put(Tail::quick(format!("/nowhere/{i}").into()));
        }
        assert!(c.full() && !c.has(Path::new("/nowhere/0")) && c.has(Path::new("/nowhere/1")));
        c.put_ahead(Tail::quick("/nowhere/new".into()));
        assert!(!c.has(Path::new("/nowhere/new")));
    }
}
