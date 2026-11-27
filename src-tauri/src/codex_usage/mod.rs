mod parser;
mod pricing;

use crate::daily_store::day;
use chrono::{DateTime, Utc};
use parser::{Event, Kind, ScanError, Tokens};
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use std::{
    collections::hash_map::DefaultHasher,
    fs::{self, File, Metadata},
    hash::{Hash, Hasher},
    io::{self, BufReader, Read, Seek, SeekFrom},
    path::{Path, PathBuf},
    time::{Duration, UNIX_EPOCH},
};

const BUFFER_BYTES: usize = 64 * 1024;
const MAX_WINDOW_LOG: u32 = 23;

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct UsageSummary {
    pub(crate) day: String,
    time_zone: &'static str,
    scanned_at: String,
    input_tokens: u64,
    cached_input_tokens: u64,
    cache_write_input_tokens: u64,
    output_tokens: u64,
    total_tokens: u64,
    requests: u64,
    estimated_usd: Option<f64>,
    price_version: &'static str,
    price_coverage: &'static str,
    unpriced_requests: u64,
    coverage: &'static str,
    incomplete_files: u64,
    unresolved_forks: u64,
    uncertain_pairs: u64,
}

pub(crate) fn codex_home() -> Option<PathBuf> {
    std::env::var_os("CODEX_HOME")
        .filter(|p| !p.is_empty())
        .map(PathBuf::from)
        .or_else(|| std::env::home_dir().map(|p| p.join(".codex")))
}

pub(crate) fn query_today(
    root: Option<&Path>,
    db: &Path,
    at: DateTime<Utc>,
) -> rusqlite::Result<UsageSummary> {
    let mut result = UsageSummary {
        day: day(at),
        time_zone: "UTC+08:00",
        scanned_at: at.to_rfc3339(),
        input_tokens: 0,
        cached_input_tokens: 0,
        cache_write_input_tokens: 0,
        output_tokens: 0,
        total_tokens: 0,
        requests: 0,
        estimated_usd: None,
        price_version: pricing::PRICE_VERSION,
        price_coverage: "unavailable",
        unpriced_requests: 0,
        coverage: "unavailable",
        incomplete_files: 0,
        unresolved_forks: 0,
        uncertain_pairs: 0,
    };
    let Some(root) = root.and_then(|p| p.canonicalize().ok()) else {
        return Ok(result);
    };
    let scope = root.to_string_lossy();
    let mut connection = Connection::open(db)?;
    connection.busy_timeout(Duration::from_millis(800))?;
    connection.execute_batch(SCHEMA)?;

    let mut roots_found = false;
    for path in [root.join("sessions"), root.join("archived_sessions")] {
        match fs::read_dir(path) {
            Ok(entries) => {
                roots_found = true;
                visit(
                    entries,
                    &mut connection,
                    &scope,
                    &mut result.incomplete_files,
                )?;
            }
            Err(e) if e.kind() == io::ErrorKind::NotFound => {}
            Err(_) => result.incomplete_files += 1,
        }
    }
    let scanned_at = Utc::now();
    result.scanned_at = scanned_at.to_rfc3339();
    if !roots_found && result.incomplete_files == 0 {
        return Ok(result);
    }
    result.unresolved_forks = connection.query_row(
        "SELECT COUNT(DISTINCT u.parent) FROM usage AS u
          WHERE u.scope=?1 AND u.day=?2 AND u.at<=?3 AND u.parent IS NOT NULL
            AND u.modern=0 AND u.shadow IS NULL
            AND NOT EXISTS (SELECT 1 FROM threads WHERE scope=u.scope AND thread=u.parent)",
        params![scope, result.day, scanned_at.timestamp_micros()],
        |row| row.get::<_, i64>(0),
    )? as u64;
    result.uncertain_pairs = connection.query_row(
        "SELECT COUNT(*) FROM usage AS record
           JOIN usage AS legacy ON legacy.scope=record.scope AND legacy.session=record.session
                AND legacy.shadow=record.key
          WHERE record.scope=?1 AND record.day=?2 AND record.at<=?3 AND legacy.uncertain=1",
        params![scope, result.day, scanned_at.timestamp_micros()],
        |row| row.get::<_, i64>(0),
    )? as u64;
    result.coverage =
        if result.incomplete_files > 0 || result.unresolved_forks > 0 || result.uncertain_pairs > 0
        {
            "partial"
        } else {
            "complete"
        };

    let mut statement = connection.prepare(
        "SELECT u.input, u.cached, u.cache_write, u.output, u.total,
                COALESCE(u.model, m.model)
           FROM usage AS u LEFT JOIN models AS m USING (scope, session, turn)
          WHERE u.scope = ?1 AND u.day = ?2 AND u.at <= ?3 AND u.shadow IS NULL
            AND NOT (u.modern=0 AND u.parent IS NOT NULL AND EXISTS (
                SELECT 1 FROM usage AS original
                 WHERE original.scope=u.scope AND original.thread=u.parent AND original.modern=0
                   AND original.at<=u.at AND original.counter=u.counter
                   AND (original.turn=u.turn OR u.turn='' OR u.turn LIKE 'rollout-%')
                   AND original.input=u.input AND original.cached=u.cached
                   AND original.cache_write=u.cache_write AND original.output=u.output AND original.total=u.total
            ))",
    )?;
    let mut rows = statement.query(params![scope, result.day, scanned_at.timestamp_micros()])?;
    while let Some(row) = rows.next()? {
        let (input, cached, write, output, total) = (
            row.get(0)?,
            row.get(1)?,
            row.get(2)?,
            row.get(3)?,
            row.get::<_, i64>(4)?,
        );
        let model: Option<String> = row.get(5)?;
        result.requests += 1;
        result.input_tokens = result.input_tokens.saturating_add(input as u64);
        result.cached_input_tokens = result.cached_input_tokens.saturating_add(cached as u64);
        result.cache_write_input_tokens =
            result.cache_write_input_tokens.saturating_add(write as u64);
        result.output_tokens = result.output_tokens.saturating_add(output as u64);
        result.total_tokens = result.total_tokens.saturating_add(total as u64);
        match model
            .as_deref()
            .and_then(|model| pricing::quote(model, input, cached, write, output, None))
        {
            Some(quote) => {
                if quote.complete || quote.usd > 0.0 {
                    *result.estimated_usd.get_or_insert(0.0) += quote.usd;
                }
                result.unpriced_requests += u64::from(!quote.complete);
            }
            None => result.unpriced_requests += 1,
        }
    }
    if result.requests == 0 && result.coverage == "complete" {
        result.estimated_usd = Some(0.0);
    }
    if result.estimated_usd.is_some() {
        result.price_coverage = if result.unpriced_requests > 0 || result.coverage != "complete" {
            "partial"
        } else {
            "complete"
        };
    }
    Ok(result)
}

fn visit(
    entries: fs::ReadDir,
    db: &mut Connection,
    scope: &str,
    incomplete: &mut u64,
) -> rusqlite::Result<()> {
    for entry in entries {
        let Ok(entry) = entry else {
            *incomplete += 1;
            continue;
        };
        let Ok(kind) = entry.file_type() else {
            *incomplete += 1;
            continue;
        };
        let path = entry.path();
        if kind.is_dir() {
            match fs::read_dir(path) {
                Ok(children) => visit(children, db, scope, incomplete)?,
                Err(_) => *incomplete += 1,
            }
        } else if kind.is_file() {
            let name = entry.file_name();
            let Some(name) = name.to_str() else { continue };
            let compressed = name.ends_with(".jsonl.zst");
            if compressed || name.ends_with(".jsonl") {
                let mut scan =
                    scan_file(db, scope, &path, name.trim_end_matches(".zst"), compressed);
                if matches!(&scan, Err(ScanError::Io(error)) if error.kind() == io::ErrorKind::Interrupted)
                {
                    scan = scan_file(db, scope, &path, name.trim_end_matches(".zst"), compressed);
                }
                match scan {
                    Ok(partial) => *incomplete += u64::from(partial),
                    Err(ScanError::Io(_)) => *incomplete += 1,
                    Err(ScanError::Sql(error)) => return Err(error),
                }
            }
        }
    }
    Ok(())
}

#[derive(Default, Serialize, Deserialize)]
struct Cursor {
    session: String,
    thread: String,
    parent: Option<String>,
    turn: String,
    model: Option<String>,
    inherited: bool,
    high: Option<Tokens>,
    pending: Option<Pending>,
    partial: bool,
    waiting_tail: bool,
}

#[derive(Serialize, Deserialize)]
struct Pending {
    key: String,
    session: String,
    turn: String,
    modern: bool,
    usage: Tokens,
    at: i64,
}

struct Checkpoint {
    len: u64,
    stamp: String,
    offset: u64,
    anchor: i64,
    state: String,
}

fn file_stamp(metadata: &Metadata) -> String {
    let as_nanos = |time: io::Result<std::time::SystemTime>| {
        time.ok()
            .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
            .map_or(0, |d| d.as_nanos())
    };
    format!(
        "{}:{}",
        as_nanos(metadata.created()),
        as_nanos(metadata.modified())
    )
}

fn anchor(file: &mut File, position: u64) -> io::Result<i64> {
    let mut bytes = [0; 1024];
    let length = usize::try_from(position.min(bytes.len() as u64)).expect("bounded read");
    let mut hasher = DefaultHasher::new();
    file.seek(SeekFrom::Start(0))?;
    file.read_exact(&mut bytes[..length])?;
    bytes[..length].hash(&mut hasher);
    file.seek(SeekFrom::Start(position - length as u64))?;
    file.read_exact(&mut bytes[..length])?;
    bytes[..length].hash(&mut hasher);
    Ok(hasher.finish() as i64)
}

fn scan_file(
    db: &mut Connection,
    scope: &str,
    path: &Path,
    fallback_session: &str,
    compressed: bool,
) -> Result<bool, ScanError> {
    let mut file = File::open(path).map_err(ScanError::Io)?;
    let metadata = file.metadata().map_err(ScanError::Io)?;
    let stamp = file_stamp(&metadata);
    let len = metadata.len();
    let path_key = path.to_string_lossy();
    let tx = db.transaction().map_err(ScanError::Sql)?;
    let previous = tx
        .query_row(
            "SELECT len, stamp, offset, anchor, state FROM files WHERE scope = ?1 AND path = ?2",
            params![scope, path_key],
            |r| {
                Ok(Checkpoint {
                    len: r.get::<_, i64>(0)? as u64,
                    stamp: r.get(1)?,
                    offset: r.get::<_, i64>(2)? as u64,
                    anchor: r.get(3)?,
                    state: r.get(4)?,
                })
            },
        )
        .optional()
        .map_err(ScanError::Sql)?;
    let mut offset = 0;
    let mut cursor = Cursor {
        session: fallback_session.to_owned(),
        thread: fallback_session.to_owned(),
        ..Cursor::default()
    };
    if let Some(previous) = previous {
        let unchanged = previous.len == len && previous.stamp == stamp;
        let same_creation =
            previous.stamp.split_once(':').map(|v| v.0) == stamp.split_once(':').map(|v| v.0);
        if unchanged
            || (!compressed
                && same_creation
                && len > previous.len
                && previous.offset <= len
                && anchor(&mut file, previous.offset).map_err(ScanError::Io)? == previous.anchor)
        {
            cursor = serde_json::from_str(&previous.state).map_err(|error| {
                ScanError::Io(io::Error::new(io::ErrorKind::InvalidData, error))
            })?;
            if unchanged {
                return Ok(cursor.partial || cursor.waiting_tail);
            }
            offset = previous.offset;
        }
    }
    file.seek(SeekFrom::Start(offset)).map_err(ScanError::Io)?;
    let mut sink = |event| apply_event(&tx, scope, &mut cursor, event);
    let (scan, checkpoint_anchor) = if compressed {
        let mut decoder = zstd::stream::read::Decoder::new(file).map_err(ScanError::Io)?;
        decoder
            .window_log_max(MAX_WINDOW_LOG)
            .map_err(ScanError::Io)?;
        (
            parser::scan(
                BufReader::with_capacity(BUFFER_BYTES, decoder),
                true,
                &mut sink,
            )?,
            0,
        )
    } else {
        let reader = BufReader::with_capacity(BUFFER_BYTES, (&mut file).take(len - offset));
        let scan = parser::scan(reader, false, &mut sink)?;
        let checkpoint_anchor = anchor(&mut file, offset + scan.bytes).map_err(ScanError::Io)?;
        (scan, checkpoint_anchor)
    };
    cursor.partial |= scan.partial;
    cursor.waiting_tail = scan.pending;
    let state = serde_json::to_string(&cursor)
        .map_err(|error| ScanError::Io(io::Error::new(io::ErrorKind::InvalidData, error)))?;
    tx.execute(
        "INSERT INTO files VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)
         ON CONFLICT(scope, path) DO UPDATE SET len=excluded.len, stamp=excluded.stamp,
             offset=excluded.offset, anchor=excluded.anchor, state=excluded.state",
        params![
            scope,
            path_key,
            len as i64,
            stamp,
            (offset + scan.bytes) as i64,
            checkpoint_anchor,
            state
        ],
    )
    .map_err(ScanError::Sql)?;
    tx.commit().map_err(ScanError::Sql)?;
    Ok(cursor.partial || cursor.waiting_tail)
}

fn apply_event(
    db: &Connection,
    scope: &str,
    cursor: &mut Cursor,
    event: Event,
) -> rusqlite::Result<()> {
    let (session, thread, turn, key, usage, total, modern, compaction) = match event.kind {
        Kind::Session {
            session_id,
            thread_id,
            inherited,
            parent_thread,
        } => {
            let thread = thread_id
                .or_else(|| session_id.clone())
                .unwrap_or_else(|| cursor.thread.clone());
            let session = session_id.unwrap_or_else(|| thread.clone());
            if session != cursor.session || thread != cursor.thread {
                *cursor = Cursor {
                    session,
                    thread,
                    partial: cursor.partial,
                    ..Cursor::default()
                };
            }
            cursor.inherited = inherited;
            cursor.parent = parent_thread.filter(|parent| parent != &cursor.thread);
            db.execute(
                "INSERT OR IGNORE INTO threads VALUES (?1,?2)",
                params![scope, cursor.thread],
            )?;
            return Ok(());
        }
        Kind::TurnContext { turn_id, model } => {
            if let Some(turn) = turn_id {
                if turn != cursor.turn {
                    cursor.pending = None;
                    cursor.model = None;
                }
                cursor.turn = turn;
            }
            if let Some(model) = model {
                if !cursor.turn.is_empty() {
                    db.execute(
                        "INSERT INTO models VALUES (?1,?2,?3,?4) ON CONFLICT DO NOTHING",
                        params![scope, cursor.session, cursor.turn, model],
                    )?;
                }
                cursor.model = Some(model);
            }
            return Ok(());
        }
        Kind::StartTurn(turn) => {
            cursor.pending = None;
            let turn = turn.unwrap_or_default();
            if turn != cursor.turn {
                cursor.model = None;
            }
            cursor.turn = turn;
            return Ok(());
        }
        Kind::EndTurn | Kind::RequestBoundary => {
            cursor.pending = None;
            return Ok(());
        }
        Kind::Modern {
            session_id,
            thread_id,
            turn_id,
            response_id,
            usage,
            total,
            compaction,
        } => (
            session_id.unwrap_or_else(|| cursor.session.clone()),
            thread_id.unwrap_or_else(|| cursor.thread.clone()),
            turn_id.unwrap_or_else(|| cursor.turn.clone()),
            format!("r:{response_id}"),
            usage,
            total,
            true,
            compaction,
        ),
        Kind::Legacy { total, last } => {
            let previous = cursor.high.replace(total);
            if previous == Some(total) {
                return Ok(());
            }
            let usage = match last {
                Some(last) => last,
                None => match previous {
                    Some(high) => match delta(total, high) {
                        Some(delta) => delta,
                        None => {
                            cursor.partial = true;
                            return Ok(());
                        }
                    },
                    None if !cursor.inherited => total,
                    None => {
                        cursor.partial = true;
                        return Ok(());
                    }
                },
            };
            let key = format!(
                "l:{}:{}:{}/{}/{}/{}/{}/{}",
                event.at.to_rfc3339(),
                cursor.turn,
                total.input,
                total.cached,
                total.cache_write,
                total.output,
                total.reasoning,
                total.total
            );
            (
                cursor.session.clone(),
                cursor.thread.clone(),
                cursor.turn.clone(),
                key,
                usage,
                Some(total),
                false,
                false,
            )
        }
    };

    if usage.input == 0 && usage.output == 0 {
        if modern && usage.total != 0 {
            cursor.partial = true;
        }
        return Ok(());
    }
    if usage.total > i64::MAX as u64
        || usage.input > i64::MAX as u64
        || usage.output > i64::MAX as u64
        || usage.cached > usage.input
        || usage.cache_write > usage.input - usage.cached
    {
        cursor.partial = true;
        return Ok(());
    }
    let at = event.at.timestamp_micros();
    let model = (turn == cursor.turn)
        .then_some(cursor.model.as_deref())
        .flatten();
    let counter = total.map(|t| format!("{}/{}/{}/{}", t.input, t.cached, t.output, t.total));
    db.execute(
        "INSERT INTO usage(scope,session,key,turn,day,at,model,input,cached,cache_write,output,total,modern,compaction,counter,thread,parent)
         VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15,?16,?17)
         ON CONFLICT(scope,session,key) DO UPDATE SET
             model=COALESCE(usage.model,excluded.model),
             compaction=MAX(usage.compaction,excluded.compaction),
             counter=COALESCE(usage.counter,excluded.counter)",
        params![scope,session,key,turn,day(event.at),at,model,usage.input as i64,usage.cached as i64,usage.cache_write as i64,
            usage.output as i64,usage.total as i64,modern,compaction,counter,thread,cursor.parent],
    )?;
    if compaction {
        cursor.pending = None;
        return Ok(());
    }
    let pending = cursor.pending.take();
    if !turn.is_empty() {
        // Native records and counters can arrive in different orders and use different
        // cumulative counters, especially across compaction. Prefer a matching checkpoint.
        let mut candidates = db.prepare_cached(
            "SELECT id.key, COALESCE(id.counter=?5,0) AS exact, id.at
               FROM usage AS id WHERE id.scope=?1 AND id.session=?2 AND id.turn=?3
                AND id.modern<>?4 AND id.compaction=0 AND id.input=?6 AND id.cached=?7
                AND id.output=?8 AND id.total=?9 AND id.shadow IS NULL
                AND NOT EXISTS (SELECT 1 FROM usage WHERE scope=?1 AND session=?2 AND shadow=id.key)
                ORDER BY exact DESC LIMIT 2",
        )?;
        let mut matches = candidates.query(params![
            scope,
            session,
            turn,
            modern,
            counter,
            usage.input as i64,
            usage.cached as i64,
            usage.output as i64,
            usage.total as i64,
        ])?;
        if let Some(row) = matches.next()? {
            let other: String = row.get(0)?;
            let exact: bool = row.get(1)?;
            let other_at: i64 = row.get(2)?;
            let unambiguous = match matches.next()? {
                None => true,
                Some(next) => exact && !next.get::<_, bool>(1)?,
            };
            if unambiguous
                && link(
                    db,
                    scope,
                    &session,
                    &key,
                    &other,
                    modern,
                    !exact && other_at.abs_diff(at) > 2_000_000,
                )?
            {
                return Ok(());
            }
        }
    }
    if let Some(other) = pending.filter(|other| {
        other.modern != modern
            && other.session == session
            && other.turn == turn
            && common_tokens(other.usage, usage)
            && other.at.abs_diff(at) <= 2_000_000
    }) {
        if link(db, scope, &session, &key, &other.key, modern, false)? {
            return Ok(());
        }
    }
    cursor.pending = Some(Pending {
        key,
        session,
        turn,
        modern,
        usage,
        at,
    });
    Ok(())
}

fn link(
    db: &Connection,
    scope: &str,
    session: &str,
    key: &str,
    other: &str,
    modern: bool,
    uncertain: bool,
) -> rusqlite::Result<bool> {
    let (legacy, record) = if modern { (other, key) } else { (key, other) };
    Ok(db.execute(
        "UPDATE OR IGNORE usage
           SET shadow=?4, uncertain=CASE WHEN shadow=?4 THEN MIN(uncertain,?5) ELSE ?5 END
         WHERE scope=?1 AND session=?2 AND key=?3
           AND (shadow IS NULL OR shadow=?4)",
        params![scope, session, legacy, record, uncertain],
    )? == 1)
}

fn common_tokens(a: Tokens, b: Tokens) -> bool {
    a.input == b.input && a.cached == b.cached && a.output == b.output && a.total == b.total
}

fn delta(total: Tokens, high: Tokens) -> Option<Tokens> {
    Some(Tokens {
        input: total.input.checked_sub(high.input)?,
        cached: total.cached.checked_sub(high.cached)?,
        cache_write: total.cache_write.checked_sub(high.cache_write)?,
        output: total.output.checked_sub(high.output)?,
        reasoning: total.reasoning.checked_sub(high.reasoning)?,
        total: total.total.checked_sub(high.total)?,
    })
}

const SCHEMA: &str = "
    PRAGMA cache_size=-512;
    CREATE TABLE IF NOT EXISTS files (
        scope TEXT, path TEXT, len INTEGER, stamp TEXT, offset INTEGER, anchor INTEGER, state TEXT,
        PRIMARY KEY(scope,path)
    );
    CREATE TABLE IF NOT EXISTS models (
        scope TEXT, session TEXT, turn TEXT, model TEXT, PRIMARY KEY(scope,session,turn)
    );
    CREATE TABLE IF NOT EXISTS threads (
        scope TEXT, thread TEXT, PRIMARY KEY(scope,thread)
    );
    CREATE TABLE IF NOT EXISTS usage (
        scope TEXT, session TEXT, key TEXT, turn TEXT, day TEXT, at INTEGER, model TEXT, input INTEGER,
        cached INTEGER, cache_write INTEGER, output INTEGER, total INTEGER, modern INTEGER,
        compaction INTEGER, counter TEXT, shadow TEXT, thread TEXT, parent TEXT,
        uncertain INTEGER NOT NULL DEFAULT 0,
        PRIMARY KEY(scope,session,key)
    );
    CREATE INDEX IF NOT EXISTS usage_by_day ON usage(scope,day,at);
    CREATE INDEX IF NOT EXISTS usage_by_amount ON usage(scope,session,turn,input,cached,output,total);
    CREATE INDEX IF NOT EXISTS legacy_by_thread ON usage(scope,thread,counter) WHERE modern=0;
    CREATE UNIQUE INDEX IF NOT EXISTS usage_shadow ON usage(scope,session,shadow) WHERE shadow IS NOT NULL;
";

#[cfg(test)]
mod tests;
