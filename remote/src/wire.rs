//! What the two sides say to each other: one JSON line each. The guest can ask for three things and no more.
use anyhow::{Result, bail};
use iroh::endpoint::{RecvStream, SendStream};
use iroh::{EndpointId, SecretKey};
use serde::{Deserialize, Serialize};
use std::path::Path;

pub const ALPN: &[u8] = b"marigold/remote/0";
/// A guest's line is never longer; the owner's can be.
pub const GUEST_LINE: usize = 32 * 1024;
pub const OWNER_LINE: usize = 4 * 1024 * 1024;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum Ask {
    Open { name: String },
    Say { name: String, text: String, id: u64 },
    Here {},
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Row {
    pub name: String,
    pub write: bool,
    pub status: String,
    pub doing: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Said {
    /// owner, guest or agent
    pub who: String,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Tell {
    Wait {},
    List { rows: Vec<Row> },
    /// From `from` on, these replace everything.
    Chat { name: String, from: usize, items: Vec<Said> },
    Sent { id: u64, error: Option<String> },
    Here {},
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
    most: usize,
}

impl Lines {
    pub fn new(rx: RecvStream, most: usize) -> Self {
        Lines { rx, have: Vec::new(), most }
    }

    /// The next line; safe to drop while it waits.
    pub async fn next(&mut self) -> Result<Vec<u8>> {
        loop {
            if let Some(i) = self.have.iter().position(|b| *b == b'\n') {
                let mut line: Vec<u8> = self.have.drain(..=i).collect();
                line.pop();
                return Ok(line);
            }
            if self.have.len() > self.most {
                bail!("a line that is too long");
            }
            let mut b = [0u8; 16 * 1024];
            match self.rx.read(&mut b).await? {
                Some(n) => self.have.extend(&b[..n]),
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
