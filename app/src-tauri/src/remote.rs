//! Remote mode, both halves: the owner's switches (a program in Linux does the work, `remote/`), and the guest's line to
//! somebody else's Marigold, which runs in this one and needs no Linux.
use marigold_core::{client, paths};
use marigold_remote::guest::{self, Guest, News};
use marigold_remote::wire::{self, Ask};
use std::sync::Mutex;
use tauri::{AppHandle, Emitter, Manager, State};

/// One change, or none; how everything is now.
#[tauri::command(async)]
pub fn remote_ctl(what: serde_json::Value) -> Result<serde_json::Value, String> {
    let out = client::run_beside("marigold-remote", &["ctl", &what.to_string()]).map_err(|e| {
        let e = format!("{e:#}");
        if e.contains("No such file") || e.contains("not found") || e.contains("ERROR_PATH_NOT_FOUND") {
            "Remote mode needs the newest Linux part of Marigold: run the install command again.".into()
        } else {
            e
        }
    })?;
    serde_json::from_str(&out).map_err(|e| e.to_string())
}

/// Is it on, and is anybody here? Two small files, so it can be asked all the time.
#[tauri::command(async)]
pub fn remote_glance() -> serde_json::Value {
    let read = |f: &str| std::fs::read(paths::config_dir().join("remote").join(f)).ok().and_then(|b| serde_json::from_slice::<serde_json::Value>(&b).ok());
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
    let rights = read("shares.json").unwrap_or_default();
    let on = rights["on"] == true && rights["until"].as_u64().is_none_or(|t| now < t);
    let state = read("state.json").filter(|s| on && s["seen"].as_u64().is_some_and(|t| now < t + 20));
    serde_json::json!({ "on": on, "full_until": rights["full_until"].as_u64().filter(|t| on && now < *t), "runs": state.is_some(), "guest": read("guest.json"), "state": state })
}

#[derive(Default)]
pub struct Joined(Mutex<Option<Guest>>);

#[tauri::command(async)]
pub fn remote_join(app: AppHandle, joined: State<'_, Joined>, invite: String) -> Result<(), String> {
    let owner = wire::invited(&invite).ok_or("That isn't an invitation. It starts with marigold- and is 73 letters and numbers long.")?;
    // A test run is a guest of its own.
    let key = match std::env::var_os("MARIGOLD_GUEST_KEY") {
        Some(k) => k.into(),
        None => app.path().app_local_data_dir().map_err(|e| e.to_string())?.join("remote").join("guest.key"),
    };
    let mut slot = joined.0.lock().unwrap();
    *slot = None; // the old line ends first
    let to = app.clone();
    *slot = Some(
        guest::start(owner, key, move |n| {
            let _ = match n {
                News::Line(l) => to.emit("remote-line", l),
                News::Tell(t) => to.emit("remote-tell", t),
            };
        })
        .map_err(|e| format!("{e:#}"))?,
    );
    Ok(())
}

#[tauri::command]
pub fn remote_ask(joined: State<'_, Joined>, ask: Ask) -> Result<(), String> {
    joined.0.lock().unwrap().as_ref().ok_or("There is no connection.")?.ask(ask)
}

/// A page of a session, in this computer's browser. A test gets its address and no browser.
#[tauri::command(async)]
pub fn remote_page(app: AppHandle, joined: State<'_, Joined>, name: String, port: u16) -> Result<String, String> {
    let g = joined.0.lock().unwrap().clone().ok_or("There is no connection.")?;
    let url = g.page(&name, port)?;
    if std::env::var_os("MARIGOLD_TEST").is_none() {
        tauri_plugin_opener::OpenerExt::opener(&app).open_url(&url, None::<&str>).map_err(|e| e.to_string())?;
    }
    Ok(url)
}

/// A file they were given, into this computer's downloads. It is never opened from here, and nothing that is there is written over.
#[tauri::command(async)]
pub fn remote_save(app: AppHandle, name: String, data: String) -> Result<String, String> {
    let bytes = wire::bytes(&data).map_err(|e| e.to_string())?;
    let dir = match std::env::var_os("MARIGOLD_DOWNLOADS") {
        Some(d) => d.into(),
        None => app.path().download_dir().map_err(|e| e.to_string())?,
    };
    save(&dir, &name, &bytes).map(|p| p.display().to_string()).map_err(|e| e.to_string())
}

fn save(dir: &std::path::Path, name: &str, bytes: &[u8]) -> std::io::Result<std::path::PathBuf> {
    // The name is the other side's: one plain name, whatever it says.
    let name: String = name.chars().map(|c| if c.is_control() || "<>:\"/\\|?*".contains(c) { '_' } else { c }).take(120).collect();
    let name = name.trim_matches(|c: char| c == '.' || c.is_whitespace());
    let stem = name.split('.').next().unwrap_or("").to_ascii_uppercase();
    let device = ["CON", "PRN", "AUX", "NUL"].contains(&stem.as_str()) || ((stem.starts_with("COM") || stem.starts_with("LPT")) && stem.chars().count() == 4);
    let name = if name.is_empty() || device { format!("file {name}") } else { name.to_string() };
    let (a, b) = name.rsplit_once('.').map_or((name.as_str(), String::new()), |(a, b)| (a, format!(".{b}")));
    for i in 1..1000 {
        let p = dir.join(if i == 1 { name.clone() } else { format!("{a} ({i}){b}") });
        match std::fs::OpenOptions::new().write(true).create_new(true).open(&p) {
            Ok(mut f) => return std::io::Write::write_all(&mut f, bytes).map(|()| p),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
            Err(e) => return Err(e),
        }
    }
    Err(std::io::Error::other("there are too many files with that name"))
}

#[tauri::command]
pub fn remote_leave(joined: State<'_, Joined>) {
    *joined.0.lock().unwrap() = None;
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_name_from_the_other_side_stays_in_the_folder() {
        let d = std::env::temp_dir().join(format!("marigold-save-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        for (n, is) in [("a.txt", "a.txt"), ("a.txt", "a (2).txt"), ("../../b.txt", "_.._b.txt"), ("c:\\x\\y.txt", "c__x_y.txt"), ("..", "file "), ("nul.txt", "file nul.txt")] {
            let p = super::save(&d, n, b"x").unwrap();
            assert_eq!((p.parent().unwrap(), p.file_name().unwrap().to_str().unwrap()), (d.as_path(), is), "{n}");
        }
        std::fs::remove_dir_all(&d).unwrap();
    }
}
