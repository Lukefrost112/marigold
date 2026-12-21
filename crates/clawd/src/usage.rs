//! Claude's weekly usage, the daily pace and local times, shared by both windows
//! (Marigold's footer strip and Marigold's sidebar).
//!
//! Reads `~/.local/state/claude-usage.json` (written by the owner's status-line
//! script: `seven_day.percent`, `seven_day.resets_at` as RFC 3339 UTC) once a
//! minute on a background thread. Missing or unreadable file: no line.

use std::path::PathBuf;

/// Daily pace step in percent (see `Usage::daily_line`).
pub const DAILY_STEP: i64 = 10;

/// Unix seconds now.
pub fn now_secs() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0)
}

/// A session's model line, written by the wallband mod for sessions run by
/// Clawd Desk: `~/.local/state/claude-line/<session>.json` =
/// `{"model": "Opus 5.5", "effort": "medium"}`. `(model, effort)`.
pub fn read_model_line(session: &str) -> Option<(String, String)> {
    let safe: String = session.chars().map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '_' || c == '.' { c } else { '_' }).collect();
    let home = crate::paths::home();
    let bytes = std::fs::read(home.join(".local/state/claude-line").join(format!("{safe}.json"))).ok()?;
    parse_model_line(&bytes)
}

pub fn parse_model_line(bytes: &[u8]) -> Option<(String, String)> {
    let v: serde_json::Value = serde_json::from_slice(bytes).ok()?;
    let model = v.get("model")?.as_str()?.to_string();
    let effort = v.get("effort").and_then(|e| e.as_str()).unwrap_or("").to_string();
    (!model.is_empty()).then_some((model, effort))
}

#[derive(Debug, Clone, PartialEq)]
pub struct Usage {
    pub percent: f64,
    /// Unix seconds of the weekly reset, when known.
    pub resets_at: Option<i64>,
    /// the user's own estimated share (from `claude-split`, ~/.local/state/claude-split.json) when fresh;
    /// the rest of `percent` is everyone else on the account. The daily pace uses this when known.
    pub mine: Option<f64>,
    /// Low end of claude-split's range (`mine_low`); `mine` is the high end. Shown as "you 32–41%".
    pub mine_low: Option<f64>,
}

/// How loud the meter is: neutral below 80%, amber from 80%, red from 90%
/// (colour only when it matters; the number always says it).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Level {
    Calm,
    Warn,
    High,
}

impl Usage {
    pub fn level(&self) -> Level {
        // The rounded number, so the colour matches the "80%" on screen.
        let p = self.percent.round();
        if p >= 90.0 {
            Level::High
        } else if p >= 80.0 {
            Level::Warn
        } else {
            Level::Calm
        }
    }

    /// the user's daily pace (19 Nov): day N of the weekly window allows N x 10%
    /// (day 1 = 10%, day 7 = 70%). `(day, line)`, or `None` when the reset time
    /// is unknown or `now` is outside the window (stale file). Same rule as the
    /// usage-guard mod's reminder (~/.claude/mods/usage-guard).
    pub fn daily_line(&self, now: i64) -> Option<(i64, i64)> {
        let reset = self.resets_at?;
        let start = reset - 7 * 86_400;
        if now < start || now >= reset {
            return None;
        }
        let day = ((now - start) / 86_400 + 1).clamp(1, 7);
        Some((day, day * DAILY_STEP))
    }

    /// The number the daily pace is checked against: the user's share when known, else the account total.
    pub fn paced(&self) -> f64 {
        self.mine.unwrap_or(self.percent)
    }

    /// Others' share (account total minus the user's), when the split is known.
    pub fn others(&self) -> Option<f64> {
        self.mine.map(|m| (self.percent - m).max(0.0))
    }

    /// Over today's line (the rounded number on screen is above it).
    pub fn over_pace(&self, now: i64) -> Option<(i64, i64)> {
        self.daily_line(now).filter(|&(_, line)| self.paced().round() as i64 > line)
    }

    /// `level`, but red whenever the week is over today's pace line.
    pub fn level_at(&self, now: i64) -> Level {
        if self.over_pace(now).is_some() { Level::High } else { self.level() }
    }

    /// "Week 43% · resets Wed 01:00" (`when` turns unix seconds into local "Wed 01:00").
    pub fn text(&self, when: impl Fn(i64) -> Option<String>) -> String {
        let pct = format!("Week {}%", self.percent.round() as i64);
        match self.resets_at.and_then(when) {
            Some(day) => format!("{pct} · resets {day}"),
            None => pct,
        }
    }
}

pub fn path() -> PathBuf {
    if let Some(p) = std::env::var_os("CLAWD_USAGE_FILE") {
        return PathBuf::from(p);
    }
    crate::paths::home().join(".local/state/claude-usage.json")
}

/// Parse the usage file's JSON.
pub fn parse(bytes: &[u8]) -> Option<Usage> {
    let v: serde_json::Value = serde_json::from_slice(bytes).ok()?;
    let week = v.get("seven_day")?;
    let percent = week.get("percent")?.as_f64()?;
    let resets_at = week.get("resets_at").and_then(|r| r.as_i64().or_else(|| r.as_str().and_then(parse_rfc3339)));
    Some(Usage { percent, resets_at, mine: None, mine_low: None })
}

pub fn split_path() -> PathBuf {
    crate::paths::home().join(".local/state/claude-split.json")
}

/// the user's share from claude-split.json: only when it is under 20 minutes old and for the same weekly window.
pub fn parse_split(bytes: &[u8], resets_at: Option<i64>, now: i64) -> Option<f64> {
    let v: serde_json::Value = serde_json::from_slice(bytes).ok()?;
    let updated = parse_rfc3339(v.get("updated")?.as_str()?)?;
    let window = parse_rfc3339(v.get("resets_at")?.as_str()?)?;
    if now - updated > 20 * 60 || resets_at.is_some_and(|r| (r - window).abs() > 3600) {
        return None;
    }
    v.get("mine")?.as_f64()
}

/// The low end of the share range (`mine_low`, claude-split v3), under the same freshness rules as `parse_split`.
pub fn parse_split_low(bytes: &[u8], resets_at: Option<i64>, now: i64) -> Option<f64> {
    parse_split(bytes, resets_at, now)?;
    let v: serde_json::Value = serde_json::from_slice(bytes).ok()?;
    v.get("mine_low")?.as_f64()
}

/// "2026-11-18T23:00:00.000Z" -> unix seconds (UTC only, which is what the file has).
pub fn parse_rfc3339(s: &str) -> Option<i64> {
    let (date, time) = s.split_once('T')?;
    let mut d = date.split('-').map(|x| x.parse::<i64>().ok());
    let (y, m, day) = (d.next()??, d.next()??, d.next()??);
    let time = time.trim_end_matches('Z');
    let time = time.split(['+', '.']).next()?;
    let mut t = time.split(':').map(|x| x.parse::<i64>().ok());
    let (hh, mm, ss) = (t.next()??, t.next()??, t.next().flatten().unwrap_or(0));
    // Days from civil (Howard Hinnant's algorithm).
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let mp = (m + 9) % 12;
    let doy = (153 * mp + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146_097 + doe - 719_468;
    Some(days * 86_400 + hh * 3600 + mm * 60 + ss)
}

// musl's note about a wider time_t: nothing here is passed on to C code built otherwise.
#[allow(deprecated)]
fn local_tm(t: i64) -> Option<libc::tm> {
    let mut tm: libc::tm = unsafe { std::mem::zeroed() };
    let tt: libc::time_t = t as libc::time_t;
    // SAFETY: localtime_r / localtime_s write only into `tm`.
    #[cfg(unix)]
    let ok = unsafe { !libc::localtime_r(&tt, &mut tm).is_null() };
    #[cfg(not(unix))]
    let ok = unsafe { libc::localtime_s(&mut tm, &tt) } == 0;
    ok.then_some(tm)
}

const DAYS: [&str; 7] = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"];

/// The local weekday name of unix time `t` (the system time zone).
pub fn local_weekday(t: i64) -> Option<&'static str> {
    local_tm(t).map(|tm| DAYS[tm.tm_wday.rem_euclid(7) as usize])
}

/// "Thu 01:00": local weekday and time of unix time `t`.
pub fn local_day_time(t: i64) -> Option<String> {
    local_tm(t).map(|tm| format!("{} {:02}:{:02}", DAYS[tm.tm_wday.rem_euclid(7) as usize], tm.tm_hour, tm.tm_min))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_real_file_shape() {
        let u = parse(br#"{"updated":"2026-11-13T22:48:23.296Z","context_percent":41,"seven_day":{"percent":43,"resets_at":"2026-11-18T23:00:00.000Z"}}"#).unwrap();
        assert_eq!(u.percent, 43.0);
        assert_eq!(u.resets_at, Some(1_795_042_800));
        assert_eq!(u.text(|_| Some("Wed 01:00".into())), "Week 43% · resets Wed 01:00");
        assert_eq!(Usage { resets_at: None, ..u.clone() }.text(|_| None), "Week 43%");
        assert!(parse(b"{}").is_none());
        assert!(parse(b"not json").is_none());
    }

    #[test]
    fn levels_follow_the_thresholds() {
        let at = |p| Usage { percent: p, resets_at: None, mine: None, mine_low: None }.level();
        assert_eq!(at(63.0), Level::Calm);
        assert_eq!(at(79.4), Level::Calm);
        assert_eq!(at(79.6), Level::Warn, "shows as 80%");
        assert_eq!(at(80.0), Level::Warn);
        assert_eq!(at(89.0), Level::Warn);
        assert_eq!(at(90.0), Level::High);
    }

    #[test]
    fn model_line_file() {
        assert_eq!(parse_model_line(br#"{"model":"Opus 5.5","effort":"medium"}"#), Some(("Opus 5.5".into(), "medium".into())));
        assert_eq!(parse_model_line(br#"{"model":"Opus 5.5"}"#), Some(("Opus 5.5".into(), String::new())));
        assert_eq!(parse_model_line(br#"{"model":""}"#), None);
        assert_eq!(parse_model_line(b"nope"), None);
    }

    #[test]
    fn daily_pace_line() {
        // Window resets 2026-11-26 01:00 local = 2026-11-25T23:00Z, so it began 2026-11-18T23:00Z.
        let reset = parse_rfc3339("2026-11-25T23:00:00Z").unwrap();
        let start = reset - 7 * 86_400;
        let u = |p| Usage { percent: p, resets_at: Some(reset), mine: None, mine_low: None };
        assert_eq!(u(5.0).daily_line(start + 3600), Some((1, 10)));
        assert_eq!(u(5.0).daily_line(start + 86_400 + 1), Some((2, 20)));
        assert_eq!(u(5.0).daily_line(reset - 1), Some((7, 70)));
        assert_eq!(u(5.0).daily_line(reset), None, "stale file after the reset");
        assert_eq!(Usage { percent: 5.0, resets_at: None, mine: None, mine_low: None }.daily_line(start), None);
        assert_eq!(u(10.0).over_pace(start + 3600), None, "at the line is fine");
        assert_eq!(u(11.0).over_pace(start + 3600), Some((1, 10)));
        assert_eq!(u(11.0).level_at(start + 3600), Level::High);
        assert_eq!(u(11.0).level_at(start + 86_400 + 1), Level::Calm);
    }

    #[test]
    fn rfc3339_and_weekdays() {
        assert_eq!(parse_rfc3339("1970-01-01T00:00:00Z"), Some(0));
        assert_eq!(parse_rfc3339("2000-03-01T12:30:15.5Z"), Some(951_913_815));
        // 2026-11-18 12:00 UTC is a Wednesday everywhere from UTC-11 to UTC+11.
        assert_eq!(local_weekday(parse_rfc3339("2026-11-18T12:00:00Z").unwrap()), Some("Wed"));
        assert!(local_day_time(parse_rfc3339("2026-11-18T12:00:00Z").unwrap()).is_some_and(|s| s.starts_with("Wed ") && s.len() == 9));
    }
    #[test]
    fn split_share_drives_the_pace_when_fresh() {
        let reset = parse_rfc3339("2026-11-25T23:00:00Z").unwrap();
        let now = parse_rfc3339("2026-11-19T22:05:00Z").unwrap(); // day 1 -> line 10%
        let j = br#"{"updated":"2026-11-19T22:00:30Z","resets_at":"2026-11-25T23:00:00.000Z","mine":8.0}"#;
        assert_eq!(parse_split(j, Some(reset), now), Some(8.0));
        assert_eq!(parse_split(j, Some(reset), now + 3600), None, "stale after 20 min");
        assert_eq!(parse_split(j, Some(reset + 7 * 86_400), now), None, "other window");
        let u = Usage { percent: 24.0, resets_at: Some(reset), mine: Some(8.0), mine_low: None };
        assert_eq!(u.over_pace(now), None, "8% of mine is under the 10% line even though the total is 24%");
        assert_eq!(u.others(), Some(16.0));
        let total_only = Usage { mine: None, ..u.clone() };
        assert_eq!(total_only.over_pace(now), Some((1, 10)));
    }

}
