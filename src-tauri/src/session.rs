use crate::daily_store::DailyStore;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::path::PathBuf;
use std::time::Duration;
use uuid::Uuid;

const MAX_SAMPLE_GAP: Duration = Duration::from_secs(2);

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum Status {
    #[default]
    LockedIdle,
    DailyReady,
    Running,
    Paused,
    SavePending,
    Completed,
    Home,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum PauseReason {
    User,
    Confirmation,
    Minimized,
    Locked,
    Suspended,
    Reload,
    ClockGap,
}

#[derive(Debug, PartialEq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum ErrorCode {
    InvalidDuration,
    InvalidState,
    EnvironmentBlocked,
    InvalidRequest,
    InvalidSender,
    StaleSession,
    StorageUnavailable,
    SaveFailed,
    MeditationRequired,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Snapshot {
    session_id: Option<Uuid>,
    pub revision: u64,
    pub status: Status,
    duration_minutes: u8,
    target_ms: u32,
    active_elapsed_ms: f64,
    remaining_ms: f64,
    pause_reason: Option<PauseReason>,
    environment_constraints: Vec<PauseReason>,
}

#[derive(Debug, Deserialize)]
#[serde(
    rename_all = "camelCase",
    rename_all_fields = "camelCase",
    tag = "action",
    deny_unknown_fields
)]
enum Request {
    GetSnapshot,
    Start {
        duration_minutes: Value,
    },
    Pause {
        session_id: Option<String>,
        reason: Option<Confirmation>,
    },
    Resume {
        session_id: Option<String>,
    },
    Cancel {
        session_id: Option<String>,
    },
    EnterHome {
        session_id: Option<String>,
    },
    RetrySave,
    Quit,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
enum Confirmation {
    Confirmation,
}

#[derive(Debug)]
pub struct Session {
    records: DailyStore,
    pending: Option<DateTime<Utc>>,
    session_id: Option<Uuid>,
    revision: u64,
    status: Status,
    duration_minutes: Option<u8>,
    active_elapsed: Duration,
    last_sample: Duration,
    pause_reason: Option<PauseReason>,
    constraints: Vec<PauseReason>,
}

#[cfg(test)]
impl Default for Session {
    fn default() -> Self {
        Self::new(":memory:".into())
    }
}

impl Session {
    pub fn new(path: PathBuf) -> Self {
        Self {
            records: DailyStore::new(path),
            pending: None,
            session_id: None,
            revision: 0,
            status: Status::LockedIdle,
            duration_minutes: None,
            active_elapsed: Duration::ZERO,
            last_sample: Duration::ZERO,
            pause_reason: None,
            constraints: Vec::new(),
        }
    }

    fn reset_to(&mut self, status: Status) {
        self.status = status;
        self.session_id = None;
        self.duration_minutes = None;
        self.active_elapsed = Duration::ZERO;
        self.pause_reason = None;
        self.revision += 1;
    }

    pub fn require_today_completion(&mut self, at: DateTime<Utc>) -> Result<(), ErrorCode> {
        let error = match self.records.contains(at) {
            Ok(true) => return Ok(()),
            Ok(false) => ErrorCode::MeditationRequired,
            Err(error) => error,
        };
        if matches!(
            self.status,
            Status::DailyReady | Status::Completed | Status::Home
        ) {
            self.reset_to(Status::LockedIdle);
        }
        Err(error)
    }

    fn save_completion(&mut self) -> Result<(), ErrorCode> {
        let at = self.pending.ok_or(ErrorCode::InvalidState)?;
        self.records.save(at).map_err(|_| ErrorCode::SaveFailed)?;
        self.pending = None;
        self.status = Status::Completed;
        self.revision += 1;
        Ok(())
    }

    pub fn status(&self) -> Status {
        self.status
    }

    pub fn revision(&self) -> u64 {
        self.revision
    }

    fn duration_minutes(&self) -> u8 {
        self.duration_minutes.unwrap_or(5)
    }

    fn target(&self) -> Duration {
        Duration::from_secs(u64::from(self.duration_minutes()) * 60)
    }

    pub fn snapshot(&self) -> Snapshot {
        Snapshot {
            session_id: self.session_id,
            revision: self.revision,
            status: self.status(),
            duration_minutes: self.duration_minutes(),
            target_ms: u32::from(self.duration_minutes()) * 60_000,
            active_elapsed_ms: self.active_elapsed.as_secs_f64() * 1_000.0,
            remaining_ms: (self.target() - self.active_elapsed).as_secs_f64() * 1_000.0,
            pause_reason: self.pause_reason,
            environment_constraints: self.constraints.clone(),
        }
    }

    pub fn apply(&mut self, payload: Value, now: Duration) -> Result<bool, ErrorCode> {
        self.apply_at(payload, now, Utc::now())
    }

    fn apply_at(
        &mut self,
        payload: Value,
        now: Duration,
        at: DateTime<Utc>,
    ) -> Result<bool, ErrorCode> {
        use ErrorCode::*;
        use Request::*;

        if ["sessionId", "reason"]
            .iter()
            .any(|key| payload.get(key).is_some_and(Value::is_null))
        {
            return Err(InvalidRequest);
        }
        let request: Request = serde_json::from_value(payload).map_err(|_| InvalidRequest)?;
        let supplied_id = match &request {
            Pause { session_id, .. }
            | Resume { session_id }
            | Cancel { session_id }
            | EnterHome { session_id } => session_id.as_deref(),
            _ => None,
        };
        if let Some(supplied_id) = supplied_id {
            if Uuid::parse_str(supplied_id).ok() != self.session_id || self.session_id.is_none() {
                return Err(StaleSession);
            }
        }

        match request {
            GetSnapshot => {
                if matches!(self.status, Status::LockedIdle | Status::DailyReady) {
                    let today = if self.records.contains(at)? {
                        Status::DailyReady
                    } else {
                        Status::LockedIdle
                    };
                    if self.status != today {
                        self.reset_to(today);
                    }
                }
            }
            RetrySave => self.save_completion()?,
            Quit => return Ok(true),
            Start { duration_minutes } => {
                let minutes = duration_minutes.as_f64().ok_or(InvalidDuration)?;
                if !(5.0..=10.0).contains(&minutes) || minutes.fract() != 0.0 {
                    return Err(InvalidDuration);
                }
                if self.status() != Status::LockedIdle {
                    return Err(InvalidState);
                }
                if !self.constraints.is_empty() {
                    return Err(EnvironmentBlocked);
                }
                if self.records.contains(at)? {
                    self.reset_to(Status::DailyReady);
                    return Ok(false);
                }
                self.session_id = Some(Uuid::new_v4());
                self.duration_minutes = Some(minutes as u8);
                self.start_sampling(now);
            }
            Pause { reason, .. } => {
                let reason = if reason.is_some() {
                    PauseReason::Confirmation
                } else {
                    PauseReason::User
                };
                if self.status() == Status::Paused && reason == PauseReason::Confirmation {
                    return Ok(false);
                }
                if self.status() != Status::Running {
                    return Err(InvalidState);
                }
                self.pause(now, reason, at);
            }
            Resume { .. } => {
                if self.status() != Status::Paused {
                    return Err(InvalidState);
                }
                if !self.constraints.is_empty() {
                    return Err(EnvironmentBlocked);
                }
                self.start_sampling(now);
            }
            Cancel { .. } => {
                if self.status() != Status::Paused {
                    return Err(InvalidState);
                }
                self.reset_to(Status::LockedIdle);
            }
            EnterHome { .. } => {
                self.require_today_completion(at)?;
                if !matches!(
                    self.status,
                    Status::LockedIdle | Status::DailyReady | Status::Completed | Status::Home
                ) {
                    return Err(InvalidState);
                }
                if self.status != Status::Home {
                    self.status = Status::Home;
                    self.revision += 1;
                }
            }
        }
        Ok(false)
    }

    pub fn sample(&mut self, now: Duration) {
        self.sample_with_clock(now, Utc::now);
    }

    fn sample_with_clock(&mut self, now: Duration, utc_now: impl FnOnce() -> DateTime<Utc>) {
        if self.status() != Status::Running {
            return;
        }
        let gap = now.checked_sub(self.last_sample);
        self.last_sample = now;
        match gap {
            Some(gap) if gap <= MAX_SAMPLE_GAP => {
                if gap.is_zero() {
                    return;
                }
                self.active_elapsed = (self.active_elapsed + gap).min(self.target());
                if self.active_elapsed == self.target() {
                    self.pending = Some(utc_now());
                    self.status = Status::SavePending;
                    // On failure the pending instant survives until an explicit retry.
                    let _ = self.save_completion();
                }
                self.revision += 1;
            }
            _ => self.mark_paused(PauseReason::ClockGap),
        }
    }

    pub fn set_constraint(&mut self, now: Duration, reason: PauseReason, active: bool) {
        match self.constraints.iter().position(|entry| *entry == reason) {
            None if active => {
                self.constraints.push(reason);
                self.pause(now, reason, Utc::now());
            }
            Some(index) if !active => {
                self.constraints.remove(index);
            }
            _ => return,
        }
        self.revision += 1;
    }

    fn start_sampling(&mut self, now: Duration) {
        self.status = Status::Running;
        self.last_sample = now;
        self.pause_reason = None;
        self.revision += 1;
    }

    fn pause(&mut self, now: Duration, reason: PauseReason, at: DateTime<Utc>) {
        self.sample_with_clock(now, || at);
        if self.status() == Status::Running {
            self.mark_paused(reason);
        }
    }

    fn mark_paused(&mut self, reason: PauseReason) {
        self.status = Status::Paused;
        self.pause_reason = Some(reason);
        self.revision += 1;
    }
}

#[cfg(test)]
mod tests;
