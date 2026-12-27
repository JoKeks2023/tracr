//! Keys and tokens in the user's own transcripts (T-0070), so that they can
//! be replaced.
//!
//! The scan is started by the user only; [`Watch`] looks at what transcripts
//! gain, if the user switched that on (T-0074). Both read below the approved
//! folders and store nothing. A found value never leaves this module: it lives in
//! [`Secret`], which can be compared but not printed or serialized, and
//! [`Finding`] has no field for it, nor for its length, a hash or the text
//! around it. Errors are counted, not passed on.
//!
//! Few false alarms matter more than completeness: only formats with a fixed
//! prefix, each checked for alphabet and length, without documented examples
//! and placeholders.

use std::collections::{HashMap, HashSet};
use std::fs::File;
use std::io::{self, BufReader, Read, Seek, SeekFrom};
use std::ops::RangeInclusive;
use std::path::{Path, PathBuf};

use anyhow::Result;
use memchr::{memmem, memrchr};
use rusqlite::Connection;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use tracr_core::adapter::StreamRef;
use tracr_core::time::UtcMillis;
use tracr_store::ledger;

use crate::transcripts;

/// Read at once. A line can be larger; no rule needs a whole line.
const CHUNK: usize = 1 << 20;
/// The most text a rule looks at, from the start of its prefix.
const SPAN: usize = 1024;
/// The bytes before a prefix that say whether it starts a word (`\u003d`).
const BEFORE: usize = 6;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Rule {
    Anthropic,
    Openai,
    Github,
    Gitlab,
    Aws,
    Google,
    Slack,
    Stripe,
    Npm,
    PrivateKey,
}

/// One value in the main conversation or in the subagents of one session.
/// Two different values of the same kind are two findings.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Finding {
    pub rule: Rule,
    pub provider: &'static str,
    /// `None`: tracr has not derived this session.
    pub session_id: Option<String>,
    /// The session's folder name.
    pub label: Option<String>,
    pub subagent: bool,
    /// The first record with it, if that states a time.
    pub at: Option<i64>,
    /// Records with it. One record often repeats the same text in two fields.
    pub records: u32,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct SecretScan {
    /// Newest first.
    pub findings: Vec<Finding>,
    /// Different values over all findings: what there is to replace.
    pub secrets: usize,
    pub files: usize,
    /// Transcripts that are there but could not be read to the end.
    pub unreadable: usize,
    /// Transcripts that are gone or below a folder that is not approved any more.
    pub gone: usize,
}

/// A found value, kept in memory to recognize it again. Deliberately without
/// `Debug` and `Serialize`.
#[derive(PartialEq, Eq, Hash)]
struct Secret(Vec<u8>);

struct Format {
    rule: Rule,
    prefix: &'static str,
    /// Bytes that belong to the key besides letters and digits.
    also: &'static [u8],
    len: RangeInclusive<usize>,
    shape: fn(&[u8]) -> bool,
}

const fn plain(rule: Rule, prefix: &'static str, len: RangeInclusive<usize>) -> Format {
    Format {
        rule,
        prefix,
        also: b"",
        len,
        shape: mixed,
    }
}

/// What follows the prefix. Longer than 400 is not a key but encoded data.
static FORMATS: [Format; 16] = [
    // `sk-ant-api03-…`, `sk-ant-oat01-…`
    Format {
        rule: Rule::Anthropic,
        prefix: "sk-ant-",
        also: b"-_",
        len: 80..=400,
        shape: mixed,
    },
    // Every OpenAI key carries the same marker in its middle.
    Format {
        rule: Rule::Openai,
        prefix: "sk-",
        also: b"-_",
        len: 40..=400,
        shape: |body| mixed(body) && memmem::find(body, b"T3BlbkFJ").is_some(),
    },
    plain(Rule::Github, "ghp_", 36..=36),
    plain(Rule::Github, "gho_", 36..=36),
    plain(Rule::Github, "ghu_", 36..=36),
    plain(Rule::Github, "ghs_", 36..=36),
    plain(Rule::Github, "ghr_", 36..=76),
    Format {
        rule: Rule::Github,
        prefix: "github_pat_",
        also: b"_",
        len: 82..=82,
        shape: mixed,
    },
    Format {
        rule: Rule::Gitlab,
        prefix: "glpat-",
        also: b"-_",
        len: 20..=400,
        shape: mixed,
    },
    // Long-lived keys only: temporary ones (`ASIA…`) have expired by themselves.
    Format {
        rule: Rule::Aws,
        prefix: "AKIA",
        also: b"",
        len: 16..=16,
        shape: |body| body.iter().all(|b| matches!(b, b'A'..=b'Z' | b'2'..=b'7')),
    },
    Format {
        rule: Rule::Google,
        prefix: "AIza",
        also: b"-_",
        len: 35..=35,
        shape: mixed,
    },
    // `xoxb-1234…`, `xoxp-…`: a letter for the kind, then a number.
    Format {
        rule: Rule::Slack,
        prefix: "xox",
        also: b"-",
        len: 30..=400,
        shape: |body| matches!(body, [b'a' | b'b' | b'e' | b'p' | b'r' | b's', b'-', n, ..] if n.is_ascii_digit()),
    },
    Format {
        rule: Rule::Slack,
        prefix: "xapp-",
        also: b"-",
        len: 30..=400,
        shape: |body| body[0].is_ascii_digit(),
    },
    plain(Rule::Stripe, "sk_live_", 24..=400),
    plain(Rule::Stripe, "rk_live_", 24..=400),
    plain(Rule::Npm, "npm_", 36..=36),
];
const PEM: &[u8] = b"-----BEGIN ";

/// Random keys mix kinds of characters; words with dashes between them do not.
fn mixed(body: &[u8]) -> bool {
    [
        u8::is_ascii_lowercase as fn(&u8) -> bool,
        u8::is_ascii_uppercase,
        u8::is_ascii_digit,
    ]
    .iter()
    .filter(|kind| body.iter().any(kind))
    .count()
        > 1
}

fn placeholder(body: &[u8]) -> bool {
    let lower = body.to_ascii_lowercase();
    // The end only: `api03-` at the start is not random.
    few_kinds(&body[body.len() - 16..])
        || body.windows(5).any(|w| w.iter().all(|b| *b == w[0]))
        || [
            "example",
            "xxxx",
            "placeholder",
            "redacted",
            "dummy",
            "your",
            "abcdefgh",
            "12345678",
        ]
        .iter()
        .any(|word| memmem::find(&lower, word.as_bytes()).is_some())
}

/// Sixteen random characters or more hold more than seven different ones.
fn few_kinds(body: &[u8]) -> bool {
    let mut seen = [false; 256];
    body.iter().for_each(|b| seen[usize::from(*b)] = true);
    seen.iter().filter(|s| **s).count() < 8
}

fn word(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_'
}

/// In JSON the text before a key often ends in an escape: the `n` of `\n`
/// is not a letter of a longer word.
fn starts_word(before: &[u8]) -> bool {
    match before {
        [.., b'\\', b'n' | b'r' | b't' | b'b' | b'f'] => true,
        [.., b'\\', b'u', a, b, c, d] => [a, b, c, d].iter().all(|x| x.is_ascii_hexdigit()),
        [.., last] => !word(*last),
        [] => true,
    }
}

fn token(format: &Format, buf: &[u8], at: usize) -> Option<Secret> {
    let body = &buf[at + format.prefix.len()..buf.len().min(at + SPAN)];
    let len = body
        .iter()
        .position(|b| !b.is_ascii_alphanumeric() && !format.also.contains(b))
        .unwrap_or(body.len());
    let (key, rest) = body.split_at(len);
    let found = format.len.contains(&len)
        && !rest.first().is_some_and(|b| word(*b))
        && starts_word(&buf[at.saturating_sub(BEFORE)..at])
        && (format.shape)(key)
        && !placeholder(key);
    found.then(|| Secret(buf[at..at + format.prefix.len() + len].to_vec()))
}

/// A private key header with key data after it: code and documentation name
/// the header alone all the time.
fn private_key(buf: &[u8], at: usize) -> Option<Secret> {
    let text = &buf[at + PEM.len()..buf.len().min(at + SPAN)];
    let end = memmem::find(text, b"-----")?;
    let label = &text[..end];
    if !label.ends_with(b"PRIVATE KEY") && !label.ends_with(b"PRIVATE KEY BLOCK") {
        return None;
    }
    let data = &text[end + 5..];
    let data = &data[..memmem::find(data, b"-----").unwrap_or(data.len())];
    // The same key can be escaped once or twice (`\n`, `\\n`): only its
    // data counts, without line ends.
    let (mut key, mut run, mut longest, mut i) = (Vec::new(), 0, 0, 0);
    while i < data.len() {
        match data[i] {
            b'\\' => {
                while data.get(i) == Some(&b'\\') {
                    i += 1;
                }
                run = 0;
            }
            b if b.is_ascii_alphanumeric() || matches!(b, b'+' | b'/' | b'=') => {
                key.push(b);
                run += 1;
                longest = longest.max(run);
            }
            _ => run = 0,
        }
        i += 1;
    }
    // The window holds more data the less it is escaped: compare the same part.
    key.truncate(512);
    let sample = memmem::find(&key.to_ascii_lowercase(), b"xxxxxxxx").is_some();
    (longest >= 40 && !few_kinds(&key) && !sample).then_some(Secret(key))
}

struct Seen {
    /// Where the first and the latest line with the value start.
    first: u64,
    last: u64,
    records: u32,
}

type Hits = HashMap<(Rule, Secret), Seen>;

/// Searches everything `from` yields, with one buffer of fixed size.
fn search(mut from: impl Read) -> io::Result<Hits> {
    let finders: Vec<_> = FORMATS
        .iter()
        .map(|f| memmem::Finder::new(f.prefix))
        .collect();
    let pem = memmem::Finder::new(PEM);
    let mut hits = Hits::new();
    let mut buf = vec![0; CHUNK + SPAN + BEFORE];
    // `buf[..len]` is filled and starts at `base` in the file; prefixes from
    // `next` on are still to be looked at. `line`: the start of the line `buf` starts in.
    let (mut len, mut next, mut base, mut line) = (0, 0, 0u64, 0u64);
    loop {
        while len < buf.len() {
            match from.read(&mut buf[len..]) {
                Ok(0) => break,
                Ok(n) => len += n,
                Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
                Err(e) => return Err(e),
            }
        }
        let end = len < buf.len();
        // A prefix near the end waits until the text after it is there too.
        let stop = if end { len } else { len - SPAN };
        let filled = &buf[..len];
        let mut add = |rule, at: usize, secret| {
            let start = memrchr(b'\n', &filled[..at]).map_or(line, |i| base + i as u64 + 1);
            let seen = hits.entry((rule, secret)).or_insert(Seen {
                first: start,
                last: start,
                records: 1,
            });
            if seen.last != start {
                seen.last = start;
                seen.records += 1;
            }
        };
        let within = |prefix: &[u8]| next..len.min(stop + prefix.len() - 1);
        for (format, finder) in FORMATS.iter().zip(&finders) {
            for i in finder.find_iter(&filled[within(finder.needle())]) {
                if let Some(secret) = token(format, filled, next + i) {
                    add(format.rule, next + i, secret);
                }
            }
        }
        for i in pem.find_iter(&filled[within(PEM)]) {
            if let Some(secret) = private_key(filled, next + i) {
                add(Rule::PrivateKey, next + i, secret);
            }
        }
        if end {
            return Ok(hits);
        }
        let keep = stop - BEFORE;
        if let Some(i) = memrchr(b'\n', &buf[..keep]) {
            line = base + i as u64 + 1;
        }
        buf.copy_within(keep..len, 0);
        (len, next, base) = (len - keep, BEFORE, base + keep as u64);
    }
}

/// Reads one record without keeping its content, however large it is.
fn record<T: for<'de> Deserialize<'de>>(file: &mut File, start: u64) -> Option<T> {
    file.seek(SeekFrom::Start(start)).ok()?;
    T::deserialize(&mut serde_json::Deserializer::from_reader(BufReader::new(
        file,
    )))
    .ok()
}

#[derive(Deserialize)]
struct Stamp {
    timestamp: Option<String>,
}

/// The first record of a Codex thread. A subagent's thread is a file of its
/// own, says so and usually belongs to the session of its parent.
#[derive(Deserialize)]
struct Meta {
    payload: MetaPayload,
}

#[derive(Deserialize)]
struct MetaPayload {
    parent_thread_id: Option<String>,
    source: Option<Value>,
}

impl MetaPayload {
    fn is_subagent(&self) -> bool {
        self.parent_thread_id.is_some()
            || self
                .source
                .as_ref()
                .is_some_and(|s| !s["subagent"].is_null())
    }

    fn parent(self) -> Option<String> {
        self.parent_thread_id.or_else(|| {
            let spawn = &self.source?["subagent"]["thread_spawn"];
            spawn["parent_thread_id"].as_str().map(str::to_owned)
        })
    }
}

/// One value found in one transcript.
struct Hit {
    rule: Rule,
    secret: Secret,
    at: Option<i64>,
    records: u32,
}

/// The values in a transcript and, if there are any, what its first record
/// says about a Codex thread.
fn scan_file(path: &Path) -> Result<(Vec<Hit>, Option<MetaPayload>)> {
    let mut file = transcripts::open(path)?;
    let hits = search(&mut file)?;
    let meta = (!hits.is_empty())
        .then(|| record::<Meta>(&mut file, 0))
        .flatten();
    let hits = hits
        .into_iter()
        .map(|((rule, secret), seen)| Hit {
            rule,
            secret,
            at: record::<Stamp>(&mut file, seen.first)
                .and_then(|s| UtcMillis::parse_rfc3339(&s.timestamp?))
                .map(|t| t.0),
            records: seen.records,
        })
        .collect();
    Ok((hits, meta.map(|m| m.payload)))
}

/// By provider, session and whether it was a subagent: the first time and
/// how many records.
type Places = HashMap<(&'static str, String, bool), (Option<i64>, u32)>;

pub fn scan(ledger: &Connection, derived: &Connection, roots: &[PathBuf]) -> Result<SecretScan> {
    let roots = transcripts::resolved(roots);
    let mut out = SecretScan::default();
    let mut stmt =
        derived.prepare("SELECT provider, native_session_id, id, label FROM agent_session")?;
    let sessions = stmt
        .query_map([], |r| Ok(((r.get(0)?, r.get(1)?), (r.get(2)?, r.get(3)?))))?
        .collect::<rusqlite::Result<HashMap<(String, String), (String, Option<String>)>>>()?;
    let mut found: HashMap<(Rule, Secret), Places> = HashMap::new();
    for (provider, kind) in [
        (
            tracr_provider_claude::PRODUCER,
            tracr_provider_claude::SOURCE_KIND,
        ),
        (
            tracr_provider_codex::PRODUCER,
            tracr_provider_codex::SOURCE_KIND,
        ),
    ] {
        for source in ledger::sources(ledger, Some(kind))? {
            let stream = source
                .stream_meta
                .and_then(|m| serde_json::from_str::<StreamRef>(&m).ok());
            let (Some(path), Some(stream)) =
                (transcripts::locate(ledger, &source.id, &roots)?, stream)
            else {
                out.gone += 1;
                continue;
            };
            let Ok((hits, thread)) = scan_file(&path) else {
                out.unreadable += 1;
                continue;
            };
            out.files += 1;
            let subagent = stream.native_agent.is_some()
                || thread.as_ref().is_some_and(MetaPayload::is_subagent);
            let mut session = stream.native_session.unwrap_or_default();
            if !sessions.contains_key(&(provider.to_owned(), session.clone()))
                && let Some(parent) = thread.and_then(MetaPayload::parent)
            {
                session = parent;
            }
            for hit in hits {
                let place = found
                    .entry((hit.rule, hit.secret))
                    .or_default()
                    .entry((provider, session.clone(), subagent))
                    .or_default();
                place.0 = place.0.into_iter().chain(hit.at).min();
                place.1 += hit.records;
            }
        }
    }
    out.secrets = found.len();
    for ((rule, _), places) in found {
        for ((provider, native, subagent), (at, records)) in places {
            let known = sessions.get(&(provider.to_owned(), native)).cloned();
            let (session_id, label) = known.unzip();
            out.findings.push(Finding {
                rule,
                provider,
                session_id,
                label: label.flatten(),
                subagent,
                at,
                records,
            });
        }
    }
    out.findings.sort_by(|a, b| {
        let key = |f: &Finding| (std::cmp::Reverse(f.at), f.rule);
        key(a)
            .cmp(&key(b))
            .then_with(|| a.session_id.cmp(&b.session_id))
            .then_with(|| a.subagent.cmp(&b.subagent))
    });
    Ok(out)
}

/// A key that just turned up. As in [`Finding`]: no field could carry it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Alert {
    pub rule: Rule,
    /// The provider's own session ID.
    pub session: Option<String>,
}

/// The most text of one transcript per look; the next look goes on from there.
const GROWTH: u64 = 64 << 20;

/// Looks at what the transcripts gained since the last look. What was there
/// before the first look is history, which is for [`scan`]. Kept in memory
/// only; it holds the keys it told about, so that each one is told once.
#[derive(Default)]
pub struct Watch {
    since: Option<i64>,
    /// Read up to here, always the start of a line.
    offsets: HashMap<String, u64>,
    told: HashSet<(Rule, Secret)>,
}

impl Watch {
    pub fn look(&mut self, ledger: &Connection, roots: &[PathBuf], now: i64) -> Result<Vec<Alert>> {
        let first = self.since.is_none();
        let since = *self.since.get_or_insert(now);
        let roots = transcripts::resolved(roots);
        // Compressed transcripts are finished ones.
        let mut stmt = ledger.prepare(
            "SELECT l.path, json_extract(s.stream_meta, '$.native_session')
             FROM source s JOIN source_locator l ON l.source_id = s.id
             WHERE s.kind IN (?1, ?2) AND l.path LIKE '%.jsonl'",
        )?;
        let kinds = [
            tracr_provider_claude::SOURCE_KIND,
            tracr_provider_codex::SOURCE_KIND,
        ];
        let files = stmt
            .query_map(kinds, |r| Ok((r.get(0)?, r.get(1)?)))?
            .collect::<rusqlite::Result<Vec<(String, Option<String>)>>>()?;
        let mut alerts = Vec::new();
        for (path, session) in files {
            let Ok(meta) = std::fs::metadata(&path) else {
                continue;
            };
            let len = meta.len();
            let changed = meta
                .modified()
                .ok()
                .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok());
            let old = changed.is_some_and(|t| t.as_millis() < since.unsigned_abs().into());
            let known = self.offsets.get(&path).copied();
            let from = match known {
                None if first || old => len,
                // New, or another file under the same name.
                None => 0,
                Some(at) if at > len => 0,
                Some(at) => at,
            };
            let mut upto = from;
            let approved = || {
                Path::new(&path)
                    .canonicalize()
                    .is_ok_and(|p| roots.iter().any(|r| p.starts_with(r)))
            };
            if from < len
                && approved()
                && let Ok((hits, end)) = grown(Path::new(&path), from)
            {
                upto = end;
                for (what, at) in hits {
                    // A resume copies old records into a new transcript.
                    if at.is_some_and(|at| at >= since) && !self.told.contains(&what) {
                        alerts.push(Alert {
                            rule: what.0,
                            session: session.clone(),
                        });
                        self.told.insert(what);
                    }
                }
            }
            if known != Some(upto) {
                self.offsets.insert(path, upto);
            }
        }
        Ok(alerts)
    }
}

/// The values in the complete lines from `from` on, each with the time of its
/// first record, and where the next look starts.
#[allow(clippy::type_complexity)] // used once
fn grown(path: &Path, from: u64) -> io::Result<(Vec<((Rule, Secret), Option<i64>)>, u64)> {
    let mut file = File::open(path)?;
    file.seek(SeekFrom::Start(from))?;
    let mut text = Vec::new();
    file.take(GROWTH).read_to_end(&mut text)?;
    let whole = match memrchr(b'\n', &text) {
        Some(i) => i + 1,
        None if text.len() as u64 == GROWTH => text.len(), // one enormous line
        None => 0,                                         // half-written, the next look has it
    };
    let time = |start: u64| {
        let line = text.get(usize::try_from(start).ok()?..whole)?;
        let stamp = Stamp::deserialize(&mut serde_json::Deserializer::from_slice(line)).ok()?;
        UtcMillis::parse_rfc3339(&stamp.timestamp?).map(|t| t.0)
    };
    let hits = search(&text[..whole])?
        .into_iter()
        .map(|(what, seen)| (what, time(seen.first)))
        .collect();
    Ok((hits, from + whole as u64))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The integration test moves a key over the border in steps; here every
    /// byte counts: what is before a key and where its line starts must still
    /// be known after the buffer moved on.
    #[test]
    fn every_position_around_the_border_works() {
        let body: String = (0..36u8)
            .map(|i| {
                char::from(if i % 2 == 0 {
                    b'a' + i / 2
                } else {
                    b'Z' - i / 2
                })
            })
            .collect();
        let key = format!("ghp_{body}");
        for at in CHUNK - 8..CHUNK + 2 * BEFORE {
            // After an escaped line end it is a key, inside a word it is not.
            for (before, found) in [("\\n", 1), ("\\u003d", 1), ("word", 0)] {
                let mut text = vec![b' '; CHUNK + 2 * SPAN];
                text[at - 40] = b'\n';
                text[at - before.len()..at].copy_from_slice(before.as_bytes());
                text[at..at + key.len()].copy_from_slice(key.as_bytes());
                let hits = search(&text[..]).unwrap();
                assert_eq!(hits.len(), found, "{at}");
                for seen in hits.values() {
                    assert_eq!((seen.first, seen.records), (at as u64 - 39, 1));
                }
            }
        }
    }
}
