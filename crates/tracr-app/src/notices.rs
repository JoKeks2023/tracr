//! When tracr keeps quiet (T-0063): quiet hours for every notice, muted
//! projects for the notices about sessions, and whether a notice makes a sound.

use std::fs;
use std::path::Path;

use anyhow::Result;
use serde::{Deserialize, Serialize};

/// A project, repository or folder whose sessions give no notice.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Muted {
    /// As on the projects page: `project:<id>`, `repo:<key>` or `dir:<cwd>`.
    pub key: String,
    /// What it was called when it was muted.
    pub label: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct NoticePrefs {
    pub sound: bool,
    pub quiet: bool,
    /// Full hours of this Mac's clock. The same hour twice means all day.
    pub quiet_from: u8,
    pub quiet_to: u8,
    pub muted: Vec<Muted>,
    /// Tell when a key turns up in a running session (T-0074).
    pub keys: bool,
}

impl Default for NoticePrefs {
    fn default() -> Self {
        Self {
            sound: false,
            quiet: false,
            quiet_from: 22,
            quiet_to: 8,
            muted: Vec::new(),
            keys: false,
        }
    }
}

impl NoticePrefs {
    /// Whether `hour` (0 to 23) is in the quiet hours. They can span midnight.
    pub fn quiet_at(&self, hour: u8) -> bool {
        let (from, to) = (self.quiet_from, self.quiet_to);
        self.quiet
            && if from < to {
                (from..to).contains(&hour)
            } else {
                hour >= from || hour < to
            }
    }

    pub fn quiet_now(&self) -> bool {
        let here = jiff::Timestamp::now().to_zoned_datetime(jiff::tz::TimeZone::system());
        u8::try_from(here.hour()).is_ok_and(|h| self.quiet_at(h))
    }
}

fn path(data_dir: &Path) -> std::path::PathBuf {
    data_dir.join("notices.json")
}

pub fn load(data_dir: &Path) -> NoticePrefs {
    fs::read_to_string(path(data_dir))
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or_default()
}

pub fn save(data_dir: &Path, prefs: &NoticePrefs) -> Result<()> {
    fs::create_dir_all(data_dir)?;
    fs::write(path(data_dir), serde_json::to_string_pretty(prefs)? + "\n")?;
    Ok(())
}
