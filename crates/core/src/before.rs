//! The name Marigold had before 0.1.4, for those who come from there: the only file that still says it.
//!
//! A keeper goes on while Marigold is updated, and so do its sessions: they know that keeper's socket, their name in the old
//! variable, and the old command in their hooks. So those are still understood. The folders move once, with a link at the
//! old place until a new keeper starts and nothing needs it any more.

use std::ffi::OsString;
use std::path::{Path, PathBuf};

const NAME: &str = "clawd";
const NOW: &str = "marigold";
/// How another agent's message began.
pub const HUB: &str = "[Omni hub: message ";
/// What a session is called, in a keeper from then.
pub const SESSION: &str = "CLAWD_SESSION";

/// The session this program runs in, if it runs in one.
pub fn session() -> Option<OsString> {
    std::env::var_os("MARIGOLD_SESSION").or_else(|| std::env::var_os(SESSION))
}

#[cfg(test)]
pub const HOOK: &str = "clawd hook";

/// Is this the program under its old name?
pub fn is_us(program: &str) -> bool {
    program == NAME
}

/// `base/marigold`; the old folder only while the new one isn't there.
pub fn folder(base: &Path) -> PathBuf {
    let (new, old) = (base.join(NOW), base.join(NAME));
    if !new.exists() && old.is_dir() { old } else { new }
}

/// The runtime folder in `base`: the old one while an old keeper has its socket there and no new one does.
#[cfg(unix)]
pub fn runtime(base: &Path) -> PathBuf {
    let (new, old) = (base.join(NOW), base.join(NAME));
    if !new.join("keeper.sock").exists() && old.join("keeper.sock").exists() { old } else { new }
}

/// What the installer noted as the runtime folder, seen from Windows, where only the folder can be looked at.
pub fn noted_runtime(noted: &str) -> &str {
    noted.strip_suffix(NAME).and_then(|b| b.strip_suffix('/')).unwrap_or(noted.strip_suffix("/marigold").unwrap_or(noted))
}

/// A keeper that crashed leaves its socket behind. No reason to start the next one at the old place.
#[cfg(unix)]
pub fn forget_dead_socket(socket: &Path) -> bool {
    socket.parent().and_then(Path::file_name).is_some_and(|d| d == NAME) && std::os::unix::net::UnixStream::connect(socket).is_err() && std::fs::remove_file(socket).is_ok()
}

/// Settings and notes move to the new name, once. What still runs from before finds them through a link.
#[cfg(unix)]
pub fn move_in(bases: &[PathBuf]) {
    for base in bases {
        let (new, old) = (base.join(NOW), base.join(NAME));
        if std::fs::symlink_metadata(&old).is_ok_and(|m| m.is_dir()) && std::fs::symlink_metadata(&new).is_err() && std::fs::rename(&old, &new).is_ok() {
            let _ = std::os::unix::fs::symlink(NOW, &old);
        }
    }
}

/// A new keeper runs, so nothing from before does: the links go. Only ours, never a folder.
#[cfg(unix)]
pub fn unlink(bases: &[PathBuf]) {
    for base in bases {
        let old = base.join(NAME);
        if std::fs::read_link(&old).is_ok_and(|to| to == Path::new(NOW)) {
            let _ = std::fs::remove_file(old);
        }
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;

    fn base(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("marigold-before-{}-{tag}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn folders_move_once_and_the_link_goes() {
        let b = base("move");
        assert_eq!(folder(&b), b.join(NOW), "nobody new gets the old name");
        std::fs::create_dir(b.join(NAME)).unwrap();
        std::fs::write(b.join(NAME).join("order"), "1").unwrap();
        assert_eq!(folder(&b), b.join(NAME));
        for _ in 0..2 {
            move_in(std::slice::from_ref(&b));
            assert_eq!(folder(&b), b.join(NOW));
            assert_eq!(std::fs::read_to_string(b.join(NOW).join("order")).unwrap(), "1");
        }
        // What runs from before writes through the link.
        std::fs::write(b.join(NAME).join("order"), "2").unwrap();
        assert_eq!(std::fs::read_to_string(b.join(NOW).join("order")).unwrap(), "2");
        unlink(std::slice::from_ref(&b));
        assert!(std::fs::symlink_metadata(b.join(NAME)).is_err() && b.join(NOW).join("order").exists());
        // A folder of somebody's with that name is not a link of ours, and two folders are never mixed.
        std::fs::create_dir(b.join(NAME)).unwrap();
        unlink(std::slice::from_ref(&b));
        move_in(std::slice::from_ref(&b));
        assert!(b.join(NAME).is_dir() && std::fs::read_link(b.join(NAME)).is_err());
        std::fs::remove_dir_all(b).unwrap();
    }

    #[test]
    fn an_old_keeper_is_found_while_it_runs() {
        let b = base("run");
        assert_eq!(runtime(&b), b.join(NOW));
        std::fs::create_dir(b.join(NAME)).unwrap();
        let sock = b.join(NAME).join("keeper.sock");
        let keeper = std::os::unix::net::UnixListener::bind(&sock).unwrap();
        assert_eq!(runtime(&b), b.join(NAME));
        assert!(!forget_dead_socket(&sock), "it answers");
        drop(keeper);
        assert!(forget_dead_socket(&sock));
        assert_eq!(runtime(&b), b.join(NOW));
        std::fs::remove_dir_all(b).unwrap();
    }

    #[test]
    fn the_noted_folder_is_only_a_place_to_look() {
        for (noted, base) in [("/run/user/1000/clawd", "/run/user/1000"), ("/run/user/1000/marigold", "/run/user/1000"), ("/x/other", "/x/other")] {
            assert_eq!(noted_runtime(noted), base);
        }
    }
}
