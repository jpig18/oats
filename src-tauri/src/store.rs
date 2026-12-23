//! What Oats keeps on disk: settings and recordings (transcript text and notes,
//! never audio).

use anyhow::{Context, Result};
use chrono::{DateTime, FixedOffset, Local};
use serde::{Deserialize, Serialize};
use std::{
    fs,
    io::Write,
    os::unix::fs::{DirBuilderExt, OpenOptionsExt},
    path::{Path, PathBuf},
};

pub fn data_dir() -> PathBuf {
    dirs::data_dir().unwrap_or_else(|| PathBuf::from(".")).join("rusty-oats")
}

/// Write a file only this user can read, replacing it atomically.
pub fn write_private(path: &Path, bytes: &[u8]) -> Result<()> {
    let dir = path.parent().context("path has no parent")?;
    fs::DirBuilder::new().recursive(true).mode(0o700).create(dir)?;
    let tmp = path.with_extension("tmp");
    let _ = fs::remove_file(&tmp);
    let mut file = fs::OpenOptions::new().write(true).create_new(true).mode(0o600).open(&tmp)?;
    file.write_all(bytes)?;
    file.sync_all()?;
    fs::rename(&tmp, path).with_context(|| format!("saving {}", path.display()))
}

// --- settings --------------------------------------------------------------

#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub model: String,
    /// ISO 639-1, or "auto".
    pub language: String,
}

impl Default for Settings {
    fn default() -> Self {
        Self { model: "small".into(), language: "en".into() }
    }
}

fn settings_path() -> PathBuf {
    dirs::config_dir().unwrap_or_else(|| PathBuf::from(".")).join("rusty-oats/settings.json")
}

pub fn load_settings() -> Settings {
    fs::read(settings_path()).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
}

pub fn save_settings(settings: &Settings) -> Result<()> {
    write_private(&settings_path(), &serde_json::to_vec_pretty(settings)?)
}

// --- recordings ------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Source {
    Mic,
    System,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Segment {
    pub id: u64,
    pub source: Source,
    pub start_ms: u64,
    pub end_ms: u64,
    pub text: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum State {
    Recording,
    /// Recorded, but not (completely) in Granola yet.
    Pending,
    Uploaded,
}

/// Progress of an upload, so a retry resumes instead of repeating steps.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Upload {
    pub upload_id: Option<String>,
    pub parts_done: usize,
    pub meeting_id: Option<String>,
    pub url: Option<String>,
    pub notes_sent: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Recording {
    pub id: String,
    pub title: String,
    pub started_at: DateTime<FixedOffset>,
    pub ended_at: Option<DateTime<FixedOffset>>,
    pub notes: String,
    pub segments: Vec<Segment>,
    pub state: State,
    #[serde(default)]
    pub upload: Upload,
    #[serde(default)]
    pub error: Option<String>,
}

impl Recording {
    pub fn new(title: String) -> Self {
        let now = Local::now();
        Self {
            id: uuid::Uuid::new_v4().to_string(),
            title: if title.trim().is_empty() { format!("Meeting, {}", now.format("%b %-d at %-H:%M")) } else { title },
            started_at: now.fixed_offset(),
            ended_at: None,
            notes: String::new(),
            segments: Vec::new(),
            state: State::Recording,
            upload: Upload::default(),
            error: None,
        }
    }

    fn path(id: &str) -> Result<PathBuf> {
        // Ids arrive from the web view, so never let one name another path.
        let id = uuid::Uuid::parse_str(id).context("bad recording id")?;
        Ok(data_dir().join("recordings").join(format!("{id}.json")))
    }

    pub fn save(&self) -> Result<()> {
        write_private(&Self::path(&self.id)?, &serde_json::to_vec(self)?)
    }

    pub fn load(id: &str) -> Result<Self> {
        let bytes = fs::read(Self::path(id)?).context("That recording no longer exists")?;
        Ok(serde_json::from_slice(&bytes)?)
    }

    pub fn delete(id: &str) -> Result<()> {
        Ok(fs::remove_file(Self::path(id)?)?)
    }

    /// Newest first. Unreadable files are skipped, not deleted.
    pub fn all() -> Vec<Self> {
        let mut out: Vec<Self> = fs::read_dir(data_dir().join("recordings"))
            .into_iter()
            .flatten()
            .flatten()
            .filter(|e| e.path().extension().is_some_and(|x| x == "json"))
            .filter_map(|e| {
                let parsed = fs::read(e.path()).ok().and_then(|b| serde_json::from_slice(&b).ok());
                if parsed.is_none() {
                    log::warn!("skipping unreadable recording {}", e.path().display());
                }
                parsed
            })
            .collect();
        out.sort_by_key(|r| std::cmp::Reverse(r.started_at));
        out
    }

    /// After a crash, what was being recorded becomes a recording to upload.
    pub fn recover_interrupted() {
        for mut rec in Self::all().into_iter().filter(|r| r.state == State::Recording) {
            let last = rec.segments.iter().map(|s| s.end_ms).max().unwrap_or(1000);
            rec.ended_at = Some(rec.started_at + chrono::Duration::milliseconds(last as i64));
            rec.state = State::Pending;
            rec.error = Some("Oats closed before this recording was finished.".into());
            if let Err(e) = rec.save() {
                log::error!("couldn't recover recording {}: {e:#}", rec.id);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recording_ids_cannot_escape_the_folder() {
        assert!(Recording::path("../../etc/passwd").is_err());
        assert!(Recording::path(&Recording::new("x".into()).id).is_ok());
    }
}
