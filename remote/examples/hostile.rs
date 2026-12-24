//! A guest who breaks the rules, for tests/e2e/attacks.py: it sends whatever it is told to, stops reading, holds things back.
use iroh::{Endpoint, endpoint::presets};
use marigold_remote::{wire, frames};
use std::{collections::HashMap, sync::{Arc, atomic::{AtomicBool, Ordering::SeqCst}}, time::Duration};
use tokio::io::AsyncBufReadExt;
fn out(v: serde_json::Value) { println!("{v}"); }
#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let a: Vec<String> = std::env::args().collect();
    let owner = wire::invited(&a[1]).unwrap();
    let key = wire::key(std::path::Path::new(&a[2]))?;
    let win: u32 = a.get(3).and_then(|x| x.parse().ok()).unwrap_or(1_000_000);
    let tc = iroh::endpoint::QuicTransportConfig::builder().stream_receive_window(win.into()).build();
    let ep = Endpoint::builder(presets::N0).secret_key(key).transport_config(tc).bind().await?;
    let c = loop { match tokio::time::timeout(Duration::from_secs(12), ep.connect(owner, wire::ALPN)).await { Ok(Ok(c)) => break c, e => { eprintln!("{e:?}"); tokio::time::sleep(Duration::from_secs(1)).await } } };
    let (mut tx, mut rx) = c.open_bi().await?;
    tx.write_all(b"{\"here\":{}}\n").await?;
    let stall = Arc::new(AtomicBool::new(false));
    let s2 = stall.clone();
    tokio::spawn(async move {
        let mut have = Vec::new(); let mut b = vec![0u8; 16384];
        loop {
            if s2.load(SeqCst) { tokio::time::sleep(Duration::from_millis(200)).await; continue }
            match rx.read(&mut b).await { Ok(Some(n)) => have.extend(&b[..n]), e => { out(serde_json::json!({"control_end": format!("{e:?}")})); return } }
            while let Some(i) = have.iter().position(|x| *x == b'\n') { let l: Vec<u8> = have.drain(..=i).collect(); print!("{}", String::from_utf8_lossy(&l)); }
        }
    });
    let c2 = c.clone();
    tokio::spawn(async move { while let Ok((mut t, mut r)) = c2.accept_bi().await {
        if let Ok((_, b)) = frames::next(&mut r).await { out(serde_json::json!({"job": String::from_utf8_lossy(&b)})); }
        let why = std::env::var("EVIL_WHY").unwrap_or("no".into());
        let _ = t.write_all(&frames::json(b'X', &frames::End { code: None, why: Some(why), no: true })).await; let _ = t.finish();
    } });
    let c3 = c.clone();
    tokio::spawn(async move { let e = c3.closed().await; out(serde_json::json!({"conn_closed": format!("{e:?}")})); });
    let mut streams: HashMap<String, iroh::endpoint::SendStream> = HashMap::new();
    let mut l = tokio::io::BufReader::new(tokio::io::stdin()).lines();
    let mut beat = tokio::time::interval(Duration::from_secs(8));
    loop {
        let line = tokio::select! { l = l.next_line() => match l? { Some(l) => l, None => break }, _ = beat.tick() => { if !stall.load(SeqCst) { let _ = tx.write_all(b"{\"here\":{}}\n").await; } continue } };
        let v: serde_json::Value = serde_json::from_str(&line)?;
        if let Some(r) = v.get("raw") { let mut b = serde_json::to_vec(r)?; b.push(b'\n'); tx.write_all(&b).await?; }
        else if v.get("stall").is_some() { stall.store(true, SeqCst); }
        else if let Some(f) = v.get("flood") { let n = f[0].as_u64().unwrap(); let mut b = serde_json::to_vec(&f[1])?; b.push(b'\n'); let t = std::time::Instant::now(); for _ in 0..n { tx.write_all(&b).await?; } out(serde_json::json!({"flooded": n, "secs": t.elapsed().as_secs_f32()})); }
        else if let Some(o) = v.get("stream") {
            let id = o[0].as_str().unwrap().to_string(); let (mut t, mut r) = c.open_bi().await?; t.write_all(o[1].as_str().unwrap().as_bytes()).await?; streams.insert(id.clone(), t);
            tokio::spawn(async move { let mut z = flate2::Decompress::new(false); let mut b = vec![0u8; 16384];
                loop { match r.read(&mut b).await { Ok(Some(n)) => { let mut o = Vec::with_capacity(4_000_000); let _ = z.decompress_vec(&b[..n], &mut o, flate2::FlushDecompress::Sync); out(serde_json::json!({"s": id, "got": String::from_utf8_lossy(&o)})); } e => { out(serde_json::json!({"s": id, "end": format!("{e:?}")})); return } } } });
        } else if let Some(o) = v.get("more") { if let Some(t) = streams.get_mut(o[0].as_str().unwrap()) { let r = t.write_all(o[1].as_str().unwrap().as_bytes()).await; out(serde_json::json!({"more": format!("{r:?}")})); } }
    }
    Ok(())
}
