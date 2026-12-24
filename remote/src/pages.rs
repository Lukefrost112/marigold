//! Local web pages of a session on the guest's computer: a plan in Plannotator, or what a background command serves.
//!
//! The guest's browser talks to a door on their own computer ([`crate::door`]). Each request is a stream of its own here: who and which
//! page on the first line, then the request. Only ports that this session's own processes listen on are ever connected to.
use crate::rights::Can;
use crate::wire::PageAsk;
use anyhow::{Context, Result, bail};
use flate2::{Compress, Compression, FlushCompress};
use iroh::endpoint::{RecvStream, SendStream};
use marigold_core::proto::SessionInfo;
use marigold_core::remote;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::{BTreeSet, HashMap};
use std::io::{Read, Write};
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr, TcpStream};
use std::sync::Mutex;
use std::time::{Duration, Instant};
use tokio::io::{AsyncReadExt, AsyncWriteExt};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Page {
    pub port: u16,
    /// Plannotator: to be answered. Else whatever a background command serves.
    pub plan: bool,
    /// Where exactly it listens: another program can have the same port on another address of this computer.
    #[serde(skip)]
    at: Option<SocketAddr>,
}

impl Page {
    /// An answer to a plan is an answer; a page of a program can be anything, also a terminal.
    pub fn needs(&self) -> Can {
        if self.plan { Can::Answer } else { Can::Pages }
    }
}

/// The pages of a session that somebody with these rights may open. Looked for every two seconds at most.
pub fn of(s: &SessionInfo, can: &BTreeSet<Can>) -> Vec<Page> {
    static SEEN: Mutex<Option<HashMap<u32, (Instant, Vec<Page>)>>> = Mutex::new(None);
    if !can.contains(&Can::Answer) && !can.contains(&Can::Pages) { return vec![]; }
    let Some(pid) = s.pid else { return vec![] };
    let mut seen = SEEN.lock().unwrap_or_else(|e| e.into_inner());
    let seen = seen.get_or_insert_default();
    seen.retain(|_, (t, _)| t.elapsed() < Duration::from_secs(60));
    let fresh = seen.get(&pid).filter(|(t, _)| t.elapsed() < Duration::from_secs(2)).map(|(_, p)| p.clone());
    let all = fresh.unwrap_or_else(|| {
        let p = look(pid, &s.jobs.iter().filter(|j| j.ended.is_none()).filter_map(|j| j.pid).collect::<Vec<_>>());
        seen.insert(pid, (Instant::now(), p.clone()));
        p
    });
    all.into_iter().filter(|p| can.contains(&p.needs())).collect()
}

fn look(session: u32, jobs: &[u32]) -> Vec<Page> {
    static TRIED: Mutex<Option<HashMap<(u64, u16), (Instant, bool)>>> = Mutex::new(None);
    let ports = listening();
    let under_jobs: BTreeSet<u32> = below(jobs).into_iter().collect();
    let mut found = Vec::new();
    for pid in below(&[session]) {
        let plan = std::fs::read_link(format!("/proc/{pid}/exe")).is_ok_and(|e| e.file_name().is_some_and(|n| n.to_string_lossy().starts_with("plannotator")));
        // Not every program of a session: its tool servers can have pages about everything there is.
        if !plan && !under_jobs.contains(&pid) { continue }
        for f in std::fs::read_dir(format!("/proc/{pid}/fd")).into_iter().flatten().flatten() {
            let Ok(to) = std::fs::read_link(f.path()) else { continue };
            let Some(inode) = to.to_str().and_then(|t| t.strip_prefix("socket:[")?.strip_suffix(']')?.parse::<u64>().ok()) else { continue };
            let Some(&at) = ports.get(&inode) else { continue };
            let port = at.port();
            if found.iter().any(|p: &Page| p.port == port) { continue }
            let mut tried = TRIED.lock().unwrap_or_else(|e| e.into_inner());
            let tried = tried.get_or_insert_default();
            tried.retain(|(i, _), (t, yes)| ports.contains_key(i) && (*yes || t.elapsed() < Duration::from_secs(8)));
            let (_, yes) = *tried.entry((inode, port)).or_insert_with(|| (Instant::now(), is_page(at, plan)));
            if yes { found.push(Page { port, plan, at: Some(at) }) }
        }
    }
    found.sort_by_key(|p| (!p.plan, p.port));
    found
}

/// These processes and everything they started.
pub(crate) fn below(of: &[u32]) -> Vec<u32> {
    let mut all = of.to_vec();
    let mut i = 0;
    while i < all.len() && all.len() < 4000 {
        for t in std::fs::read_dir(format!("/proc/{}/task", all[i])).into_iter().flatten().flatten() {
            let c = std::fs::read_to_string(t.path().join("children")).unwrap_or_default();
            all.extend(c.split_whitespace().filter_map(|p| p.parse::<u32>().ok()));
        }
        i += 1;
    }
    all
}

/// Socket → where to reach it from this computer itself.
fn listening() -> HashMap<u64, SocketAddr> {
    let mut all = HashMap::new();
    for f in ["/proc/net/tcp", "/proc/net/tcp6"] {
        for l in std::fs::read_to_string(f).unwrap_or_default().lines().skip(1) {
            let w: Vec<&str> = l.split_whitespace().collect();
            if w.get(3) != Some(&"0A") { continue }
            if let (Some(at), Some(inode)) = (address(w[1]), w.get(9).and_then(|i| i.parse().ok())) { all.insert(inode, at); }
        }
    }
    all
}

/// "0100007F:1F90", as the kernel writes it: words of four bytes, each the wrong way round. Listening everywhere is listening here.
fn address(s: &str) -> Option<SocketAddr> {
    let (ip, port) = s.split_once(':')?;
    let port = u16::from_str_radix(port, 16).ok()?;
    let mut b = Vec::new();
    for i in (0..ip.len()).step_by(8) { b.extend(u32::from_str_radix(ip.get(i..i + 8)?, 16).ok()?.to_ne_bytes()); }
    let ip: IpAddr = match b.len() { 4 => Ipv4Addr::from(<[u8; 4]>::try_from(b).ok()?).into(), 16 => Ipv6Addr::from(<[u8; 16]>::try_from(b).ok()?).to_canonical(), _ => return None };
    let ip = match ip { IpAddr::V4(a) if a.is_unspecified() => Ipv4Addr::LOCALHOST.into(), IpAddr::V6(a) if a.is_unspecified() => Ipv6Addr::LOCALHOST.into(), a => a };
    Some((ip, port).into())
}

fn is_page(at: SocketAddr, plan: bool) -> bool {
    let port = at.port();
    let ask = || -> std::io::Result<String> {
        let mut c = TcpStream::connect_timeout(&at, Duration::from_millis(300))?;
        c.set_read_timeout(Some(Duration::from_millis(1500)))?;
        // In one piece: a quick server answers the first one and hangs up on the rest.
        let ask = format!("GET {} HTTP/1.1\r\nHost: localhost:{port}\r\nAccept: text/html\r\nConnection: close\r\n\r\n", if plan { "/api/plan" } else { "/" });
        c.write_all(ask.as_bytes())?;
        let mut b = Vec::new();
        let _ = c.take(8000).read_to_end(&mut b);
        Ok(String::from_utf8_lossy(&b).to_ascii_lowercase())
    };
    let Ok(a) = ask() else { return false };
    let head = a.split("\r\n\r\n").next().unwrap_or("");
    head.split_whitespace().nth(1) == Some("200") && if plan { head.contains("x-plannotator-server") || a.contains("\"plan\":") } else { head.contains("content-type: text/html") }
}

pub struct Head {
    pub method: String,
    pub path: String,
    pub lines: Vec<(String, String)>,
}

impl Head {
    pub fn read(text: &str) -> Option<Head> {
        let mut l = text.split("\r\n");
        let mut first = l.next()?.split(' ');
        let (method, path, version) = (first.next()?, first.next()?, first.next()?);
        if !version.starts_with("HTTP/1.") || !path.starts_with('/') || first.next().is_some() { return None }
        let lines = l.filter(|l| !l.is_empty()).map(|l| l.split_once(':').map(|(k, v)| (k.trim().to_ascii_lowercase(), v.trim().to_string()))).collect::<Option<Vec<_>>>()?;
        Some(Head { method: method.into(), path: path.into(), lines })
    }

    pub fn get(&self, k: &str) -> Option<&str> {
        self.lines.iter().find(|(n, _)| n == k).map(|(_, v)| v.as_str())
    }
}

/// What a guest may ask of Plannotator. Not: its AI, files by their path, settings, notes, "open in", its inbox.
fn plan_may(method: &str, path: &str) -> bool {
    let p = path.split('?').next().unwrap_or("");
    if p.contains("..") || p.contains('%') || p.contains("//") { return false }
    match method {
        "GET" | "HEAD" => ["/", "/favicon.ico", "/api/plan", "/api/plan/version", "/api/plan/versions", "/api/draft", "/api/external-annotations/stream"].contains(&p) || p.starts_with("/assets/"),
        "POST" => ["/api/approve", "/api/deny", "/api/feedback", "/api/exit", "/api/draft"].contains(&p),
        "DELETE" => p == "/api/draft",
        _ => false,
    }
}

/// An answer in Plannotator, as a guest may give it: their words say whose they are, and a yes to the plan is never a yes to all that follows.
fn plan_body(guest: &str, path: &str, body: &[u8]) -> Result<Vec<u8>> {
    let p = path.split('?').next().unwrap_or("");
    if p == "/api/draft" || p == "/api/exit" { return Ok(body.to_vec()) }
    let had: Value = if body.is_empty() { json!({}) } else { serde_json::from_slice(body)? };
    let mut now = json!({});
    for k in ["feedback", "annotations", "codeAnnotations", "draftGeneration", "serverSession"] {
        if let Some(v) = had.get(k) { now[k] = v.clone(); }
    }
    if let Some(f) = had["feedback"].as_str().filter(|f| !f.trim().is_empty()) {
        now["feedback"] = remote::typed(guest, f, false, remote::trusted().is_some()).context("there is nothing in it")?.into();
    }
    if p == "/api/approve" { now["permissionMode"] = "default".into(); }
    Ok(serde_json::to_vec(&now)?)
}

/// The plan as a guest gets it: without where things lie here, and with the mode settled, or the page asks them for one.
fn plan_told(answer: &[u8]) -> Option<Vec<u8>> {
    let e = answer.windows(4).position(|w| w == b"\r\n\r\n")? + 4;
    if !answer.starts_with(b"HTTP/1.1 200") { return Some(answer.to_vec()) }
    let mut v: Value = serde_json::from_slice(&answer[e..]).ok()?;
    let o = v.as_object_mut()?;
    for k in ["planPath", "projectRoot", "filePath", "sourceSave", "permissionMode"] { o.remove(k); }
    o.insert("sharingEnabled".into(), false.into());
    if let Some(c) = o.entry("serverConfig").or_insert_with(|| json!({})).as_object_mut() { c.insert("permissionMode".into(), "default".into()); }
    let b = serde_json::to_vec(&v).ok()?;
    let mut out = format!("HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nCache-Control: no-store\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", b.len()).into_bytes();
    out.extend(b);
    Some(out)
}

const MOST: usize = 4_000_000;

/// One request. `may`: is this page still theirs? Asked again while it lasts.
pub async fn serve(guest: String, mut tx: SendStream, mut rx: RecvStream, may: impl Fn(&PageAsk) -> Result<Page> + Clone + Send + Sync + 'static) -> Result<()> {
    let mut have = Vec::new();
    let end = |have: &Vec<u8>| {
        let l = have.iter().position(|b| *b == b'\n')?;
        have[l..].windows(4).position(|w| w == b"\r\n\r\n").map(|e| (l, l + e + 4))
    };
    let (l, e) = tokio::time::timeout(Duration::from_secs(20), async {
        loop {
            if let Some(x) = end(&have) { return Ok(x) }
            if have.len() > 64 * 1024 { bail!("too long") }
            let mut b = [0u8; 8192];
            let n = rx.read(&mut b).await?.context("ended")?;
            have.extend(&b[..n]);
        }
    }).await??;
    let ask: PageAsk = serde_json::from_slice(&have[..l])?;
    let head = Head::read(std::str::from_utf8(&have[l + 1..e - 4])?).context("no request")?;
    let check = { let may = may.clone(); let a = ask.clone(); async move || { let (may, a) = (may.clone(), a.clone()); tokio::task::spawn_blocking(move || may(&a)).await? } };
    let mut z = Compress::new(Compression::new(6), false);
    let Ok(page) = check().await else { return say(&mut tx, &mut z, "410 Gone", "gone").await };
    let bare = head.path.split('?').next().unwrap_or("").to_string();
    if page.plan && !plan_may(&head.method, &head.path) { return say(&mut tx, &mut z, "404 Not Found", "{}").await }
    if head.get("transfer-encoding").is_some() { return say(&mut tx, &mut z, "411 Length Required", "").await }
    let mut body = have.split_off(e);
    let long: usize = head.get("content-length").map_or(Ok(0), str::parse)?;
    if long > MOST { return say(&mut tx, &mut z, "413 Content Too Large", "").await }
    let upgrade = !page.plan && head.get("upgrade").is_some_and(|u| u.eq_ignore_ascii_case("websocket"));
    tokio::time::timeout(Duration::from_secs(150), async {
        while body.len() < long {
            let mut b = [0u8; 16 * 1024];
            let n = rx.read(&mut b).await?.context("ended")?;
            body.extend(&b[..n]);
        }
        Ok::<_, anyhow::Error>(())
    }).await??;
    if body.len() > long && !upgrade { bail!("more than was asked") }
    // It may have come slowly: what was allowed when it began says nothing.
    if long > 0 && check().await.ok().as_ref() != Some(&page) { return say(&mut tx, &mut z, "410 Gone", "gone").await }
    if (head.method != "GET" || bare == "/") && !crate::owner::theirs_log(&format!("{guest} in {:?}: page {} {}", ask.name, head.method, bare.chars().take(200).collect::<String>())) { return say(&mut tx, &mut z, "503 Service Unavailable", "").await }
    // What the session does with it is the guest's turn.
    if head.method == "POST" && matches!(bare.as_str(), "/api/approve" | "/api/deny" | "/api/feedback") {
        let name = ask.name.clone();
        if tokio::task::spawn_blocking(move || crate::owner::guest_turn(&crate::owner::Now::read()?, &name)).await?.is_err() { return say(&mut tx, &mut z, "503 Service Unavailable", "").await }
    }
    if page.plan && head.method == "POST" {
        match plan_body(&guest, &head.path, &body) { Ok(b) => body = b, Err(_) => return say(&mut tx, &mut z, "400 Bad Request", "").await }
    }

    let to = match page.at { Some(a) => tokio::time::timeout(Duration::from_secs(5), tokio::net::TcpStream::connect(a)).await.ok().and_then(|c| c.ok()), None => None };
    let Some(to) = to else { return say(&mut tx, &mut z, "410 Gone", "gone").await };
    let (mut from, mut to) = to.into_split();
    let own = format!("localhost:{}", page.port);
    let mut out = format!("{} {} HTTP/1.1\r\nHost: {own}\r\nConnection: {}\r\n", head.method, head.path, if upgrade { "Upgrade" } else { "close" });
    for (k, v) in &head.lines {
        match k.as_str() {
            "host" | "connection" | "keep-alive" | "referer" | "accept-encoding" | "content-length" | "expect" | "forwarded" | "x-forwarded-for" | "x-forwarded-host" => {}
            "origin" => out += &format!("Origin: http://{own}\r\n"),
            _ => out += &format!("{k}: {v}\r\n"),
        }
    }
    if !body.is_empty() || head.method == "POST" { out += &format!("Content-Length: {}\r\n", body.len()); }
    out += "\r\n";
    to.write_all(out.as_bytes()).await?;
    to.write_all(&body).await?;
    if page.plan && bare == "/api/plan" {
        let mut all = Vec::new();
        tokio::time::timeout(Duration::from_secs(20), from.take(40_000_000).read_to_end(&mut all)).await??;
        tx.write_all(&squeeze(&mut z, &plan_told(&all).unwrap_or_else(|| b"HTTP/1.1 502 Bad Gateway\r\nContent-Length: 0\r\nConnection: close\r\n\r\n".to_vec()))?).await?;
        let _ = tx.finish();
        return Ok(());
    }
    let mut b = vec![0u8; 64 * 1024];
    let mut up = [0u8; 16 * 1024];
    let mut again = tokio::time::interval(Duration::from_secs(2));
    again.tick().await;
    let mut listens = true;
    loop {
        tokio::select! {
            biased;
            _ = again.tick() => if check().await.is_err() { break },
            n = from.read(&mut b) => match n? { 0 => break, n => tx.write_all(&squeeze(&mut z, &b[..n])?).await? },
            // Of a web socket; else nothing more comes but the end, when the page was closed.
            n = rx.read(&mut up), if listens => match n { Ok(Some(n)) if upgrade => to.write_all(&up[..n]).await?, Ok(Some(_)) => bail!("more than was asked"), Ok(None) => listens = false, Err(_) => break },
        }
    }
    let _ = tx.finish();
    Ok(())
}

fn squeeze(z: &mut Compress, b: &[u8]) -> Result<Vec<u8>> {
    let mut out = Vec::with_capacity(b.len() + 256);
    let start = z.total_in();
    loop {
        let done = (z.total_in() - start) as usize;
        z.compress_vec(&b[done..], &mut out, FlushCompress::Sync)?;
        if (z.total_in() - start) as usize == b.len() && out.len() < out.capacity() { return Ok(out) }
        out.reserve(4096);
    }
}

async fn say(tx: &mut SendStream, z: &mut Compress, status: &str, text: &str) -> Result<()> {
    let r = format!("HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{text}", text.len());
    tx.write_all(&squeeze(z, r.as_bytes())?).await?;
    let _ = tx.finish();
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn of_plannotator_only_the_plan_and_its_answer() {
        for (m, p) in [("GET", "/"), ("GET", "/assets/index-a.js"), ("GET", "/api/plan"), ("POST", "/api/approve?client=1"), ("POST", "/api/deny"), ("DELETE", "/api/draft")] { assert!(plan_may(m, p), "{m} {p}"); }
        for (m, p) in [("GET", "/api/image?path=/etc/x.png"), ("GET", "/api/doc?path=/etc/passwd"), ("POST", "/api/config"), ("POST", "/api/ai/query"), ("GET", "/api/ai/session"), ("POST", "/api/save-notes"), ("POST", "/api/open-in"), ("GET", "/api/inbox/messages"), ("GET", "/assets/../api/doc"), ("GET", "/assets/%2e%2e/api/doc"), ("GET", "//api/doc"), ("PUT", "/api/plan"), ("CONNECT", "/")] { assert!(!plan_may(m, p), "{m} {p}"); }
    }

    #[test]
    fn a_yes_to_the_plan_is_no_yes_to_everything_after_it() {
        let b = plan_body("Sam", "/api/approve?client=1", br#"{"permissionMode":"bypassPermissions","agentSwitch":"build","planSave":{"enabled":true,"path":"/etc"},"obsidian":{"vault":"x"},"serverSession":"s","feedback":"go"}"#).unwrap();
        let v: Value = serde_json::from_slice(&b).unwrap();
        assert_eq!(v["permissionMode"], "default");
        assert_eq!(v["serverSession"], "s");
        for k in ["agentSwitch", "planSave", "obsidian"] { assert!(v.get(k).is_none(), "{k}"); }
        let f = v["feedback"].as_str().unwrap();
        assert!(f.ends_with("go") && f.contains("Sam"), "{f}");
        assert!(plan_body("Sam", "/api/approve", b"no json").is_err());
        assert_eq!(plan_body("Sam", "/api/approve", b"").unwrap(), br#"{"permissionMode":"default"}"#);
    }

    #[test]
    fn the_plan_without_the_owners_folders_and_modes() {
        let r = plan_told(b"HTTP/1.1 200 OK\r\nContent-Type: application/json\r\n\r\n{\"plan\":\"# A\",\"projectRoot\":\"/home/x\",\"permissionMode\":\"plan\",\"serverConfig\":{\"permissionMode\":\"bypassPermissions\"}}").unwrap();
        let t = String::from_utf8(r).unwrap();
        assert!(t.contains("# A") && !t.contains("/home/x") && !t.contains("bypass") && t.contains("\"permissionMode\":\"default\""), "{t}");
        assert!(plan_told(b"HTTP/1.1 200 OK\r\n\r\nno").is_none());
    }

    #[test]
    fn a_request_is_read_or_refused() {
        let h = Head::read("GET /a?b=1 HTTP/1.1\r\nHost: x\r\nAccept: a: b").unwrap();
        assert_eq!((h.method.as_str(), h.path.as_str(), h.get("host"), h.get("accept")), ("GET", "/a?b=1", Some("x"), Some("a: b")));
        for t in ["", "GET", "GET / HTTP/2", "GET http://other/ HTTP/1.1", "GET / x HTTP/1.1", "GET / HTTP/1.1\r\nno colon"] { assert!(Head::read(t).is_none(), "{t:?}"); }
    }

    #[test]
    fn where_it_listens() {
        for (s, a) in [("0100007F:1F90", "127.0.0.1:8080"), ("0200007F:1F90", "127.0.0.2:8080"), ("00000000:0050", "127.0.0.1:80"), ("00000000000000000000000001000000:0050", "[::1]:80"), ("00000000000000000000000000000000:0050", "[::1]:80"), ("0000000000000000FFFF00000200007F:0050", "127.0.0.2:80")] {
            assert_eq!(address(s), Some(a.parse().unwrap()), "{s}");
        }
        for s in ["", "x:1", "0100:0050", "0100007F"] { assert_eq!(address(s), None, "{s}"); }
    }

    #[test]
    fn only_what_the_sessions_own_processes_serve() {
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = l.local_addr().unwrap().port();
        std::thread::spawn(move || for c in l.incoming().flatten() { let mut c = c; let _ = c.read(&mut [0; 500]); let _ = c.write_all(b"HTTP/1.1 200 OK\r\nContent-Type: text/html\r\nContent-Length: 2\r\n\r\nhi"); });
        let me = std::process::id();
        // Under the session, but no background command of it.
        assert!(look(me, &[]).iter().all(|p| p.port != port));
        assert!(look(me, &[me]).iter().any(|p| p.port == port && !p.plan));
        let other = std::process::Command::new("sleep").arg("5").spawn().unwrap();
        assert!(look(other.id(), &[other.id()]).is_empty());
    }
}
