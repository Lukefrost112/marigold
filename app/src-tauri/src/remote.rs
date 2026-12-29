//! Remote mode, both halves: the owner's switches (a program in Linux does the work, `remote/`), and the guest's line to
//! somebody else's Marigold, which runs in this one and needs no Linux.
use marigold_core::{client, paths};
use marigold_remote::guest::{self, Guest, News};
use marigold_remote::lend::{Change, Here, Lend};
use marigold_remote::wire::{self, Ask};
use std::sync::{Arc, Mutex};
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
    serde_json::json!({ "on": on, "full_until": rights["full_until"].as_u64().filter(|t| on && now < *t), "trust": Some(&rights["trust"]).filter(|t| on && t.is_object() && t["key"] == rights["whose"] && t["until"].as_u64().is_none_or(|u| now < u)).map(|t| serde_json::json!({ "until": t["until"] })), "runs": state.is_some(), "guest": read("guest.json"), "wishes": read("wishes.json").and_then(|w| w.as_array().map(|l| l.iter().filter(|w| w["no"] != true).count())).unwrap_or(0), "lend": rights["lend"], "state": state })
}

#[derive(Default)]
pub struct Joined(Mutex<Option<(Guest, Arc<Lend>)>>);

/// The files of a project, as they would go to the guest's computer: looked at before a yes.
#[tauri::command(async)]
pub fn remote_files(dir: String) -> Result<serde_json::Value, String> {
    let out = client::run_beside("marigold-remote", &["files", &dir]).map_err(|e| format!("{e:#}"))?;
    serde_json::from_str(&out).map_err(|e| e.to_string())
}

/// The guest lends this computer: "state", "test", or one change. Only this window says it; the owner has no word for any of it.
#[tauri::command(async)]
pub fn remote_lend(joined: State<'_, Joined>, what: serde_json::Value) -> Result<serde_json::Value, String> {
    let l = joined.0.lock().unwrap().as_ref().map(|j| j.1.clone()).ok_or("There is no connection.")?;
    match what.as_str() {
        Some("state") => Ok(l.state()),
        Some("test") => l.test().map_err(|e| format!("{e:#}")),
        _ => {
            let c: Change = serde_json::from_value(what).map_err(|e| e.to_string())?;
            l.change(c).map(|()| l.state()).map_err(|e| format!("{e:#}"))
        }
    }
}

/// Marigold's remote program in this computer's Linux.
fn in_linux(args: &[&str]) -> std::process::Command {
    #[cfg(windows)]
    let program = { let h = client::linux_helper(); format!("{}/marigold-remote", h.rsplit_once('/').map_or("", |p| p.0)) };
    #[cfg(not(windows))]
    let program = "marigold-remote".to_string();
    let mut c = paths::linux_command(&program);
    c.args(args);
    c
}

#[cfg(windows)]
fn charging() -> bool {
    use windows_sys::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};
    // SAFETY: a plain struct, filled by the call. 0: on the battery; 255: unknown, as on a computer without one.
    unsafe { let mut s: SYSTEM_POWER_STATUS = std::mem::zeroed(); GetSystemPowerStatus(&mut s) == 0 || s.ACLineStatus != 0 }
}

/// A game, a film or a presentation has the whole screen.
#[cfg(windows)]
pub fn full_screen() -> bool {
    use windows_sys::Win32::UI::Shell::{QUNS_BUSY, QUNS_PRESENTATION_MODE, QUNS_RUNNING_D3D_FULL_SCREEN, SHQueryUserNotificationState};
    let mut s = 0;
    // SAFETY: it writes one number.
    unsafe { SHQueryUserNotificationState(&mut s) == 0 && [QUNS_BUSY, QUNS_PRESENTATION_MODE, QUNS_RUNNING_D3D_FULL_SCREEN].contains(&s) }
}

#[cfg(not(windows))]
fn charging() -> bool { true }
#[cfg(not(windows))]
pub fn full_screen() -> bool { false }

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
    let secret = secret(&key).map_err(|e| format!("{e:#}"))?;
    let me = app.clone();
    let here = Here { start: Box::new(in_linux), charging: Box::new(charging), gaming: Box::new(full_screen), changed: Box::new(move || { let _ = me.emit("remote-lend", ()); }) };
    let lend = Arc::new(Lend::new(key.with_file_name("helper"), owner.to_string(), here));
    *slot = Some((
        guest::start(owner, secret, key.with_file_name("pages"), lend.clone(), move |n| {
            let _ = match n {
                News::Line(l) => to.emit("remote-line", l),
                News::Tell(t) => to.emit("remote-tell", t),
            };
        })
        .map_err(|e| format!("{e:#}"))?,
        lend,
    ));
    Ok(())
}

/// Who this computer is to the owner. On Windows it stands with the passwords, not in a file.
#[cfg(windows)]
fn secret(file: &std::path::Path) -> anyhow::Result<wire::SecretKey> {
    let name = std::env::var("MARIGOLD_GUEST_VAULT").unwrap_or("Marigold remote guest".into());
    if let Some(k) = vault::get(&name).and_then(|b| wire::key_of(&b)) { return Ok(k) }
    // One of before 0.1.29 moves over: the owner knows that one.
    let k = if file.is_file() { wire::key(file)? } else { wire::new_key() };
    if vault::put(&name, &k.to_bytes()) && vault::get(&name).as_deref() == Some(&k.to_bytes()[..]) {
        let _ = std::fs::remove_file(file);
        return Ok(k);
    }
    // It takes nothing (a company can forbid that): the file then, as before.
    wire::key(file)
}

#[cfg(not(windows))]
fn secret(file: &std::path::Path) -> anyhow::Result<wire::SecretKey> {
    wire::key(file)
}

/// Windows' own store for passwords (Credential Manager), which it keeps encrypted for this user.
#[cfg(windows)]
mod vault {
    use windows_sys::Win32::Security::Credentials::{CRED_PERSIST_LOCAL_MACHINE, CRED_TYPE_GENERIC, CREDENTIALW, CredFree, CredReadW, CredWriteW};

    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain([0]).collect()
    }

    pub fn get(name: &str) -> Option<Vec<u8>> {
        let mut c: *mut CREDENTIALW = std::ptr::null_mut();
        // SAFETY: the name ends with a zero; what comes back is copied before it is freed.
        unsafe {
            if CredReadW(wide(name).as_ptr(), CRED_TYPE_GENERIC, 0, &mut c) == 0 || c.is_null() { return None }
            let b = (!(*c).CredentialBlob.is_null()).then(|| std::slice::from_raw_parts((*c).CredentialBlob, (*c).CredentialBlobSize as usize).to_vec());
            CredFree(c.cast());
            b
        }
    }

    pub fn put(name: &str, secret: &[u8]) -> bool {
        let (mut name, mut user, mut b) = (wide(name), wide("guest"), secret.to_vec());
        // SAFETY: all of it is only read, and lives until the call is over.
        unsafe {
            let c = CREDENTIALW { Type: CRED_TYPE_GENERIC, TargetName: name.as_mut_ptr(), CredentialBlobSize: b.len() as u32, CredentialBlob: b.as_mut_ptr(), Persist: CRED_PERSIST_LOCAL_MACHINE, UserName: user.as_mut_ptr(), ..std::mem::zeroed() };
            CredWriteW(&c, 0) != 0
        }
    }
}

#[tauri::command]
pub fn remote_ask(joined: State<'_, Joined>, ask: Ask) -> Result<(), String> {
    joined.0.lock().unwrap().as_ref().ok_or("There is no connection.")?.0.ask(ask)
}

/// A page of a session, in this computer's browser. A test gets its address and no browser.
#[tauri::command(async)]
pub fn remote_page(app: AppHandle, joined: State<'_, Joined>, name: String, port: u16) -> Result<String, String> {
    let g = joined.0.lock().unwrap().as_ref().map(|j| j.0.clone()).ok_or("There is no connection.")?;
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
