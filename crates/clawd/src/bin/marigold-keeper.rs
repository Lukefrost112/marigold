//! marigold-keeper: background daemon that keeps Claude sessions alive.
//!
//! Usually started automatically by `clawd` / Clawd Desk, or by the systemd user
//! unit in `contrib/marigold-keeper.service`.

fn main() {
    let mut args = std::env::args().skip(1);
    let mut socket = clawd::paths::socket_path();
    while let Some(a) = args.next() {
        match a.as_str() {
            "--socket" => socket = args.next().expect("--socket needs a path").into(),
            "-h" | "--help" => {
                println!("usage: marigold-keeper [--socket PATH]\n\nDefault socket: {}", socket.display());
                return;
            }
            other => {
                eprintln!("marigold-keeper: unknown argument {other:?}");
                std::process::exit(2);
            }
        }
    }
    if let Err(e) = clawd::keeper::run(&socket) {
        eprintln!("marigold-keeper: {e:#}");
        std::process::exit(1);
    }
}
