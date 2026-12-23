//! What goes over the line for a job on the guest's computer: a letter, a length, and that many bytes. Each side takes only the
//! letters it waits for, and nothing longer than it says here.
use anyhow::{Result, bail};
use serde::{Deserialize, Serialize};
use std::io::{Read, Write};

/// The list of files is the longest.
pub const MOST: usize = 8 << 20;
pub const PIECE: usize = 64 << 10;

/// First: what would run. The guest's own program decides by it, and hands this very one on.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Job {
    pub project: String,
    pub command: Vec<String>,
    /// Files or folders to send back when it is over.
    pub get: Vec<String>,
    /// The session that asks.
    pub by: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct One {
    /// Below the project's folder, with "/".
    pub p: String,
    pub s: u64,
    pub h: String,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub x: bool,
}

/// The guest's own limits, from their program to their Linux.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Limits {
    /// Whose jobs these are: each owner has a folder of their own.
    pub owner: String,
    pub cores: u32,
    pub memory_gb: u32,
    pub disk_gb: u32,
    pub minutes: u32,
    /// In a space of its own. Never changed to "no" by itself.
    pub apart: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct End {
    /// The command's own. None: it was stopped, or never ran.
    pub code: Option<i32>,
    #[serde(default)]
    pub why: Option<String>,
    /// It never began.
    #[serde(default)]
    pub no: bool,
}

/// At most this many files, this big, all together.
pub const FILES: usize = 20_000;
pub const ALL: u64 = 400 << 20;
/// The same for what comes back.
pub const BACK_FILES: usize = 2_000;
pub const BACK: u64 = 20 << 20;

/// A plain path below a folder, for Linux and Windows both.
pub fn plain(p: &str) -> bool {
    !p.is_empty() && p.len() < 1000 && !p.chars().any(|c| c.is_control() || c == '\\') && p.split('/').all(|c| !matches!(c, "" | "." | "..") && c.len() < 255)
}

pub fn list(files: &[One]) -> Result<()> {
    if files.len() > FILES { bail!("too many files ({}; {FILES} is the most)", files.len()) }
    let mut all = 0u64;
    for f in files {
        if !plain(&f.p) { bail!("a file's name leads out of the folder") }
        if f.h.len() != 64 { bail!("not a list of files") }
        all = all.saturating_add(f.s);
    }
    if all > ALL { bail!("too big ({} MB; {} is the most)", all >> 20, ALL >> 20) }
    Ok(())
}

pub fn frame(kind: u8, data: &[u8]) -> Vec<u8> {
    let mut b = Vec::with_capacity(data.len() + 5);
    b.push(kind);
    b.extend((data.len() as u32).to_le_bytes());
    b.extend(data);
    b
}

pub fn json<T: Serialize>(kind: u8, v: &T) -> Vec<u8> {
    frame(kind, &serde_json::to_vec(v).unwrap_or_default())
}

pub fn put(w: &mut impl Write, frame: &[u8]) -> std::io::Result<()> {
    w.write_all(frame)?;
    w.flush()
}

fn head(h: [u8; 5]) -> Result<(u8, usize)> {
    let n = u32::from_le_bytes([h[1], h[2], h[3], h[4]]) as usize;
    if n > MOST { bail!("too long") }
    Ok((h[0], n))
}

/// None: the other side is gone.
pub fn take(r: &mut impl Read) -> Result<Option<(u8, Vec<u8>)>> {
    let mut h = [0u8; 5];
    if let Err(e) = r.read_exact(&mut h) {
        return if e.kind() == std::io::ErrorKind::UnexpectedEof { Ok(None) } else { Err(e.into()) };
    }
    let (kind, n) = head(h)?;
    let mut b = vec![0; n];
    r.read_exact(&mut b)?;
    Ok(Some((kind, b)))
}

/// The same; not to be dropped half way.
pub async fn next(r: &mut (impl tokio::io::AsyncRead + Unpin)) -> Result<(u8, Vec<u8>)> {
    use tokio::io::AsyncReadExt;
    let mut h = [0u8; 5];
    r.read_exact(&mut h).await?;
    let (kind, n) = head(h)?;
    let mut b = vec![0; n];
    r.read_exact(&mut b).await?;
    Ok((kind, b))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_path_stays_below_its_folder() {
        for p in ["a", "src/a b.rs", ".github/x.yml", "ملف.txt"] { assert!(plain(p), "{p}"); }
        for p in ["", "/etc/x", "../x", "a/../../x", "a//b", "./a", "a/", "a\\b", "a\nb", &"x".repeat(300)] { assert!(!plain(p), "{p:?}"); }
        let one = |p: &str, s| One { p: p.into(), s, h: "0".repeat(64), x: false };
        assert!(list(&[one("a", 5)]).is_ok());
        assert!(list(&[one("a", u64::MAX), one("b", u64::MAX)]).is_err());
        assert!(list(&[one("../a", 5)]).is_err());
        assert!(list(&vec![one("a", 0); FILES + 1]).is_err());
    }

    #[test]
    fn frames_go_and_come() {
        let mut all = frame(b'O', b"hi");
        all.extend(json(b'X', &End { code: Some(3), ..Default::default() }));
        let mut r = &all[..];
        assert_eq!(take(&mut r).unwrap(), Some((b'O', b"hi".to_vec())));
        assert_eq!(serde_json::from_slice::<End>(&take(&mut r).unwrap().unwrap().1).unwrap().code, Some(3));
        assert_eq!(take(&mut r).unwrap(), None);
        assert!(take(&mut &[b'O', 255, 255, 255, 255][..]).is_err());
    }
}
