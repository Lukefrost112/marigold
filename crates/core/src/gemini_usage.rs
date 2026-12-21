//! Gemini (agy) usage, from agy's own status line.
//!
//! agy runs a status-line command and gives it a JSON object on stdin; its
//! `quota` block carries Google's real numbers for the account
//! (`gemini-5h` and `gemini-weekly`: `remaining_fraction`, `reset_time`), plus
//! `plan_tier` and the model. Marigold starts its Gemini sessions with a one-run
//! setting (`agy --settings`, never saved to agy's settings file) that points
//! the status line at `marigold statusline --agy` ([`run`]). It writes
//! `~/.local/state/gemini-usage.json` (no email or other personal details) for
//! Marigold's footer, and prints one short line for agy's own footer.
//!
//! A reset time of 1970 means "unknown" (agy sends it for buckets that don't
//! apply); those windows are left out rather than shown as a made-up number.

use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::io::Read;
use std::path::PathBuf;

/// One quota window: how much of it is used, and when it resets.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Window {
    /// 0..100, rounded to one decimal.
    pub used_percent: f64,
    /// Unix seconds of the reset.
    pub resets_at: i64,
}

/// What `~/.local/state/gemini-usage.json` holds.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct GeminiUsage {
    /// Unix ms when agy last reported it.
    pub updated_ms: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub plan: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub five_hour: Option<Window>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub weekly: Option<Window>,
}

/// The JSON file. `MARIGOLD_GEMINI_USAGE_FILE` overrides it (tests).
pub fn path() -> PathBuf {
    if let Some(p) = std::env::var_os("MARIGOLD_GEMINI_USAGE_FILE") {
        return PathBuf::from(p);
    }
    crate::paths::home().join(".local/state/gemini-usage.json")
}

/// The agy status-line command Marigold gives its Gemini sessions.
pub const STATUSLINE_COMMAND: &str = "marigold statusline --agy";

/// The `--settings` value that turns it on for one agy run.
pub fn settings_arg() -> String {
    serde_json::json!({ "statusLine": { "type": "command", "command": STATUSLINE_COMMAND } }).to_string()
}

fn window(q: &Value, key: &str) -> Option<Window> {
    let w = q.get(key)?;
    let remaining = w.get("remaining_fraction")?.as_f64()?;
    let reset = w.get("reset_time")?.as_str()?;
    let resets_at = parse_rfc3339(reset)?;
    // 1970 = agy's "no reset known" (unused buckets): not a real window.
    if resets_at <= 0 || !(0.0..=1.0).contains(&remaining) {
        return None;
    }
    let used = ((1.0 - remaining) * 1000.0).round() / 10.0;
    Some(Window { used_percent: used, resets_at })
}

/// agy's status-line JSON → what we keep. `None` if it has no usable quota.
pub fn from_statusline(v: &Value, now_ms: u64) -> Option<GeminiUsage> {
    let q = v.get("quota")?;
    let five_hour = window(q, "gemini-5h");
    let weekly = window(q, "gemini-weekly");
    if five_hour.is_none() && weekly.is_none() {
        return None;
    }
    let s = |k: &str| v.get(k).and_then(Value::as_str).filter(|s| !s.is_empty()).map(str::to_owned);
    let model = v.get("model").and_then(|m| m.get("display_name")).and_then(Value::as_str).map(str::to_owned);
    Some(GeminiUsage { updated_ms: now_ms, plan: s("plan_tier"), model, five_hour, weekly })
}

/// The one line agy shows in its own footer.
pub fn footer_line(u: &GeminiUsage) -> String {
    let mut parts = Vec::new();
    if let Some(m) = &u.model {
        parts.push(m.clone());
    }
    if let Some(w) = &u.five_hour {
        parts.push(format!("5h {:.0}%", w.used_percent));
    }
    if let Some(w) = &u.weekly {
        parts.push(format!("week {:.0}%", w.used_percent));
    }
    parts.join(" · ")
}

/// Read the file (for Marigold's footer). `None` if missing or unreadable.
pub fn read() -> Option<GeminiUsage> {
    serde_json::from_slice(&std::fs::read(path()).ok()?).ok()
}

/// `marigold statusline --agy`: never fails, prints at most one line.
pub fn run() {
    let mut input = Vec::new();
    if std::io::stdin().take(1024 * 1024).read_to_end(&mut input).is_err() {
        return;
    }
    let Ok(v) = serde_json::from_slice::<Value>(&input) else { return };
    let Some(u) = from_statusline(&v, crate::live::now_ms()) else {
        // Still say which model, so agy's footer isn't empty.
        if let Some(m) = v.get("model").and_then(|m| m.get("display_name")).and_then(Value::as_str) {
            println!("{m}");
        }
        return;
    };
    let p = path();
    if let Some(dir) = p.parent() {
        let _ = std::fs::create_dir_all(dir);
        let tmp = dir.join(format!(".gemini-usage.{}.tmp", std::process::id()));
        if let Ok(bytes) = serde_json::to_vec_pretty(&u)
            && std::fs::write(&tmp, bytes).is_ok()
        {
            let _ = std::fs::rename(&tmp, &p);
        }
    }
    println!("{}", footer_line(&u));
}

/// "2026-12-05T17:01:27Z" (UTC, optional fraction) → Unix seconds.
pub fn parse_rfc3339(s: &str) -> Option<i64> {
    let s = s.trim();
    let (date, time) = s.split_once('T')?;
    let time = time.strip_suffix('Z')?;
    let time = time.split('.').next()?;
    let d: Vec<i64> = date.split('-').map(|x| x.parse().ok()).collect::<Option<_>>()?;
    let t: Vec<i64> = time.split(':').map(|x| x.parse().ok()).collect::<Option<_>>()?;
    if d.len() != 3 || t.len() != 3 {
        return None;
    }
    let (y, m, day) = (d[0], d[1], d[2]);
    // Days from civil (Howard Hinnant's algorithm).
    let y2 = if m <= 2 { y - 1 } else { y };
    let era = if y2 >= 0 { y2 } else { y2 - 399 } / 400;
    let yoe = y2 - era * 400;
    let mp = (m + 9) % 12;
    let doy = (153 * mp + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146097 + doe - 719468;
    Some(days * 86400 + t[0] * 3600 + t[1] * 60 + t[2])
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn sample() -> Value {
        // The shape agy 1.5.25 sends (5 Dec 2026), email left out.
        json!({
            "model": {"id": "Gemini 4 Neon (High)", "display_name": "Gemini 4 Neon (High)", "effort": "high"},
            "plan_tier": "Google AI Pro",
            "quota": {
                "3p-5h": {"remaining_fraction": 1, "reset_time": "1970-01-01T00:00:00Z", "reset_in_seconds": 0},
                "gemini-5h": {"remaining_fraction": 0.18527746, "reset_time": "2026-12-05T17:01:27Z", "reset_in_seconds": 1404},
                "gemini-weekly": {"remaining_fraction": 0.69996065, "reset_time": "2026-12-10T10:33:04Z", "reset_in_seconds": 410101}
            }
        })
    }

    #[test]
    fn real_quota_becomes_used_percent_and_reset_times() {
        let u = from_statusline(&sample(), 7).unwrap();
        assert_eq!(u.updated_ms, 7);
        assert_eq!(u.plan.as_deref(), Some("Google AI Pro"));
        assert_eq!(u.five_hour, Some(Window { used_percent: 81.5, resets_at: 1796490087 }));
        assert_eq!(u.weekly.as_ref().unwrap().used_percent, 30.0);
        assert_eq!(footer_line(&u), "Gemini 4 Neon (High) · 5h 82% · week 30%");
        // Nothing personal is kept.
        let saved = serde_json::to_string(&u).unwrap();
        assert!(!saved.contains('@'));
    }

    #[test]
    fn unknown_windows_are_left_out_not_made_up() {
        let v = json!({"quota": {"gemini-5h": {"remaining_fraction": 1, "reset_time": "1970-01-01T00:00:00Z"}}});
        assert_eq!(from_statusline(&v, 1), None);
        assert_eq!(from_statusline(&json!({"model": {"display_name": "X"}}), 1), None);
    }

    #[test]
    fn rfc3339_parses_utc_with_and_without_fraction() {
        assert_eq!(parse_rfc3339("1970-01-01T00:00:00Z"), Some(0));
        assert_eq!(parse_rfc3339("2026-12-05T17:01:27Z"), Some(1796490087));
        assert_eq!(parse_rfc3339("2026-12-05T17:01:27.5Z"), Some(1796490087));
        assert_eq!(parse_rfc3339("2026-12-05 17:01"), None);
    }

    #[test]
    fn the_settings_arg_points_agy_at_marigold() {
        let v: Value = serde_json::from_str(&settings_arg()).unwrap();
        assert_eq!(v["statusLine"]["command"], STATUSLINE_COMMAND);
    }
}
