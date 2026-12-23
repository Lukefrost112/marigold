//! The guest's side: a connection that keeps itself, and hands on what comes. Marigold's window draws it.
use crate::door::Doors;
use crate::wire::{self, Ask, Lines, Tell};
use anyhow::{Context, Result};
use iroh::endpoint::presets;
use iroh::{Endpoint, EndpointId};
use serde::Serialize;
use std::path::PathBuf;
use std::time::Duration;
use tokio::sync::mpsc;

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "line", rename_all = "snake_case")]
pub enum Line {
    Calling,
    /// The owner has to let them in; the same words stand on both screens.
    Wait { words: String },
    On,
    /// `refused`: the owner said no. Else sharing is off, or a computer is.
    Off { refused: bool },
}

#[derive(Debug, Clone)]
pub enum News { Line(Line), Tell(Tell) }

/// Put a question to the owner. While there is no line it is lost, and says so: nothing is sent later behind anybody's back.
#[derive(Clone)]
pub struct Guest { ask: mpsc::Sender<Ask>, doors: std::sync::Arc<Doors>, page: mpsc::Sender<(String, u16, std::sync::mpsc::Sender<Result<String, String>>)>, on: std::sync::Arc<std::sync::atomic::AtomicBool> }

impl Guest {
    pub fn ask(&self, a: Ask) -> Result<(), String> {
        if !self.on.load(std::sync::atomic::Ordering::SeqCst) { return Err("There is no connection right now, so it wasn't sent.".into()); }
        self.ask.try_send(a).map_err(|_| "The connection is busy: try again in a moment.".into())
    }
}

impl Guest {
    /// A page of a session, as an address for this computer's browser.
    pub fn page(&self, name: &str, port: u16) -> Result<String, String> {
        const NO: &str = "There is no connection right now.";
        if self.doors.line.lock().unwrap().is_none() { return Err(NO.into()); }
        let (tell, told) = std::sync::mpsc::channel();
        self.page.try_send((name.into(), port, tell)).map_err(|_| NO)?;
        told.recv_timeout(Duration::from_secs(5)).map_err(|_| NO)?
    }
}

/// Starts a thread that lives as long as the returned handle.
/// `pages`: a folder for what the owner's pages are made of.
pub fn start(owner: EndpointId, secret: iroh::SecretKey, pages: PathBuf, lend: std::sync::Arc<crate::lend::Lend>, news: impl Fn(News) + Send + 'static) -> Result<Guest> {
    let (ask, mut asks) = mpsc::channel(32);
    let on = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let doors = std::sync::Arc::new(Doors::new(pages));
    let (page, mut wanted) = mpsc::channel::<(String, u16, std::sync::mpsc::Sender<Result<String, String>>)>(8);
    let g = Guest { ask, page, doors: doors.clone(), on: on.clone() };
    std::thread::Builder::new().name("remote".into()).spawn(move || {
        let Ok(rt) = tokio::runtime::Builder::new_multi_thread().worker_threads(2).enable_all().build() else { return };
        rt.block_on(async {
            let d = doors.clone();
            tokio::spawn(async move { while let Some((name, port, tell)) = wanted.recv().await { let _ = tell.send(d.open(name, port).await.map_err(|e| format!("{e:#}"))); } });
            let mut pause = 1;
            loop {
                news(News::Line(Line::Calling));
                let r = line(owner, &secret, &mut asks, &news, &on, &doors, &lend).await;
                *doors.line.lock().unwrap() = None;
                let was_on = on.swap(false, std::sync::atomic::Ordering::SeqCst);
                let refused = match r { Ok(End::Dropped) => return, Ok(End::Refused) => true, Ok(End::Over) | Err(_) => false };
                while let Ok(a) = asks.try_recv() {
                    if let Ask::Do { id, .. } | Ask::New { id, .. } = a { news(News::Tell(Tell::Done { id, ok: None, error: Some("The connection broke. It may not have arrived.".into()) })); }
                }
                news(News::Line(Line::Off { refused }));
                pause = if was_on { 1 } else { (pause * 2).min(8) };
                tokio::select! { _ = tokio::time::sleep(Duration::from_secs(if refused { 60 } else { pause })) => {}, _ = async { while !asks.is_closed() { tokio::time::sleep(Duration::from_millis(300)).await } } => return }
            }
        });
    }).context("could not start")?;
    Ok(g)
}

enum End { Dropped, Refused, Over }

async fn line(owner: EndpointId, secret: &iroh::SecretKey, asks: &mut mpsc::Receiver<Ask>, news: &impl Fn(News), on: &std::sync::atomic::AtomicBool, doors: &Doors, lend: &std::sync::Arc<crate::lend::Lend>) -> Result<End> {
    let ep = Endpoint::builder(presets::N0).secret_key(secret.clone()).bind().await?;
    let r = async {
        let c = tokio::time::timeout(Duration::from_secs(12), ep.connect(owner, wire::ALPN)).await??;
        let (mut tx, rx) = c.open_bi().await?;
        wire::write(&mut tx, &Ask::Here {}).await?;
        let mut lines = Lines::new(rx, wire::OWNER_LINE);
        let mut told = lend.news.subscribe();
        told.mark_changed();
        let mut here = tokio::time::interval(Duration::from_secs(10));
        loop {
            tokio::select! {
                l = lines.next() => match l {
                    Ok(l) => {
                        // Something a newer owner says and this one doesn't know is no reason to hang up.
                        let Ok(t) = serde_json::from_slice::<Tell>(&l) else { continue };
                        match t {
                            Tell::Here {} => {}
                            Tell::Wait {} => news(News::Line(Line::Wait { words: wire::words(&owner, &ep.id()) })),
                            Tell::Over {} => return Ok(End::Over),
                            t => {
                                if !on.swap(true, std::sync::atomic::Ordering::SeqCst) { *doors.line.lock().unwrap() = Some(c.clone()); news(News::Line(Line::On)); }
                                news(News::Tell(t));
                            }
                        }
                    }
                    Err(e) => {
                        let no = matches!(c.close_reason(), Some(iroh::endpoint::ConnectionError::ApplicationClosed(x)) if u64::from(x.error_code) == 1);
                        return if no { Ok(End::Refused) } else { Err(e) };
                    }
                },
                s = c.accept_bi() => {
                    let (tx, rx) = s?;
                    tokio::spawn(lend.clone().serve(tx, rx));
                }
                // Only once they are in: before that nothing about this computer is said.
                r = told.changed(), if on.load(std::sync::atomic::Ordering::SeqCst) => { if r.is_ok() { told.borrow_and_update(); wire::write(&mut tx, &Ask::Lend { id: 0, lend: lend.told() }).await? } }
                a = asks.recv() => match a { Some(a) => wire::write(&mut tx, &a).await?, None => return Ok(End::Dropped) },
                _ = here.tick() => {
                    wire::write(&mut tx, &Ask::Here {}).await?;
                    if lines.heard.elapsed() > Duration::from_secs(45) && on.load(std::sync::atomic::Ordering::SeqCst) { anyhow::bail!("no sign of them") }
                }
            }
        }
    }.await;
    let _ = tokio::time::timeout(Duration::from_secs(1), ep.close()).await;
    r
}
