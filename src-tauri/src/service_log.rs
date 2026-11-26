//! Service log: every on-air command (operator keys and clicks, phone remote), with the wall-clock time, appended to
//! `<app data>/service-log/YYYY-MM-DD.jsonl` (UTC date). Ground truth for tuning autopilot: record the room's audio
//! during a service, then line the recording up with this log (`spikes/autopilot/log-to-truth.py`).
//! Lyrics are never written here, only ids, titles and slide positions.
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

pub struct ServiceLog {
    dir: PathBuf,
}

impl ServiceLog {
    pub fn new(dir: PathBuf) -> Self {
        Self { dir }
    }

    /// Append one line. Failures are reported and swallowed: logging must never stop the screen from changing.
    pub fn write(&self, line: serde_json::Value) {
        let ms = line["t"].as_u64().unwrap_or(0);
        if let Err(e) = append(&self.dir, ms, &line) {
            eprintln!("service log: {e}");
        }
    }
}

fn append(dir: &Path, ms: u64, line: &serde_json::Value) -> std::io::Result<()> {
    std::fs::create_dir_all(dir)?;
    let mut f = std::fs::OpenOptions::new().create(true).append(true).open(dir.join(format!("{}.jsonl", utc_date(ms))))?;
    writeln!(f, "{line}")
}

pub fn now_ms() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0)
}

/// "YYYY-MM-DD" (UTC) of a Unix time in milliseconds. Civil-from-days (H. Hinnant), to avoid a date crate.
fn utc_date(ms: u64) -> String {
    let z = (ms / 86_400_000) as i64 + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    format!("{y:04}-{m:02}-{d:02}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn utc_dates() {
        assert_eq!(utc_date(0), "1970-01-01");
        assert_eq!(utc_date(951_782_400_000), "2000-02-29");
        assert_eq!(utc_date(1_798_761_599_999), "2026-12-31");
        assert_eq!(utc_date(1_798_761_600_000), "2027-01-01");
    }

    #[test]
    fn appends_lines_to_the_day_file() {
        let dir = std::env::temp_dir().join(format!("cd-servicelog-{}", std::process::id()));
        let log = ServiceLog::new(dir.clone());
        log.write(serde_json::json!({ "t": 1_798_761_599_000u64, "cmd": { "cmd": "next" } }));
        log.write(serde_json::json!({ "t": 1_798_761_599_500u64, "cmd": { "cmd": "prev" } }));
        let text = std::fs::read_to_string(dir.join("2026-12-31.jsonl")).unwrap();
        let _ = std::fs::remove_dir_all(&dir);
        let lines: Vec<serde_json::Value> = text.lines().map(|l| serde_json::from_str(l).unwrap()).collect();
        assert_eq!(lines.len(), 2);
        assert_eq!(lines[1]["cmd"]["cmd"], "prev");
    }
}
