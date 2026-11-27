use super::*;
use serde_json::json;

fn ms(value: u64) -> Duration {
    Duration::from_millis(value)
}

fn act(session: &mut Session, now: u64, action: &str) -> Result<bool, ErrorCode> {
    session.apply(json!({"action": action}), ms(now))
}

fn start(session: &mut Session, minutes: u8, now: u64) {
    assert_eq!(
        session.apply(
            json!({"action": "start", "durationMinutes": minutes}),
            ms(now)
        ),
        Ok(false)
    );
}

fn run(session: &mut Session, from: u64, until: u64) {
    for now in ((from + 250)..until).step_by(250) {
        session.sample(ms(now));
    }
    session.sample(ms(until));
}

#[test]
fn cold_start_and_all_durations() {
    for minutes in 5..=10 {
        let mut session = Session::default();
        assert_eq!(session.status(), Status::LockedIdle);
        assert_eq!(session.snapshot().duration_minutes, 5);
        assert_eq!(
            act(&mut session, 0, "enterHome"),
            Err(ErrorCode::MeditationRequired)
        );

        start(&mut session, minutes, 0);
        let target_ms = u64::from(minutes) * 60_000;
        assert_eq!(u64::from(session.snapshot().target_ms), target_ms);
        run(&mut session, 0, target_ms - 1);
        assert_eq!(session.status(), Status::Running);
        assert_eq!((session.snapshot().remaining_ms / 1_000.0).ceil(), 1.0);
        assert_eq!(
            act(&mut session, target_ms - 1, "enterHome"),
            Err(ErrorCode::MeditationRequired)
        );

        session.sample(ms(target_ms));
        assert_eq!(session.status(), Status::Completed);
        let revision = session.revision();
        session.sample(ms(target_ms + 10_000));
        assert_eq!(session.revision(), revision);
        assert_eq!(session.snapshot().active_elapsed_ms, target_ms as f64);
        assert_eq!(act(&mut session, target_ms, "enterHome"), Ok(false));
        assert_eq!(act(&mut session, target_ms, "enterHome"), Ok(false));
        session.set_constraint(ms(target_ms + 1), PauseReason::Reload, true);
        session.set_constraint(ms(target_ms + 2), PauseReason::Reload, false);
        assert_eq!(session.status(), Status::Home);
        assert_eq!(Session::default().status(), Status::LockedIdle);
    }
}

#[test]
fn rejects_invalid_fields_durations_and_shortcuts() {
    let mut session = Session::default();
    for duration in [
        json!(0),
        json!(4),
        json!(11),
        json!(6.5),
        json!("5"),
        json!(null),
        json!(true),
        json!({}),
    ] {
        assert_eq!(
            session.apply(json!({"action":"start","durationMinutes":duration}), ms(0)),
            Err(ErrorCode::InvalidDuration)
        );
    }
    for request in [
        json!({}),
        json!({"action":"complete"}),
        json!({"action":"start","durationMinutes":5,"targetMs":0}),
        json!({"action":"pause","reason":"suspended"}),
    ] {
        assert_eq!(
            session.apply(request, ms(0)),
            Err(ErrorCode::InvalidRequest)
        );
    }
    assert_eq!(session.revision(), 0);
}

#[test]
fn pauses_without_accumulating_and_cancels_with_new_session_id() {
    let mut session = Session::default();
    start(&mut session, 5, 0);
    assert_eq!(
        session.apply(json!({"action":"start","durationMinutes":6}), ms(0)),
        Err(ErrorCode::InvalidState)
    );
    run(&mut session, 0, 59_900);
    assert_eq!(act(&mut session, 60_000, "pause"), Ok(false));
    assert_eq!(
        act(&mut session, 60_001, "pause"),
        Err(ErrorCode::InvalidState)
    );
    assert_eq!(
        act(&mut session, 60_002, "enterHome"),
        Err(ErrorCode::MeditationRequired)
    );
    session.sample(ms(180_000));
    assert_eq!(session.snapshot().active_elapsed_ms, 60_000.0);
    assert_eq!(act(&mut session, 180_000, "resume"), Ok(false));
    assert_eq!(
        act(&mut session, 180_001, "resume"),
        Err(ErrorCode::InvalidState)
    );
    run(&mut session, 180_000, 420_000);
    assert_eq!(session.status(), Status::Completed);

    let mut session = Session::default();
    start(&mut session, 8, 0);
    let previous = session.session_id.unwrap();
    assert_eq!(
        act(&mut session, 250, "cancel"),
        Err(ErrorCode::InvalidState)
    );
    assert_eq!(
        session.apply(json!({"action":"pause","reason":"confirmation"}), ms(250)),
        Ok(false)
    );
    assert_eq!(act(&mut session, 10_000, "cancel"), Ok(false));
    assert_eq!(session.snapshot().active_elapsed_ms, 0.0);
    start(&mut session, 5, 11_000);
    assert_eq!(
        session.apply(json!({"action":"pause","sessionId":previous}), ms(11_000)),
        Err(ErrorCode::StaleSession)
    );
    assert_ne!(session.session_id, Some(previous));
}

#[test]
fn lifecycle_restrictions_stack_and_require_manual_resume() {
    for reason in [
        PauseReason::Minimized,
        PauseReason::Locked,
        PauseReason::Suspended,
        PauseReason::Reload,
    ] {
        let mut session = Session::default();
        start(&mut session, 5, 0);
        session.sample(ms(250));
        session.set_constraint(ms(300), reason, true);
        session.set_constraint(ms(400), PauseReason::ClockGap, true);
        assert_eq!(session.snapshot().pause_reason, Some(reason));
        assert_eq!(session.snapshot().active_elapsed_ms, 300.0);
        assert_eq!(
            act(&mut session, 500, "resume"),
            Err(ErrorCode::EnvironmentBlocked)
        );
        session.set_constraint(ms(600), reason, false);
        assert_eq!(
            act(&mut session, 700, "resume"),
            Err(ErrorCode::EnvironmentBlocked)
        );
        session.set_constraint(ms(800), PauseReason::ClockGap, false);
        assert_eq!(session.status(), Status::Paused);
        assert_eq!(act(&mut session, 5_000, "resume"), Ok(false));
        session.sample(ms(5_250));
        assert_eq!(session.snapshot().active_elapsed_ms, 550.0);
    }
}

#[test]
fn clock_gaps_are_discarded() {
    for time in [249, 2_251, 300_250] {
        let mut session = Session::default();
        start(&mut session, 5, 0);
        session.sample(ms(250));
        session.sample(ms(time));
        assert_eq!(session.status(), Status::Paused);
        assert_eq!(session.snapshot().pause_reason, Some(PauseReason::ClockGap));
        assert_eq!(session.snapshot().active_elapsed_ms, 250.0);
    }
    let mut session = Session::default();
    start(&mut session, 5, 0);
    session.sample(ms(2_000));
    assert_eq!(session.status(), Status::Running);
}

fn utc(value: &str) -> DateTime<Utc> {
    value.parse().unwrap()
}

fn finish_at(session: &mut Session, finish: DateTime<Utc>) {
    let start = finish - chrono::Duration::minutes(5);
    session
        .apply_at(json!({"action":"start","durationMinutes":5}), ms(0), start)
        .unwrap();
    for elapsed in (1000..=300_000).step_by(1000) {
        session.sample_with_clock(ms(elapsed), || {
            start + chrono::Duration::milliseconds(elapsed as i64)
        });
    }
}

#[test]
fn credits_completion_day_and_restores_from_disk_without_entering() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("meditation.sqlite3");
    let midnight = utc("2026-11-27T16:00:00Z");
    let before = midnight - chrono::Duration::milliseconds(1);
    let after = midnight + chrono::Duration::hours(13);
    {
        let mut session = Session::new(path.clone());
        finish_at(&mut session, midnight);
        assert_eq!(session.status(), Status::Completed);
        assert!(!session.records.contains(before).unwrap());
        assert!(session.records.contains(after).unwrap());
    }
    let mut reopened = Session::new(path.clone());
    reopened
        .apply_at(json!({"action":"getSnapshot"}), ms(0), after)
        .unwrap();
    assert_eq!(reopened.status(), Status::DailyReady);
    reopened
        .apply_at(json!({"action":"enterHome"}), ms(1), after)
        .unwrap();
    assert_eq!(reopened.status(), Status::Home);
    let tomorrow = midnight + chrono::Duration::days(1);
    reopened
        .apply_at(json!({"action":"getSnapshot"}), ms(3), tomorrow)
        .unwrap();
    assert_eq!(reopened.status(), Status::Home);
    assert_eq!(
        reopened.apply_at(json!({"action":"enterHome"}), ms(4), tomorrow),
        Err(ErrorCode::MeditationRequired)
    );
    assert_eq!(reopened.status(), Status::LockedIdle);
    let mut next_launch = Session::new(path);
    next_launch
        .apply_at(json!({"action":"getSnapshot"}), ms(0), tomorrow)
        .unwrap();
    assert_eq!(next_launch.status(), Status::LockedIdle);
}

#[test]
fn welcome_requires_an_explicit_entry_and_rechecks_the_day() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("meditation.sqlite3");
    let midnight = utc("2026-11-27T16:00:00Z");
    let before = midnight - chrono::Duration::milliseconds(1);
    let mut welcome = Session::new(path.clone());
    welcome
        .apply_at(json!({"action":"getSnapshot"}), ms(0), before)
        .unwrap();
    assert_eq!(welcome.status(), Status::LockedIdle);

    // Another process completes today's meditation while the duration chooser is open.
    let mut other = Session::new(path);
    finish_at(&mut other, before);
    welcome
        .apply_at(json!({"action":"start","durationMinutes":5}), ms(1), before)
        .unwrap();
    assert_eq!(welcome.status(), Status::DailyReady);
    assert_eq!(welcome.snapshot().active_elapsed_ms, 0.0);
    let revision = welcome.revision();
    assert_eq!(
        welcome.apply_at(json!({"action":"enterHome"}), ms(2), midnight),
        Err(ErrorCode::MeditationRequired)
    );
    assert_eq!(welcome.status(), Status::LockedIdle);
    assert!(welcome.revision() > revision);
}

#[test]
fn failure_to_save_keeps_original_completion_even_when_retried_tomorrow() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("meditation.sqlite3");
    let mut session = Session::new(path.clone());
    let finish = utc("2026-11-27T15:59:59.999Z");
    assert!(!session.records.contains(finish).unwrap());
    let db = rusqlite::Connection::open(path).unwrap();
    db.execute_batch(
        "CREATE TRIGGER fail_write BEFORE INSERT ON meditation_completions
        BEGIN SELECT RAISE(ABORT,'test write failure'); END;",
    )
    .unwrap();
    finish_at(&mut session, finish);
    assert_eq!(session.snapshot().active_elapsed_ms, 300_000.);
    assert_eq!(session.status(), Status::SavePending);
    assert!(!session.records.contains(finish).unwrap());
    assert_eq!(
        act(&mut session, 301_000, "retrySave"),
        Err(ErrorCode::SaveFailed)
    );
    db.execute_batch("DROP TRIGGER fail_write").unwrap();
    let tomorrow = finish + chrono::Duration::seconds(1);
    session
        .apply_at(json!({"action":"retrySave"}), ms(302_000), tomorrow)
        .unwrap();
    assert_eq!(session.status(), Status::Completed);
    assert!(session.records.contains(finish).unwrap());
    assert_eq!(
        session.require_today_completion(tomorrow),
        Err(ErrorCode::MeditationRequired)
    );
    let stored: i64 = db
        .query_row(
            "SELECT completed_at_utc_ms FROM meditation_completions",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(stored, finish.timestamp_millis());
}

#[test]
fn two_sessions_record_the_same_day_once() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("meditation.sqlite3");
    let mut first = Session::new(path.clone());
    let mut second = Session::new(path.clone());
    let finish = utc("2026-11-27T08:10:00Z");
    for session in [&mut first, &mut second] {
        session
            .apply_at(
                json!({"action":"start","durationMinutes":5}),
                ms(0),
                finish - chrono::Duration::minutes(5),
            )
            .unwrap();
    }
    for elapsed in (1000..=300_000).step_by(1000) {
        first.sample_with_clock(ms(elapsed), || finish);
        second.sample_with_clock(ms(elapsed), || finish + chrono::Duration::seconds(1));
    }
    assert_eq!(first.status(), Status::Completed);
    assert_eq!(second.status(), Status::Completed);
    let db = rusqlite::Connection::open(path).unwrap();
    let record: (u32, i64) = db
        .query_row(
            "SELECT COUNT(*), MIN(completed_at_utc_ms) FROM meditation_completions",
            [],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .unwrap();
    assert_eq!(record, (1, finish.timestamp_millis()));
}

#[test]
fn startup_read_error_can_be_retried_and_interrupted_sessions_leave_no_record() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("meditation.sqlite3");
    std::fs::create_dir(&path).unwrap();
    let mut session = Session::new(path.clone());
    assert_eq!(
        act(&mut session, 0, "getSnapshot"),
        Err(ErrorCode::StorageUnavailable)
    );
    std::fs::remove_dir(&path).unwrap();
    assert_eq!(act(&mut session, 0, "getSnapshot"), Ok(false));
    start(&mut session, 5, 0);
    session.sample(ms(1500));
    act(&mut session, 1900, "pause").unwrap();
    act(&mut session, 2000, "cancel").unwrap();
    start(&mut session, 6, 3000);
    drop(session);
    let mut reopened = Session::new(path);
    act(&mut reopened, 0, "getSnapshot").unwrap();
    assert_eq!(reopened.status(), Status::LockedIdle);
    assert_eq!(reopened.snapshot().active_elapsed_ms, 0.0);
    assert_eq!(
        act(&mut reopened, 0, "retrySave"),
        Err(ErrorCode::InvalidState)
    );
}
