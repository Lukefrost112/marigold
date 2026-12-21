//! marigold-keeper: background daemon that keeps Claude sessions alive.
//!
//! Usually started automatically by `marigold` or the window, or by the systemd user
//! unit in `contrib/marigold-keeper.service`.

fn main() {
    let mut args = std::env::args().skip(1);
    let mut socket = marigold_core::paths::socket_path();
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
    // The one everybody uses, not a test's: nothing from before runs beside it.
    if socket == marigold_core::paths::own_socket() {
        let bases = marigold_core::paths::bases();
        marigold_core::before::move_in(&bases);
        marigold_core::before::unlink(&bases);
    }
    if let Err(e) = marigold_core::keeper::run(&socket) {
        eprintln!("marigold-keeper: {e:#}");
        std::process::exit(1);
    }
}
