//! The guest's side: a page in their own browser, served by this program to this computer only.
use crate::wire::{self, Ask, Lines, Tell};
use anyhow::{Context, Result};
use iroh::endpoint::presets;
use iroh::{Endpoint, EndpointId, SecretKey};
use serde_json::{Value, json};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::{broadcast, mpsc};

const PAGE: &str = include_str!("guest.html");

/// What the page has to know when it is opened later.
#[derive(Default)]
struct Now {
    line: Value,
    list: Value,
}

struct Desk {
    now: Mutex<Now>,
    out: broadcast::Sender<String>,
    ask: mpsc::Sender<Ask>,
    /// In the address of the page: no other page or program guesses it.
    secret: String,
    port: u16,
}

impl Desk {
    fn tell(&self, v: Value) {
        let mut now = self.now.lock().unwrap();
        if v.get("line").is_some() { now.line = v.clone(); }
        if v.get("list").is_some() { now.list = v.clone(); }
        let _ = self.out.send(v.to_string());
    }
}

fn home() -> PathBuf {
    let base = std::env::var_os("LOCALAPPDATA").or_else(|| std::env::var_os("XDG_CONFIG_HOME")).map(PathBuf::from);
    base.or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config"))).unwrap_or_default().join("Marigold remote")
}

pub async fn run(owner: &str) -> Result<()> {
    let owner: EndpointId = owner.trim().parse().context("this program was built without an address to call")?;
    println!("Marigold remote (prototype)\nKeep this window open while you use it. Closing it ends the connection.\n");
    let ep = Endpoint::builder(presets::N0).secret_key(wire::key(&home().join("guest.key"))?).bind().await?;
    let http = TcpListener::bind("127.0.0.1:0").await?;
    let port = http.local_addr()?.port();
    let secret: String = SecretKey::generate().to_bytes().iter().map(|b| format!("{b:02x}")).collect();
    let (ask, mut asked) = mpsc::channel(32);
    let desk = Arc::new(Desk { now: Mutex::default(), out: broadcast::channel(256).0, ask, secret, port });
    let at = format!("http://127.0.0.1:{port}/{}/", desk.secret);
    println!("If your browser doesn't open by itself, go to:\n{at}\n");
    show(&at);
    let d = desk.clone();
    tokio::spawn(async move {
        while let Ok((s, _)) = http.accept().await {
            let d = d.clone();
            tokio::spawn(async move { let _ = answer(s, d).await; });
        }
    });
    let words = wire::words(&owner, &ep.id());
    let mut open: Option<Ask> = None;
    loop {
        desk.tell(json!({"line": "calling"}));
        let why = call(&ep, owner, &desk, &mut asked, &mut open, &words).await.err().map(|e| format!("{e:#}")).unwrap_or_default();
        let no = why.contains("closed by peer: no") || why.contains("no (code 1)");
        desk.tell(json!({"line": if no { "no" } else { "off" }}));
        tokio::time::sleep(Duration::from_secs(if no { 20 } else { 4 })).await;
        // What was asked while nobody listened is not sent later by surprise.
        while let Ok(a) = asked.try_recv() {
            match a {
                Ask::Say { id, .. } => desk.tell(json!({"sent": {"id": id, "error": "not connected"}})),
                a => open = Some(a),
            }
        }
    }
}

async fn call(ep: &Endpoint, owner: EndpointId, desk: &Desk, asked: &mut mpsc::Receiver<Ask>, open: &mut Option<Ask>, words: &str) -> Result<()> {
    let c = tokio::time::timeout(Duration::from_secs(12), ep.connect(owner, wire::ALPN)).await??;
    let (mut tx, rx) = c.open_bi().await?;
    wire::write(&mut tx, &Ask::Here {}).await?;
    if let Some(a) = open.as_ref() {
        wire::write(&mut tx, a).await?;
    }
    let mut lines = Lines::new(rx, wire::OWNER_LINE);
    let mut beat = tokio::time::interval(Duration::from_secs(10));
    loop {
        tokio::select! {
            l = tokio::time::timeout(Duration::from_secs(40), lines.next()) => {
                let v: Tell = serde_json::from_slice(&l??)?;
                match v {
                    Tell::Wait {} => { println!("Your four words: {words}"); desk.tell(json!({"line": "wait", "words": words})) }
                    Tell::Here {} => {}
                    v => { if matches!(v, Tell::List { .. }) { desk.tell(json!({"line": "on"})); } desk.tell(serde_json::to_value(v)?) }
                }
            }
            Some(a) = asked.recv() => {
                if matches!(a, Ask::Open { .. }) { *open = Some(a.clone()); }
                wire::write(&mut tx, &a).await?;
            }
            _ = beat.tick() => wire::write(&mut tx, &Ask::Here {}).await?,
        }
    }
}

fn show(at: &str) {
    #[cfg(windows)]
    let _ = std::process::Command::new("rundll32").args(["url.dll,FileProtocolHandler", at]).spawn();
    #[cfg(not(windows))]
    let _ = at;
}

async fn answer(mut s: TcpStream, d: Arc<Desk>) -> Result<()> {
    let (r, mut w) = s.split();
    let mut r = BufReader::new(r.take(64 * 1024));
    let (mut head, mut len, mut host) = (String::new(), 0usize, String::new());
    r.read_line(&mut head).await?;
    loop {
        let mut l = String::new();
        if r.read_line(&mut l).await? == 0 || l.trim().is_empty() { break; }
        if let Some((k, v)) = l.split_once(':') {
            match k.to_ascii_lowercase().as_str() { "content-length" => len = v.trim().parse()?, "host" => host = v.trim().into(), _ => {} }
        }
    }
    let mut p = head.split_whitespace();
    let (how, path) = (p.next().unwrap_or(""), p.next().unwrap_or(""));
    let rest = path.strip_prefix('/').and_then(|p| p.strip_prefix(d.secret.as_str()));
    let reply = |code: &str, kind: &str, body: &str| format!("HTTP/1.1 {code}\r\nContent-Type: {kind}; charset=utf-8\r\nContent-Length: {}\r\nCache-Control: no-store\r\nReferrer-Policy: no-referrer\r\nX-Content-Type-Options: nosniff\r\nContent-Security-Policy: default-src 'none'; style-src 'unsafe-inline'; script-src 'unsafe-inline'; connect-src 'self'; base-uri 'none'; form-action 'none'; frame-ancestors 'none'\r\nConnection: close\r\n\r\n{body}", body.len());
    match (how, rest) {
        _ if host != format!("127.0.0.1:{}", d.port) => w.write_all(reply("403 Forbidden", "text/plain", "").as_bytes()).await?,
        ("GET", Some("/")) => w.write_all(reply("200 OK", "text/html", PAGE).as_bytes()).await?,
        ("GET", Some("/news")) => {
            let mut news = d.out.subscribe();
            w.write_all(b"HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n").await?;
            let begin: Vec<String> = { let n = d.now.lock().unwrap(); [&n.line, &n.list].iter().filter(|v| !v.is_null()).map(|v| v.to_string()).collect() };
            for b in begin { w.write_all(format!("data: {b}\n\n").as_bytes()).await?; }
            // A page that fell behind loads again.
            while let Ok(v) = news.recv().await { w.write_all(format!("data: {v}\n\n").as_bytes()).await?; }
        }
        ("POST", Some("/ask")) if len < 40_000 => {
            let mut b = vec![0; len];
            r.read_exact(&mut b).await?;
            let ok = match serde_json::from_slice::<Ask>(&b) { Ok(a) => d.ask.try_send(a).is_ok(), Err(_) => false };
            w.write_all(reply(if ok { "200 OK" } else { "400 Bad Request" }, "text/plain", "").as_bytes()).await?;
        }
        _ => w.write_all(reply("404 Not Found", "text/plain", "").as_bytes()).await?,
    }
    Ok(())
}
