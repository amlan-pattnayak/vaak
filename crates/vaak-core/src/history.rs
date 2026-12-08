use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};

/// A single persisted dictation entry shared between the daemon and `vaak-settings`.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct DictationRecord {
    pub id: String,
    /// UTC ISO-8601 timestamp (e.g. "2026-12-05T10:15:30Z").
    pub at: String,
    /// Friendly target app name (e.g. "WezTerm", "Notepad", "Chrome").
    pub app: String,
    /// Optional sub-target detail (e.g. "nvim", "claude" from WSL2).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
    /// "terminal" | "editor" | "browser" | "chat"
    pub kind: String,
    /// Mode ID used (e.g. "prose", "agent-light", "agent-structured", "raw", "shell-translate").
    pub mode: String,
    pub text: String,
    pub words: usize,
    /// "pasted" | "clipboard" | "failed"
    pub outcome: String,
    /// Injection method (e.g. "win32_clipboard_ctrl_v", "tmux_paste", "nvim_put", "plugin:...").
    #[serde(default)]
    pub method: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
    /// Duration of retained audio clip in ms; None once pruned or if audio retention is 0.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub audio_ms: Option<u64>,
    pub total_ms: u64,
}

/// Persistent store for recent dictations (`history/history.json`) and recent WAV clips (`history/audio/<id>.wav`).
pub struct HistoryStore {
    root: PathBuf,
    records: Vec<DictationRecord>,
    text_limit: usize,
    audio_limit: usize,
}

impl HistoryStore {
    pub fn open(config_root: &Path, text_limit: usize, audio_limit: usize) -> Result<Self> {
        let root = config_root.join("history");
        let records = Self::read_records(&root).unwrap_or_default();
        Ok(Self {
            root,
            records,
            text_limit,
            audio_limit,
        })
    }

    pub fn set_limits(&mut self, text_limit: usize, audio_limit: usize) -> Result<()> {
        self.text_limit = text_limit;
        self.audio_limit = audio_limit;
        self.enforce_limits()?;
        self.persist()
    }

    pub fn records(&self) -> &[DictationRecord] {
        &self.records
    }

    pub fn get(&self, id: &str) -> Option<&DictationRecord> {
        self.records.iter().find(|r| r.id == id)
    }

    pub fn latest(&self) -> Option<&DictationRecord> {
        self.records.first()
    }

    pub fn audio_path(&self, id: &str) -> PathBuf {
        self.root.join("audio").join(format!("{id}.wav"))
    }

    pub fn read_audio(&self, id: &str) -> Result<Vec<u8>> {
        let path = self.audio_path(id);
        fs::read(&path).with_context(|| format!("audio clip not found at {}", path.display()))
    }

    pub fn push(&mut self, mut record: DictationRecord, wav_bytes: Option<&[u8]>) -> Result<()> {
        if self.text_limit == 0 {
            return Ok(());
        }

        if self.audio_limit > 0 {
            if let Some(wav) = wav_bytes {
                let audio_dir = self.root.join("audio");
                fs::create_dir_all(&audio_dir)?;
                fs::write(self.audio_path(&record.id), wav)?;
            } else {
                record.audio_ms = None;
            }
        } else {
            record.audio_ms = None;
        }

        // Most recent first (matches Settings History UI).
        self.records.insert(0, record);
        self.enforce_limits()?;
        self.persist()
    }

    /// Deletes one dictation and its audio clip. Returns false when no record has that id.
    pub fn remove(&mut self, id: &str) -> Result<bool> {
        let before = self.records.len();
        self.records.retain(|r| r.id != id);
        if self.records.len() == before {
            return Ok(false);
        }
        let _ = fs::remove_file(self.audio_path(id));
        self.persist()?;
        Ok(true)
    }

    /// Re-reads `history.json`, for when another process (the settings window) changed it. A file that can't be read
    /// leaves the records in memory as they were, so a bad read never empties history.
    pub fn reload(&mut self) {
        if let Ok(records) = Self::read_records(&self.root) {
            self.records = records;
        }
    }

    pub fn clear(&mut self) -> Result<()> {
        self.records.clear();
        let audio_dir = self.root.join("audio");
        if audio_dir.exists() {
            let _ = fs::remove_dir_all(&audio_dir);
        }
        self.persist()
    }

    fn enforce_limits(&mut self) -> Result<()> {
        if self.records.len() > self.text_limit {
            self.records.truncate(self.text_limit);
        }

        let audio_dir = self.root.join("audio");
        let mut kept_audio_ids = HashSet::new();
        let mut kept_audio = 0usize;
        for rec in &mut self.records {
            if rec.audio_ms.is_some() {
                let wav_path = audio_dir.join(format!("{}.wav", rec.id));
                if kept_audio < self.audio_limit && wav_path.exists() {
                    kept_audio += 1;
                    kept_audio_ids.insert(rec.id.clone());
                } else {
                    rec.audio_ms = None;
                }
            }
        }

        if let Ok(entries) = fs::read_dir(&audio_dir) {
            for entry in entries.flatten() {
                let path = entry.path();
                let stem = path
                    .file_stem()
                    .and_then(|s| s.to_str())
                    .unwrap_or_default();
                if !kept_audio_ids.contains(stem) {
                    let _ = fs::remove_file(path);
                }
            }
        }

        Ok(())
    }

    fn persist(&self) -> Result<()> {
        fs::create_dir_all(&self.root)?;
        let path = self.root.join("history.json");
        let tmp = self.root.join("history.json.tmp");
        let json = serde_json::to_string_pretty(&self.records)?;
        fs::write(&tmp, json)?;
        fs::rename(&tmp, &path)?;
        Ok(())
    }

    fn read_records(root: &Path) -> Result<Vec<DictationRecord>> {
        let path = root.join("history.json");
        if !path.exists() {
            return Ok(Vec::new());
        }
        let raw = fs::read_to_string(&path)?;
        let parsed: Vec<DictationRecord> = serde_json::from_str(&raw)?;
        Ok(parsed)
    }
}

/// Generates a compact monotonic-ish string ID based on unix milliseconds.
pub fn new_record_id() -> String {
    let ms = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis();
    format!("d{ms}")
}

/// Formats the current UTC time as RFC3339 / ISO-8601 (`YYYY-MM-DDTHH:MM:SSZ`) without external crates.
pub fn now_iso_utc() -> String {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();
    format_unix_utc(secs)
}

fn format_unix_utc(unix_secs: u64) -> String {
    let days = (unix_secs / 86_400) as i64;
    let rem = unix_secs % 86_400;
    let hour = rem / 3_600;
    let min = (rem % 3_600) / 60;
    let sec = rem % 60;

    // Howard Hinnant's civil-from-days algorithm (exact Gregorian calendar).
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let y = (yoe as i64) + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = if month <= 2 { y + 1 } else { y };

    format!("{year:04}-{month:02}-{day:02}T{hour:02}:{min:02}:{sec:02}Z")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_known_utc_timestamps() {
        assert_eq!(format_unix_utc(0), "1970-01-01T00:00:00Z");
        assert_eq!(format_unix_utc(1_735_689_600), "2025-01-01T00:00:00Z");
    }

    #[test]
    fn persists_trims_and_prunes_audio() {
        let dir = std::env::temp_dir().join(format!("vaak_hist_test_{}", new_record_id()));
        let mut store = HistoryStore::open(&dir, 3, 1).unwrap();

        for i in 1..=4 {
            let rec = DictationRecord {
                id: format!("r{i}"),
                at: "2026-12-05T00:00:00Z".into(),
                app: "WezTerm".into(),
                detail: Some("nvim".into()),
                kind: "terminal".into(),
                mode: "agent-light".into(),
                text: format!("utterance {i}"),
                words: 2,
                outcome: "pasted".into(),
                method: "tmux_paste".into(),
                note: None,
                audio_ms: Some(1200),
                total_ms: 520,
            };
            store.push(rec, Some(b"RIFFfakewav")).unwrap();
        }

        assert_eq!(store.records().len(), 3);
        assert_eq!(store.records()[0].id, "r4");
        assert_eq!(store.records()[0].audio_ms, Some(1200));
        assert_eq!(store.records()[1].audio_ms, None);
        assert!(store.audio_path("r4").exists());
        assert!(!store.audio_path("r3").exists());

        let reloaded = HistoryStore::open(&dir, 3, 1).unwrap();
        assert_eq!(reloaded.records().len(), 3);
        assert_eq!(reloaded.records()[0].id, "r4");

        let _ = fs::remove_dir_all(&dir);
    }

    fn record(id: &str) -> DictationRecord {
        DictationRecord {
            id: id.into(),
            at: "2026-12-09T00:00:00Z".into(),
            app: "Chrome".into(),
            detail: None,
            kind: "app".into(),
            mode: "prose".into(),
            text: format!("text {id}"),
            words: 2,
            outcome: "pasted".into(),
            method: "win32_clipboard_ctrl_v".into(),
            note: None,
            audio_ms: Some(900),
            total_ms: 400,
        }
    }

    /// The settings window deletes from history.json while the daemon holds its own copy: the daemon's reload must
    /// see the delete, so its next write doesn't bring the record back.
    #[test]
    fn remove_deletes_record_and_audio_and_reload_sees_it() {
        let dir = std::env::temp_dir().join(format!("vaak_hist_rm_{}", new_record_id()));
        let mut daemon = HistoryStore::open(&dir, 10, 10).unwrap();
        daemon.push(record("a"), Some(b"RIFFa")).unwrap();
        daemon.push(record("b"), Some(b"RIFFb")).unwrap();

        let mut settings = HistoryStore::open(&dir, 10, 10).unwrap();
        assert!(settings.remove("a").unwrap());
        assert!(!settings.remove("a").unwrap());
        assert!(!settings.audio_path("a").exists());
        assert!(settings.audio_path("b").exists());

        daemon.reload();
        daemon.set_limits(10, 10).unwrap();
        let ids: Vec<_> = HistoryStore::open(&dir, 10, 10).unwrap().records().iter().map(|r| r.id.clone()).collect();
        assert_eq!(ids, vec!["b".to_string()]);

        let _ = fs::remove_dir_all(&dir);
    }
}
