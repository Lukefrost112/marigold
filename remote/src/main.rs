//! `serve`: what holds the line while sharing is on (started by `ctl`). `ctl '<json>'`: what Marigold's window says.
//! `on`, `off`, `status`: the same by hand. `guest <invite>`: the other side as lines of JSON, for tests.
use anyhow::{Context, Result};
use marigold_remote::{guest, wire};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if let Err(e) = run(&args) {
        eprintln!("{e:#}");
        std::process::exit(1);
    }
    std::process::exit(0);
}

fn run(args: &[String]) -> Result<()> {
    match args.first().map(String::as_str) {
        #[cfg(unix)]
        Some("serve") => tokio::runtime::Runtime::new()?.block_on(marigold_remote::owner::serve()),
        #[cfg(unix)]
        Some("ctl") => Ok(println!("{}", marigold_remote::ctl::run(args.get(1).context("ctl '<json>'")?)?)),
        #[cfg(unix)]
        Some(w @ ("on" | "off" | "status")) => {
            let s = marigold_remote::ctl::run(&format!(r#"{{"do":"{}"}}"#, if w == "status" { "state" } else { w }))?;
            println!("Sharing is {}.", if s["on"] == true { "on" } else { "off" });
            if let Some(g) = s["guest"]["name"].as_str() { println!("Guest: {g}{}", if s["state"]["here"] == true { ", here now" } else { "" }); }
            for x in s["sessions"].as_array().into_iter().flatten().filter(|x| x["can"].as_array().is_some_and(|c| !c.is_empty())) { println!("  {} {}", x["name"].as_str().unwrap_or(""), x["can"]); }
            Ok(())
        }
        Some("guest") => {
            let owner = wire::invited(args.get(1).context("guest <invite>")?).context("that is no invitation")?;
            let key = std::path::PathBuf::from(args.get(2).context("guest <invite> <key file>")?);
            let g = guest::start(owner, wire::key(&key)?, key.with_file_name("pages"), |n| match n {
                guest::News::Line(l) => println!("{}", serde_json::to_string(&l).unwrap_or_default()),
                guest::News::Tell(t) => println!("{}", serde_json::to_string(&t).unwrap_or_default()),
            })?;
            for l in std::io::stdin().lines() {
                let l = l?;
                // {"page":["name",port]}: its address.
                if let Some((name, port)) = serde_json::from_str::<serde_json::Value>(&l).ok().and_then(|v| Some((v["page"][0].as_str()?.to_string(), v["page"][1].as_u64()? as u16))) {
                    println!("{}", serde_json::json!({ "url": g.page(&name, port) }));
                    continue;
                }
                match serde_json::from_str(&l) { Ok(a) => if let Err(e) = g.ask(a) { println!("{e}") }, Err(e) => println!("{e}") }
            }
            Ok(())
        }
        _ => { println!("marigold-remote on | off | status"); Ok(()) }
    }
}
