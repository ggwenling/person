#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod codex_usage;
mod daily_store;
mod session;
#[cfg(windows)]
mod windows;

use chrono::Utc;
use serde_json::{json, Value};
use session::{ErrorCode, PauseReason, Session, Status};
use std::{
    path::PathBuf,
    sync::{Arc, Mutex, MutexGuard},
    time::{Duration, Instant},
};
use tauri::{
    webview::{NewWindowResponse, PageLoadEvent},
    AppHandle, Emitter, EventTarget, LogicalSize, Manager, State, Url, WebviewWindow,
    WebviewWindowBuilder, WindowEvent,
};
use tokio::sync::Notify;

const WINDOW: &str = "main";
const SNAPSHOT_EVENT: &str = "meditation-snapshot";
const MOTION_EVENT: &str = "meditation-reduced-motion";

struct Meditation {
    origin: Instant,
    session: Mutex<Session>,
    changed: Notify,
}

struct CodexUsage {
    database: PathBuf,
    scan: Arc<tokio::sync::Mutex<Option<(Instant, codex_usage::UsageSummary)>>>,
}

impl Meditation {
    fn new(path: std::path::PathBuf) -> Self {
        Self {
            origin: Instant::now(),
            session: Mutex::new(Session::new(path)),
            changed: Notify::new(),
        }
    }

    fn lock(&self) -> MutexGuard<'_, Session> {
        self.session
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    fn update<T>(&self, app: &AppHandle, apply: impl FnOnce(&mut Session, Duration) -> T) -> T {
        let (result, update) = {
            let mut session = self.lock();
            let previous_revision = session.revision();
            let result = apply(&mut session, self.origin.elapsed());
            let update = (session.revision() != previous_revision).then(|| session.snapshot());
            (result, update)
        };
        if let Some(snapshot) = update {
            let _ = app.emit_to(
                EventTarget::webview_window(WINDOW),
                SNAPSHOT_EVENT,
                snapshot,
            );
            self.changed.notify_one();
        }
        result
    }

    async fn sample_when_running(app: AppHandle) {
        let meditation = app.state::<Meditation>();
        loop {
            if meditation.lock().status() != Status::Running {
                meditation.changed.notified().await;
                continue;
            }
            tokio::select! {
                _ = meditation.changed.notified() => {}
                _ = tokio::time::sleep(Duration::from_millis(250)) => {
                    meditation.update(&app, Session::sample);
                }
            }
        }
    }
}

fn set_constraint(app: &AppHandle, reason: PauseReason, active: bool) {
    app.state::<Meditation>().update(app, |session, now| {
        session.set_constraint(now, reason, active)
    });
}

fn publish_motion(app: &AppHandle) {
    let _ = app.emit_to(
        EventTarget::webview_window(WINDOW),
        MOTION_EVENT,
        reduced_motion(),
    );
}

fn reduced_motion() -> bool {
    #[cfg(windows)]
    return windows::reduced_motion();

    #[cfg(not(windows))]
    false
}

fn trusted_url(url: &Url, expected: &Url) -> bool {
    url.scheme() == expected.scheme()
        && url.host_str() == expected.host_str()
        && url.port_or_known_default() == expected.port_or_known_default()
        && url.username().is_empty()
        && url.password().is_none()
        && matches!(url.path(), "/" | "/index.html")
}

fn app_document(app: &AppHandle) -> Url {
    app.config()
        .build
        .dev_url
        .clone()
        .filter(|_| tauri::is_dev())
        .unwrap_or_else(|| Url::parse("https://tauri.localhost/").expect("valid desktop URL"))
}

fn is_trusted(window: &WebviewWindow) -> bool {
    window.label() == WINDOW
        && window
            .url()
            .is_ok_and(|url| trusted_url(&url, &app_document(window.app_handle())))
}

#[tauri::command]
fn meditation_request(window: WebviewWindow, state: State<Meditation>, payload: Value) -> Value {
    if !is_trusted(&window) {
        return json!({ "ok": false, "code": ErrorCode::InvalidSender });
    }

    let (result, snapshot) = state.update(window.app_handle(), |session, now| {
        (session.apply(payload, now), session.snapshot())
    });

    match result {
        Ok(quit) => {
            if quit {
                let app = window.app_handle().clone();
                let _ = app.clone().run_on_main_thread(move || app.exit(0));
            }
            json!({ "ok": true, "snapshot": snapshot })
        }
        Err(ErrorCode::MeditationRequired) => json!({
            "ok": false, "code": ErrorCode::MeditationRequired, "snapshot": snapshot
        }),
        Err(code) => json!({ "ok": false, "code": code }),
    }
}

#[tauri::command]
fn meditation_reduced_motion(window: WebviewWindow) -> Result<bool, ErrorCode> {
    if !is_trusted(&window) {
        return Err(ErrorCode::InvalidSender);
    }
    Ok(reduced_motion())
}

#[tauri::command]
async fn codex_usage_today(
    window: WebviewWindow,
    meditation: State<'_, Meditation>,
    usage: State<'_, CodexUsage>,
) -> Result<codex_usage::UsageSummary, ErrorCode> {
    if !is_trusted(&window) {
        return Err(ErrorCode::InvalidSender);
    }

    let arrived = Instant::now();
    let mut scan = usage.scan.clone().lock_owned().await;
    let at = Utc::now();
    meditation.update(window.app_handle(), |session, _| {
        session.require_today_completion(at)
    })?;
    if let Some((finished, summary)) = scan.as_ref() {
        if *finished >= arrived && summary.day == daily_store::day(at) {
            return Ok(summary.clone());
        }
    }

    let database = usage.database.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let root = codex_usage::codex_home();
        let summary = codex_usage::query_today(root.as_deref(), &database, at)?;
        *scan = Some((Instant::now(), summary.clone()));
        Ok::<_, rusqlite::Error>(summary)
    })
    .await
    .map_err(|_| ErrorCode::StorageUnavailable)?
    .map_err(ErrorCode::from)
}

fn main() {
    tauri::Builder::default()
        .invoke_handler(tauri::generate_handler![
            meditation_request,
            meditation_reduced_motion,
            codex_usage_today
        ])
        .on_window_event(|window, event| {
            if let WindowEvent::CloseRequested { api, .. } = event {
                if window.label() == WINDOW {
                    // Route native close through the same process shutdown as the exit button.
                    api.prevent_close();
                    window.app_handle().exit(0);
                }
            }
        })
        .setup(|app| {
            let data_dir = app.path().app_local_data_dir()?;
            app.manage(Meditation::new(data_dir.join("meditation.sqlite3")));
            app.manage(CodexUsage {
                database: data_dir.join("codex-usage.sqlite3"),
                scan: Arc::new(tokio::sync::Mutex::new(None)),
            });
            let config = &app.config().app.windows[0];
            let expected = app_document(app.handle());
            let window = WebviewWindowBuilder::from_config(app, config)?
                .on_navigation(move |url| trusted_url(url, &expected))
                .on_new_window(|_, _| NewWindowResponse::Deny)
                .on_page_load(|window, payload| {
                    set_constraint(
                        window.app_handle(),
                        PauseReason::Reload,
                        payload.event() == PageLoadEvent::Started,
                    );
                })
                .build()?;

            #[cfg(windows)]
            windows::attach(&window)?;

            tauri::async_runtime::spawn(Meditation::sample_when_running(app.handle().clone()));
            if let Some(monitor) = window.current_monitor()? {
                let area = monitor
                    .work_area()
                    .size
                    .to_logical::<f64>(monitor.scale_factor());
                window.set_min_size(Some(LogicalSize::new(
                    area.width.min(800.0),
                    area.height.min(620.0),
                )))?;
                window.set_size(LogicalSize::new(
                    area.width.min(1100.0),
                    area.height.min(760.0),
                ))?;
                window.center()?;
            }
            window.show()?;
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("unable to run Meditation Gate");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn local_document_only() {
        let local = Url::parse("https://tauri.localhost/").unwrap();
        assert!(trusted_url(
            &Url::parse("https://tauri.localhost/index.html#workspace").unwrap(),
            &local
        ));
        for source in [
            "https://tauri.localhost/assets/app.js",
            "https://tauri.localhost.evil.invalid/",
            "https://tauri.localhost:8123/",
            "http://tauri.localhost/",
            "https://name@tauri.localhost/",
            "file:///index.html",
        ] {
            assert!(!trusted_url(&Url::parse(source).unwrap(), &local));
        }
    }
}
