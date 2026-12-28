//! Sessions of the last 30 days, judged from the derived store: no transcript
//! is opened. At most one finding per session and ten in all.

use std::collections::HashMap;

use anyhow::Result;
use rusqlite::Connection;

use super::{Finding, SessionRef, Severity, finding};
use crate::day::{AUTOMATED_MODELS, ReportingZone};
use crate::pricing::bundled;

const DAYS: i64 = 30;
const MOST: usize = 10;
/// Estimated API cost of one session, when the cost alerts name no limit.
pub const DEFAULT_LIMIT: u32 = 25;
const COMPACTIONS: i64 = 5;
/// The longest lifetime of the prompt cache.
const CACHE_MS: i64 = 60 * 60_000;
const REWRITTEN_TOKENS: i64 = 100_000;
const LONG_CONTEXT: i64 = 400_000;

#[derive(Default)]
struct Session {
    label: Option<String>,
    last: i64,
    /// `None` until one request has a price.
    nano: Option<i64>,
    /// Time and context size of the latest request of the main conversation.
    before: Option<i64>,
    /// Most tokens written to the cache again after a pause.
    rewritten: i64,
    context: i64,
    compactions: i64,
}

/// `limit`: whole units of the catalog's currency.
pub fn findings(
    conn: &Connection,
    zone: &ReportingZone,
    now: i64,
    limit: u32,
) -> Result<Vec<Finding>> {
    let since = now - DAYS * 86_400_000;
    let automated = AUTOMATED_MODELS.map(|m| format!("'{m}'")).join(",");
    let mut sessions: HashMap<String, Session> = HashMap::new();
    let mut stmt = conn.prepare(&format!(
        "SELECT u.session_id, u.extent_start, c.amount_nano, COALESCE(a.actor_kind, 'main') != 'known',
                COALESCE(u.input_total, u.input_fresh + u.cache_read + u.cache_creation),
                u.cache_read, u.cache_creation
         FROM usage_record u
         LEFT JOIN cost_estimate c ON c.usage_id = u.id AND c.pricing_revision = ?3
         LEFT JOIN agent_actor a ON a.id = u.actor_id
         WHERE u.canonical = 1 AND u.identified = 1 AND u.session_id IS NOT NULL
           AND u.extent_start >= ?1 AND u.extent_start <= ?2
           AND COALESCE(u.model, '') NOT IN ({automated})
         ORDER BY u.extent_start"
    ))?;
    let mut rows = stmt.query(rusqlite::params![since, now, bundled().revision])?;
    while let Some(r) = rows.next()? {
        let s = sessions.entry(r.get(0)?).or_default();
        let at: i64 = r.get(1)?;
        s.last = s.last.max(at);
        if let Some(n) = r.get::<_, Option<i64>>(2)? {
            *s.nano.get_or_insert(0) += n;
        }
        if !r.get::<_, bool>(3)? {
            continue;
        }
        s.context = s.context.max(r.get::<_, Option<i64>>(4)?.unwrap_or(0));
        let read: Option<i64> = r.get(5)?;
        let written: Option<i64> = r.get(6)?;
        if let (Some(before), Some(read), Some(written)) = (s.before, read, written)
            && at - before > CACHE_MS
            && read < written / 4
        {
            s.rewritten = s.rewritten.max(written);
        }
        s.before = Some(at);
    }
    let mut stmt = conn.prepare(
        "SELECT session_id, count(*) FROM norm_event
         WHERE kind = 'context_compacted' AND occurred_at >= ?1 AND occurred_at <= ?2 AND session_id IS NOT NULL
         GROUP BY session_id",
    )?;
    let mut rows = stmt.query([since, now])?;
    while let Some(r) = rows.next()? {
        if let Some(s) = sessions.get_mut(&r.get::<_, String>(0)?) {
            s.compactions = r.get(1)?;
        }
    }
    let mut stmt =
        conn.prepare("SELECT id, label FROM agent_session WHERE is_subagent_thread = 0")?;
    let mut rows = stmt.query([])?;
    let mut own = HashMap::new();
    while let Some(r) = rows.next()? {
        if let Some(mut s) = sessions.remove(&r.get::<_, String>(0)?) {
            s.label = r.get(1)?;
            own.insert(r.get::<_, String>(0)?, s);
        }
    }
    // Rank, then how far over the limit: the worst first.
    let mut out: Vec<(u8, f64, Finding)> = own
        .into_iter()
        .filter_map(|(id, s)| {
            let cost = s.nano.unwrap_or(0) as f64 / 1e9;
            let limit = f64::from(limit);
            let (rank, over, rule, severity, detail) = if cost > limit {
                (
                    0,
                    cost / limit,
                    "SES-01",
                    Severity::Warning,
                    format!("{cost:.0}"),
                )
            } else if s.compactions >= COMPACTIONS {
                let n = s.compactions;
                (1, n as f64, "SES-02", Severity::Warning, n.to_string())
            } else if s.rewritten >= REWRITTEN_TOKENS {
                (
                    2,
                    s.rewritten as f64,
                    "SES-03",
                    Severity::Info,
                    s.rewritten.to_string(),
                )
            } else if s.context > LONG_CONTEXT {
                (
                    3,
                    s.context as f64,
                    "SES-04",
                    Severity::Info,
                    s.context.to_string(),
                )
            } else {
                return None;
            };
            let day = zone.day_of(s.last)?.to_string();
            let mut f = finding(
                rule,
                severity,
                s.label.as_deref().unwrap_or(""),
                None,
                Some(detail),
            );
            f.session = Some(SessionRef { id, day });
            Some((rank, over, f))
        })
        .collect();
    out.sort_by(|a, b| a.0.cmp(&b.0).then(b.1.total_cmp(&a.1)));
    Ok(out.into_iter().take(MOST).map(|(_, _, f)| f).collect())
}
