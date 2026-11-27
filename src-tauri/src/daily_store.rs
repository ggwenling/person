use chrono::{DateTime, FixedOffset, Utc};
use rusqlite::{params, Connection};
use std::{path::PathBuf, time::Duration};

use crate::session::ErrorCode;

#[derive(Debug)]
pub struct DailyStore {
    path: PathBuf,
    connection: Option<Connection>,
}

impl DailyStore {
    pub fn new(path: PathBuf) -> Self {
        Self {
            path,
            connection: None,
        }
    }

    fn connection(&mut self) -> Result<&Connection, ErrorCode> {
        if self.connection.is_none() {
            if let Some(dir) = self.path.parent().filter(|p| !p.as_os_str().is_empty()) {
                std::fs::create_dir_all(dir).map_err(|_| ErrorCode::StorageUnavailable)?;
            }
            let db = Connection::open(&self.path)?;
            db.busy_timeout(Duration::from_millis(800))?;
            db.execute_batch(
                "CREATE TABLE IF NOT EXISTS meditation_completions (
                completion_day TEXT PRIMARY KEY NOT NULL,
                completed_at_utc_ms INTEGER NOT NULL
            )",
            )?;
            self.connection = Some(db);
        }
        Ok(self.connection.as_ref().expect("opened above"))
    }

    pub fn contains(&mut self, at: DateTime<Utc>) -> Result<bool, ErrorCode> {
        Ok(self.connection()?.query_row(
            "SELECT EXISTS(SELECT 1 FROM meditation_completions WHERE completion_day = ?1)",
            [day(at)],
            |row| row.get(0),
        )?)
    }

    pub fn save(&mut self, at: DateTime<Utc>) -> Result<(), ErrorCode> {
        self.connection()?.execute(
            "INSERT INTO meditation_completions (completion_day, completed_at_utc_ms)
             VALUES (?1, ?2) ON CONFLICT(completion_day) DO NOTHING",
            params![day(at), at.timestamp_millis()],
        )?;
        Ok(())
    }
}

pub(crate) fn day(at: DateTime<Utc>) -> String {
    at.with_timezone(&FixedOffset::east_opt(8 * 3600).unwrap())
        .date_naive()
        .to_string()
}

impl From<rusqlite::Error> for ErrorCode {
    fn from(_: rusqlite::Error) -> Self {
        Self::StorageUnavailable
    }
}
