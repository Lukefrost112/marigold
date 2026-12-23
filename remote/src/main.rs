//! Prototype of Marigold's remote mode. See `owner.rs` for what a guest can do, and `guest.rs` for their side.
mod guest;
#[cfg(unix)]
mod owner;
#[cfg(unix)]
#[allow(dead_code)] // until `serve` asks it (DESIGN.md, step 1)
mod rights;
mod wire;

#[tokio::main]
async fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let r = match args.first().map(String::as_str) {
        #[cfg(unix)]
        Some("id") => owner::id().map(|i| println!("{i}")),
        #[cfg(unix)]
        Some("forget") => owner::forget(),
        #[cfg(unix)]
        Some("share") => {
            let list = |flag: &str| args.iter().position(|a| a == flag).and_then(|i| args.get(i + 1)).map(|v| v.split(',').map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect::<Vec<_>>()).unwrap_or_default();
            let who = list("--with").into_iter().next().unwrap_or_else(|| "Guest".into());
            owner::run(who, list("--see"), list("--write")).await
        }
        None => guest::run(option_env!("MARIGOLD_OWNER").unwrap_or("")).await,
        Some(o) => guest::run(o).await,
    };
    if let Err(e) = r {
        println!("\n{e:#}");
        if args.first().is_none() {
            println!("Press Enter to close.");
            let _ = std::io::stdin().read_line(&mut String::new());
        }
        std::process::exit(1);
    }
    // Not by returning: that waits for a line somebody would still have to type.
    std::process::exit(0);
}
