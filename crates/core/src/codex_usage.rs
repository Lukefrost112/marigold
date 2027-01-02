//! How much of a ChatGPT plan is used, as OpenAI says it to Codex.
//!
//! `codex app-server` answers questions of other programs, one JSON line each. Asked for the account's limits it gives a
//! percentage, how long the window is and when it begins again, and it costs nothing. What a window is called comes from its
//! length and never from its place: plans differ in which ones they have, and some have only the week. What isn't said isn't shown.

use crate::gemini_usage::Window;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::path::PathBuf;

/// What `~/.local/state/chatgpt-usage.json` holds: nothing about the person.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct ChatGptUsage {
    /// Unix ms when OpenAI said it.
    pub updated_ms: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub five_hour: Option<Window>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub weekly: Option<Window>,
}

/// The file. `MARIGOLD_CHATGPT_USAGE_FILE` overrides it (tests).
pub fn path() -> PathBuf {
    std::env::var_os("MARIGOLD_CHATGPT_USAGE_FILE").map(PathBuf::from).unwrap_or_else(|| crate::paths::home().join(".local/state/chatgpt-usage.json"))
}

pub fn read() -> Option<ChatGptUsage> {
    serde_json::from_slice(&std::fs::read(path()).ok()?).ok()
}

/// The answer to `account/rateLimits/read`. `None`: no window in it that this knows.
pub fn from_answer(v: &Value, now_ms: u64) -> Option<ChatGptUsage> {
    let limits = v.pointer("/result/rateLimitsByLimitId/codex").filter(|l| l.is_object()).or_else(|| v.pointer("/result/rateLimits"))?;
    let windows: Vec<(u64, Window)> = ["primary", "secondary"]
        .iter()
        .filter_map(|k| {
            let w = limits.get(k)?;
            let used = w.get("usedPercent")?.as_f64().filter(|u| (0.0..=1000.0).contains(u))?;
            Some((w.get("windowDurationMins")?.as_u64()?, Window { used_percent: used, resets_at: w.get("resetsAt")?.as_i64().filter(|r| *r > 0)? }))
        })
        .collect();
    // A few minutes more or less: that is how they come.
    let of = |mins: u64| windows.iter().find(|(m, _)| m.abs_diff(mins) * 50 <= mins).map(|(_, w)| w.clone());
    let (five_hour, weekly) = (of(5 * 60), of(7 * 24 * 60));
    (five_hour.is_some() || weekly.is_some()).then_some(ChatGptUsage { updated_ms: now_ms, five_hour, weekly })
}

/// Older than this, the numbers are asked for again.
#[cfg(unix)]
const FRESH_MS: u64 = 10 * 60_000;

/// `marigold limits`: ask when what we have is old. Only where somebody has signed in. True when there is something new.
#[cfg(unix)]
pub fn refresh() -> bool {
    let now = crate::live::now_ms();
    if read().is_some_and(|u| u.updated_ms + FRESH_MS > now) || !crate::codex::signed_in() {
        return false;
    }
    let Some(codex) = crate::paths::find_program_as_you("codex").map(|p| p.0) else { return false };
    let Some(u) = ask(&codex, "account/rateLimits/read").and_then(|v| from_answer(&v, now)) else { return false };
    let p = path();
    let tmp = p.with_extension(format!("json.{}", std::process::id()));
    p.parent().is_some_and(|d| std::fs::create_dir_all(d).is_ok())
        && serde_json::to_vec_pretty(&u).is_ok_and(|b| std::fs::write(&tmp, b).is_ok())
        && std::fs::rename(&tmp, &p).is_ok()
}

/// One question to a Codex of its own, which ends with the answer. It asks OpenAI: never for longer than 20 seconds.
#[cfg(unix)]
fn ask(codex: &std::path::Path, method: &str) -> Option<Value> {
    use std::io::{BufRead, BufReader, Write};
    use std::process::{Command, Stdio};
    let mut child = Command::new("timeout").arg("20").arg(codex).arg("app-server").stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().ok()?;
    let mut to = child.stdin.take()?;
    let hello = serde_json::json!({ "id": 0, "method": "initialize", "params": { "clientInfo": { "name": "marigold", "title": "Marigold", "version": env!("CARGO_PKG_VERSION") } } });
    let sent = writeln!(to, "{hello}\n{}\n{}", serde_json::json!({ "method": "initialized" }), serde_json::json!({ "id": 1, "method": method, "params": {} }));
    let answer = sent.ok().and_then(|()| BufReader::new(child.stdout.take()?).lines().map_while(Result::ok).filter_map(|l| serde_json::from_str::<Value>(&l).ok()).find(|v| v["id"] == 1));
    // Without its input it ends by itself; `timeout` sees to it otherwise.
    drop(to);
    let _ = child.kill();
    let _ = child.wait();
    answer
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_window_is_known_by_its_length() {
        let w = |p: f64, m: u64| json!({ "usedPercent": p, "windowDurationMins": m, "resetsAt": 1_798_900_000 });
        // A plan with the week alone has it in the first place.
        let u = from_answer(&json!({ "id": 1, "result": { "rateLimits": { "primary": w(12.0, 10_080), "secondary": null } } }), 5).unwrap();
        assert_eq!((u.five_hour, u.weekly.unwrap().used_percent, u.updated_ms), (None, 12.0, 5));
        let u = from_answer(&json!({ "result": { "rateLimits": { "primary": w(1.0, 300) }, "rateLimitsByLimitId": { "codex": { "primary": w(40.0, 299), "secondary": w(7.0, 10_079) }, "other": { "primary": w(99.0, 300) } } } }), 5).unwrap();
        assert_eq!((u.five_hour.unwrap().used_percent, u.weekly.unwrap().used_percent), (40.0, 7.0));
    }

    #[test]
    fn what_isnt_said_isnt_shown() {
        for v in [
            json!({ "error": { "code": -32600, "message": "codex account authentication required to read rate limits" }, "id": 1 }),
            json!({ "result": { "rateLimits": { "primary": null, "secondary": null } } }),
            json!({ "result": { "rateLimits": { "primary": { "usedPercent": 3, "windowDurationMins": null, "resetsAt": 5 } } } }),
            json!({ "result": { "rateLimits": { "primary": { "usedPercent": 3, "windowDurationMins": 43_200, "resetsAt": 5 } } } }),
            json!({ "result": { "rateLimits": { "primary": { "usedPercent": 3, "windowDurationMins": 300, "resetsAt": null } } } }),
        ] {
            assert_eq!(from_answer(&v, 1), None, "{v}");
        }
    }
}
