//! What a running session does right now (T-0062): its last tool call and
//! whether it runs without asking. Read from the end of the transcript only,
//! so a session of several hundred megabytes costs no more than a small one.
//! The name of a tool, times and the mode are taken, no content.

use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;

use anyhow::Result;
use serde::Serialize;
use serde_json::Value;
use tracr_core::time::UtcMillis;

use crate::jobs::Job;

/// Both facts were within 50 kB of the end in real sessions; long tool results can push them further.
const TAIL: u64 = 1 << 20;

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct LastTool {
    pub name: String,
    pub at: i64,
    /// Its result is not there yet: it runs, or it waits for a permission.
    pub open: bool,
}

#[derive(Debug, Clone, Default, Serialize, PartialEq, Eq)]
pub struct Latest {
    pub native_session_id: String,
    /// Claude Code asks for nothing in this session (`bypassPermissions`).
    /// `None`: the end of the transcript does not say.
    pub bypass: Option<bool>,
    pub last_tool: Option<LastTool>,
    /// Commands and subagents that still run in the background, oldest first.
    pub jobs: Vec<Job>,
}

pub(crate) fn read(path: &Path, native_session_id: &str) -> Result<Latest> {
    let mut file = File::open(path)?;
    let from = file.metadata()?.len().saturating_sub(TAIL);
    file.seek(SeekFrom::Start(from))?;
    let mut bytes = Vec::new();
    // Not more than was there: the session writes on.
    file.take(TAIL).read_to_end(&mut bytes)?;
    let mut lines = bytes.split(|b| *b == b'\n');
    if from > 0 {
        lines.next(); // cut in the middle
    }
    let mut out = Latest {
        native_session_id: native_session_id.to_owned(),
        ..Latest::default()
    };
    let mut open: Option<String> = None;
    for line in lines {
        // A half-written last line is no JSON yet; the next look has it.
        let Ok(v) = serde_json::from_slice::<Value>(line) else {
            continue;
        };
        if let Some(mode) = v["permissionMode"].as_str() {
            out.bypass = Some(mode == "bypassPermissions");
        }
        if v["isSidechain"].as_bool() == Some(true) {
            continue;
        }
        for part in v["message"]["content"].as_array().into_iter().flatten() {
            match part["type"].as_str() {
                Some("tool_use") => {
                    let at = v["timestamp"].as_str().and_then(UtcMillis::parse_rfc3339);
                    if let (Some(name), Some(at)) = (part["name"].as_str(), at) {
                        open = part["id"].as_str().map(str::to_owned);
                        out.last_tool = Some(LastTool {
                            name: name.to_owned(),
                            at: at.0,
                            open: true,
                        });
                    }
                }
                Some("tool_result")
                    if open.is_some() && part["tool_use_id"].as_str() == open.as_deref() =>
                {
                    open = None;
                    if let Some(t) = &mut out.last_tool {
                        t.open = false;
                    }
                }
                _ => {}
            }
        }
    }
    Ok(out)
}
