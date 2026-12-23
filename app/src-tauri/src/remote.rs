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
    serde_json::json!({ "on": on, "runs": state.is_some(), "guest": read("guest.json"), "state": state })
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

#[tauri::command]
pub fn remote_leave(joined: State<'_, Joined>) {
    *joined.0.lock().unwrap() = None;
}
