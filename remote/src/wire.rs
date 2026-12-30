//! What the two sides say to each other: one JSON line each. What a guest can ask for is all here, and nothing else exists.
use anyhow::{Result, bail};
use iroh::endpoint::{RecvStream, SendStream};
use iroh::EndpointId;
pub use iroh::SecretKey;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::path::Path;

pub const ALPN: &[u8] = b"marigold/remote/1";
/// A guest's line is never longer (a picture); the owner's can be.
pub const GUEST_LINE: usize = 6 * 1024 * 1024;
pub const OWNER_LINE: usize = 12 * 1024 * 1024;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum Ask {
    /// This chat from now on. `n`: which time, so an answer to an older one is known.
    Open { name: String, n: u64 },
    Do { id: u64, name: String, what: Act },
    /// A session of their own in one of the projects; gives back its name.
    New { id: u64, project: String, name: String },
    /// They would like to be allowed this in a session they see.
    Wish { id: u64, name: String, what: crate::can::Can },
    /// How their computer helps, or not. Nothing is asked with it.
    Lend { id: u64, lend: Value },
    Here {},
}

/// Always in one session, by its name.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum Act {
    /// `now`: with what waits in its queue, and not when its turn ends. Without words: only what waits there.
    Say { text: String, /** What `picture` gave back. */ #[serde(default)] pics: Vec<String>, #[serde(default)] now: bool },
    /// Base64.
    Picture { data: String },
    /// `text`: the question they saw. `key`, `label`: the choice; a menu without numbers has no keys.
    Answer { text: String, key: String, label: String },
    /// `label`: the choice that is a field, where there are others to choose.
    AnswerText { text: String, answer: String, #[serde(default, skip_serializing_if = "Option::is_none")] label: Option<String> },
    Interrupt {},
    /// "helper", "flow" or "job"
    Stop { what: String, of: String },
    HelperSay { of: String, text: String },
    HelperChat { of: String, fresh: bool },
    Output { of: String },
    File { path: String },
    /// The whole file, to keep.
    Get { path: String },
    Mode { to: Calm },
    /// Again from its own conversation, in Manual.
    Restart {},
}

/// The modes a guest can put a session in, and never a freer one than the owner did.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Calm { Plan, Manual, Edits }

/// The first line of a stream of its own: which page. After it comes what the browser asked.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PageAsk {
    pub name: String,
    pub port: u16,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Tell {
    /// The owner hasn't let them in yet.
    Wait {},
    /// `rows`, `projects`: as Marigold's page takes them, each row with `can`.
    List { list: Value },
    /// A `ChatEvent` of the page.
    Chat { n: u64, chat: Value },
    Question { n: u64, question: Value },
    Mode { n: u64, mode: Option<String> },
    Done { id: u64, ok: Option<Value>, error: Option<String> },
    /// Sharing was switched off, or this guest was sent away.
    Over {},
    Here {},
}

pub fn bytes(base64: &str) -> Result<Vec<u8>> {
    Ok(base64::Engine::decode(&base64::prelude::BASE64_STANDARD, base64)?)
}

pub async fn write<T: Serialize>(tx: &mut SendStream, v: &T) -> Result<()> {
    let mut b = serde_json::to_vec(v)?;
    b.push(b'\n');
    tx.write_all(&b).await?;
    Ok(())
}

pub struct Lines {
    rx: RecvStream,
    have: Vec<u8>,
    seen: usize,
    most: usize,
    /// When anything came, also half a line.
    pub heard: std::time::Instant,
}

impl Lines {
    pub fn new(rx: RecvStream, most: usize) -> Self {
        Lines { rx, have: Vec::new(), seen: 0, most, heard: std::time::Instant::now() }
    }

    /// The next line; safe to drop while it waits.
    pub async fn next(&mut self) -> Result<Vec<u8>> {
        loop {
            if let Some(i) = self.have[self.seen..].iter().position(|b| *b == b'\n') {
                let mut line: Vec<u8> = self.have.drain(..=self.seen + i).collect();
                self.seen = 0;
                line.pop();
                return Ok(line);
            }
            self.seen = self.have.len();
            if self.have.len() > self.most {
                bail!("a line that is too long");
            }
            let mut b = [0u8; 16 * 1024];
            match self.rx.read(&mut b).await? {
                Some(n) => {
                    self.have.extend(&b[..n]);
                    self.heard = std::time::Instant::now();
                }
                None => bail!("closed"),
            }
        }
    }
}

/// The same four words on both screens, when it is the same two computers.
pub fn words(owner: &EndpointId, guest: &EndpointId) -> String {
    let (c, v) = (b"bdfghjklmnprstvz", b"aeiu");
    let mut h: [u64; 2] = [0xcbf29ce484222325, 0x9e3779b97f4a7c15];
    // Both keys are uniform, and whoever makes one to fit has to find it: mixed well enough for a look by eye.
    for round in 0..4 {
        for b in owner.as_bytes().iter().chain(guest.as_bytes()) {
            for (i, x) in h.iter_mut().enumerate() {
                *x = (*x ^ (*b as u64 + round + i as u64)).wrapping_mul(0x100000001b3).rotate_left(23);
            }
        }
    }
    let mut n = h[0] ^ h[1];
    let mut take = |s: &[u8]| {
        let l = s[(n % s.len() as u64) as usize] as char;
        n /= s.len() as u64;
        l
    };
    (0..4).map(|_| [take(c), take(v), take(c), take(v)].iter().collect::<String>()).collect::<Vec<_>>().join(" ")
}

/// The owner's address as it is sent to the guest, and read again from whatever they pasted.
pub fn invite(id: &EndpointId) -> String {
    format!("marigold-{id}")
}

pub fn invited(pasted: &str) -> Option<EndpointId> {
    pasted.split(|c: char| !c.is_ascii_alphanumeric()).find(|w| w.len() == 64)?.to_ascii_lowercase().parse().ok()
}

pub fn new_key() -> SecretKey {
    SecretKey::generate()
}

pub fn key_of(b: &[u8]) -> Option<SecretKey> {
    Some(SecretKey::from_bytes(b.try_into().ok()?))
}

/// This computer's key: made once, readable only by its user.
pub fn key(path: &Path) -> Result<SecretKey> {
    if let Ok(b) = std::fs::read(path) {
        let Ok(b) = <[u8; 32]>::try_from(b.as_slice()) else { bail!("{} is no key", path.display()) };
        return Ok(SecretKey::from_bytes(&b));
    }
    if let Some(d) = path.parent() {
        std::fs::create_dir_all(d)?;
    }
    let k = SecretKey::generate();
    let mut o = std::fs::OpenOptions::new();
    o.write(true).create_new(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut o, 0o600);
    std::io::Write::write_all(&mut o.open(path)?, &k.to_bytes())?;
    Ok(k)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_guest_can_ask_for_what_is_listed_and_no_more() {
        for l in [
            r#"{"kill":{"name":"a"}}"#,
            r#"{"open":{"name":"a","n":1,"path":"/etc"}}"#,
            r#"{"do":{"id":1,"name":"a","what":{"input":{"text":"x","enter":false}}}}"#,
            r#"{"do":{"id":1,"name":"a","what":{"say":{"text":"x","raw":true}}}}"#,
            r#"{"do":{"id":1,"name":"a","what":{"mode":{"to":"bypass"}}}}"#,
            r#"{"new":{"id":1,"project":"P","name":"a","folder":"/etc"}}"#,
            r#"{"do":{"id":1,"name":"a","what":{"restart":{"mode":"auto"}}}}"#,
            r#"{"do":{"id":1,"name":"a","what":{"mode":{"to":"auto"}}}}"#,
            r#""list""#,
        ] {
            assert!(serde_json::from_str::<Ask>(l).is_err(), "{l}");
        }
        assert!(serde_json::from_str::<Ask>(r#"{"do":{"id":1,"name":"a","what":{"say":{"text":"x"}}}}"#).is_ok());
    }

    #[test]
    fn an_invitation_is_found_in_what_was_pasted() {
        let id = SecretKey::generate().public();
        assert_eq!(invited(&format!("  here: {} \n", invite(&id))), Some(id));
        for t in ["", "marigold-", "marigold-1234", &"z".repeat(64)] { assert_eq!(invited(t), None, "{t}"); }
        let (a, b) = (SecretKey::generate().public(), SecretKey::generate().public());
        assert_ne!(words(&id, &a), words(&id, &b));
        assert_eq!(words(&id, &a).split(' ').count(), 4);
    }
}
