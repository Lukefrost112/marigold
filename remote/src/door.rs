//! The guest's end of a page: a door on this computer that only this computer's browser can use, and the way from there to the owner.
use crate::wire::PageAsk;
use anyhow::{Context, Result, bail};
use flate2::{Decompress, FlushDecompress};
use iroh::endpoint::Connection;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};

/// A name of its own, so that the page gets no cookies of other things on this computer. Browsers take it to this computer by themselves.
const HOST: &str = "page.marigold.localhost";

pub struct Doors {
    /// The line there is right now.
    pub line: Mutex<Option<Connection>>,
    open: Mutex<HashMap<(String, u16), u16>>,
    /// The parts of a page that never change; the line is narrow.
    keep: PathBuf,
}

impl Doors {
    pub fn new(keep: PathBuf) -> Self {
        Doors { line: Mutex::default(), open: Mutex::default(), keep }
    }

    /// The address of a page. The door stays as long as the guest does.
    pub async fn open(self: &Arc<Self>, name: String, port: u16) -> Result<String> {
        let known = self.open.lock().unwrap().get(&(name.clone(), port)).copied();
        let here = match known {
            Some(p) => p,
            None => {
                let l = match TcpListener::bind(("127.0.0.1", port)).await { Ok(l) => l, Err(_) => TcpListener::bind(("127.0.0.1", 0)).await? };
                let here = l.local_addr()?.port();
                self.open.lock().unwrap().insert((name.clone(), port), here);
                let (me, ask) = (self.clone(), PageAsk { name, port });
                tokio::spawn(async move {
                    while let Ok((c, _)) = l.accept().await {
                        let (me, ask) = (me.clone(), ask.clone());
                        tokio::spawn(async move { let _ = me.one(c, ask, here).await; });
                    }
                });
                here
            }
        };
        Ok(format!("http://{HOST}:{here}/"))
    }

    async fn one(&self, mut c: TcpStream, ask: PageAsk, here: u16) -> Result<()> {
        let mut have = Vec::new();
        let end = tokio::time::timeout(Duration::from_secs(20), async {
            loop {
                if let Some(e) = have.windows(4).position(|w| w == b"\r\n\r\n") { return Ok(e) }
                if have.len() > 60 * 1024 { bail!("too long") }
                let mut b = [0u8; 8192];
                let n = c.read(&mut b).await?;
                if n == 0 { bail!("ended") }
                have.extend(&b[..n]);
            }
        }).await??;
        let head = std::str::from_utf8(&have[..end])?.to_string();
        let get = |k: &str| head.split("\r\n").skip(1).filter_map(|l| l.split_once(':')).find(|(n, _)| n.trim().eq_ignore_ascii_case(k)).map(|(_, v)| v.trim().to_string());
        // Another web page in the same browser must not answer a plan: neither under a name of its own nor from its own address.
        let own = format!("{HOST}:{here}");
        if get("host").as_deref() != Some(&own) || get("origin").is_some_and(|o| o != format!("http://{own}")) || get("sec-fetch-site").is_some_and(|s| s == "cross-site" && !head.starts_with("GET / ")) {
            return Ok(c.write_all(b"HTTP/1.1 403 Forbidden\r\nContent-Length: 0\r\nConnection: close\r\n\r\n").await?);
        }
        let path = head.strip_prefix("GET ").and_then(|h| h.split(' ').next()).unwrap_or("").to_string();
        let line = self.line.lock().unwrap().clone();
        let kept = self.file(line.as_ref(), &path);
        if let Some(b) = kept.as_ref().and_then(|f| std::fs::read(f).ok()) { return Ok(c.write_all(&b).await?); }
        let Some(line) = line else { return no_line(&mut c).await };
        let Ok((mut tx, mut rx)) = line.open_bi().await else { return no_line(&mut c).await };
        let mut first = serde_json::to_vec(&ask)?;
        first.push(b'\n');
        tx.write_all(&first).await?;
        // An owner who answers before all of it is there takes no more: their answer still counts.
        let _ = tx.write_all(&have).await;
        let mut z = Decompress::new(false);
        let (mut b, mut up) = (vec![0u8; 32 * 1024], [0u8; 16 * 1024]);
        let mut all = kept.is_some().then(Vec::new);
        let mut started = false;
        loop {
            tokio::select! {
                n = rx.read(&mut b) => match n {
                    Ok(Some(n)) => {
                        let out = stretch(&mut z, &b[..n])?;
                        if !started && out.starts_with(b"HTTP/1.1 410") { return gone(&mut c).await }
                        started |= !out.is_empty();
                        c.write_all(&out).await?;
                        if let Some(a) = &mut all { if a.len() + out.len() < 12_000_000 { a.extend(&out) } else { all = None } }
                    }
                    Ok(None) => break,
                    Err(_) => { if !started { let _ = no_line(&mut c).await; } break }
                },
                n = c.read(&mut up) => match n.unwrap_or(0) { 0 => break, n => { let _ = tx.write_all(&up[..n]).await; } },
            }
        }
        let _ = c.shutdown().await;
        if let (Some(f), Some(a)) = (kept, all.filter(|a| lasts(a))) { self.keep(&f, &a); }
        Ok(())
    }

    /// Where a part is kept, if it could be: its name has to say all there is to say.
    fn file(&self, line: Option<&Connection>, path: &str) -> Option<PathBuf> {
        let name = path.strip_prefix("/assets/")?;
        let plain = !name.is_empty() && name.len() < 120 && !name.starts_with('.') && name.bytes().all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b));
        if !plain { return None }
        Some(self.keep.join(line?.remote_id().to_string()).join(name))
    }

    fn keep(&self, f: &std::path::Path, b: &[u8]) {
        let Some(d) = f.parent() else { return };
        let size: u64 = std::fs::read_dir(d).into_iter().flatten().flatten().filter_map(|e| e.metadata().ok()).map(|m| m.len()).sum();
        if size > 80_000_000 { let _ = std::fs::remove_dir_all(d); }
        let part = f.with_extension(format!("part{}", std::process::id()));
        let _ = std::fs::create_dir_all(d).and_then(|_| std::fs::write(&part, b)).and_then(|_| std::fs::rename(&part, f));
    }
}

/// Whole, and its server says that it never changes.
fn lasts(r: &[u8]) -> bool {
    let Some(e) = r.windows(4).position(|w| w == b"\r\n\r\n") else { return false };
    let head = String::from_utf8_lossy(&r[..e]).to_ascii_lowercase();
    let long = head.split("\r\n").find_map(|l| l.strip_prefix("content-length:")?.trim().parse::<usize>().ok());
    head.starts_with("http/1.1 200") && head.contains("immutable") && long == Some(r.len() - e - 4)
}

fn stretch(z: &mut Decompress, b: &[u8]) -> Result<Vec<u8>> {
    let mut out = Vec::with_capacity(b.len() * 6 + 1024);
    let start = z.total_in();
    loop {
        let done = (z.total_in() - start) as usize;
        z.decompress_vec(&b[done..], &mut out, FlushDecompress::Sync).context("not readable")?;
        if (z.total_in() - start) as usize == b.len() && out.len() < out.capacity() { return Ok(out) }
        if out.len() > 60_000_000 { bail!("too much") }
        out.reserve(64 * 1024);
    }
}

async fn gone(c: &mut TcpStream) -> Result<()> {
    says(c, "410 Gone", "This page is closed", "It was answered, it ended, or it isn't shared any more. You can close this tab.").await
}

/// Not over: only out of reach for now. What was sent a moment ago may have arrived.
async fn no_line(c: &mut TcpStream) -> Result<()> {
    says(c, "503 Service Unavailable", "No connection right now", "Reload this page in a moment. If it stays like this, sharing was switched off. If you had just answered, look in Marigold first: it may have arrived.").await
}

async fn says(c: &mut TcpStream, status: &str, title: &str, text: &str) -> Result<()> {
    let t = format!("<!doctype html><meta charset=utf-8><title>{title}</title><body style=\"font:18px system-ui;max-width:32em;margin:20vh auto;padding:0 1em\"><h1 style=\"font-size:1.4em\">{title}</h1><p>{text}");
    Ok(c.write_all(format!("HTTP/1.1 {status}\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{t}", t.len()).as_bytes()).await?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_whole_parts_that_never_change_are_kept() {
        let r = |h: &str, b: &str| format!("HTTP/1.1 {h}\r\nContent-Length: 3\r\n\r\n{b}").into_bytes();
        assert!(lasts(&r("200 OK\r\nCache-Control: public, immutable", "abc")));
        assert!(!lasts(&r("200 OK\r\nCache-Control: public, immutable", "ab")));
        assert!(!lasts(&r("200 OK", "abc")));
        assert!(!lasts(&r("404 Not Found\r\nCache-Control: immutable", "abc")));
        let d = Doors::new("/x".into());
        for p in ["/assets/a.js", "/assets/../a", "/api/plan"] { assert!(d.file(None, p).is_none()); }
    }
}
