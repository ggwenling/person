use crate::{publish_motion, set_constraint, PauseReason};
use std::{ffi::c_void, io};
use tauri::{AppHandle, Manager, WebviewWindow};
use webview2_com::{
    Microsoft::Web::WebView2::Win32::{
        COREWEBVIEW2_PERMISSION_STATE_DENY,
        COREWEBVIEW2_PROCESS_FAILED_KIND_BROWSER_PROCESS_EXITED,
        COREWEBVIEW2_PROCESS_FAILED_KIND_RENDER_PROCESS_EXITED,
    },
    PermissionRequestedEventHandler, ProcessFailedEventHandler,
};
use windows_sys::Win32::{
    Foundation::{HWND, LPARAM, LRESULT, WPARAM},
    System::RemoteDesktop::{
        WTSRegisterSessionNotification, WTSUnRegisterSessionNotification, NOTIFY_FOR_THIS_SESSION,
    },
    UI::{
        Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass},
        WindowsAndMessaging::{
            SystemParametersInfoW, PBT_APMRESUMEAUTOMATIC, PBT_APMRESUMESUSPEND, PBT_APMSUSPEND,
            SIZE_MINIMIZED, SPI_GETCLIENTAREAANIMATION, WM_NCDESTROY, WM_POWERBROADCAST,
            WM_SETTINGCHANGE, WM_SIZE, WM_WTSSESSION_CHANGE, WTS_SESSION_LOCK, WTS_SESSION_UNLOCK,
        },
    },
};

pub fn reduced_motion() -> bool {
    let mut animations: i32 = 0;
    // SPI_GETCLIENTAREAANIMATION expects a pointer to a Win32 BOOL.
    unsafe {
        SystemParametersInfoW(
            SPI_GETCLIENTAREAANIMATION,
            0,
            (&mut animations as *mut i32).cast::<c_void>(),
            0,
        );
    }
    animations == 0
}

pub fn attach(window: &WebviewWindow) -> Result<(), Box<dyn std::error::Error>> {
    let hwnd = window.hwnd()?.0;
    let app = Box::into_raw(Box::new(window.app_handle().clone()));

    // Both calls run on the thread that created the window. The subclass owns
    // the boxed reference until WM_NCDESTROY.
    unsafe {
        if SetWindowSubclass(hwnd, Some(window_proc), 1, app as usize) == 0 {
            drop(Box::from_raw(app));
            return Err(io::Error::last_os_error().into());
        }
        if WTSRegisterSessionNotification(hwnd, NOTIFY_FOR_THIS_SESSION) == 0 {
            eprintln!(
                "Windows session notifications unavailable: {}",
                io::Error::last_os_error()
            );
        }
    }

    let window_for_recovery = window.clone();
    window.with_webview(move |platform| {
        let registration = unsafe {
            platform.controller().CoreWebView2().and_then(|webview| {
                let permission = PermissionRequestedEventHandler::create(Box::new(|_, args| {
                    if let Some(args) = args {
                        args.SetState(COREWEBVIEW2_PERMISSION_STATE_DENY)?;
                    }
                    Ok(())
                }));
                webview.add_PermissionRequested(&permission, &mut 0)?;

                let handler = ProcessFailedEventHandler::create(Box::new(move |_, args| {
                    let Some(args) = args else { return Ok(()) };
                    let mut kind = Default::default();
                    args.ProcessFailedKind(&mut kind)?;
                    if kind == COREWEBVIEW2_PROCESS_FAILED_KIND_BROWSER_PROCESS_EXITED {
                        set_constraint(window_for_recovery.app_handle(), PauseReason::Reload, true);
                    }
                    if kind == COREWEBVIEW2_PROCESS_FAILED_KIND_RENDER_PROCESS_EXITED {
                        let app = window_for_recovery.app_handle();
                        set_constraint(app, PauseReason::Reload, true);
                        let window = window_for_recovery.clone();
                        let _ = app.run_on_main_thread(move || {
                            let _ = window.reload();
                        });
                    }
                    Ok(())
                }));
                webview.add_ProcessFailed(&handler, &mut 0)
            })
        };
        if let Err(error) = registration {
            eprintln!("WebView2 lifecycle handlers unavailable: {error}");
        }
    })?;
    Ok(())
}

unsafe extern "system" fn window_proc(
    hwnd: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    id: usize,
    data: usize,
) -> LRESULT {
    if message == WM_NCDESTROY {
        WTSUnRegisterSessionNotification(hwnd);
        RemoveWindowSubclass(hwnd, Some(window_proc), id);
        drop(Box::from_raw(data as *mut AppHandle));
        return DefSubclassProc(hwnd, message, wparam, lparam);
    }

    let app = &*(data as *const AppHandle);
    match (message, wparam as u32) {
        (WM_SIZE, state) => set_constraint(app, PauseReason::Minimized, state == SIZE_MINIMIZED),
        (WM_WTSSESSION_CHANGE, WTS_SESSION_LOCK) => set_constraint(app, PauseReason::Locked, true),
        (WM_WTSSESSION_CHANGE, WTS_SESSION_UNLOCK) => {
            set_constraint(app, PauseReason::Locked, false)
        }
        (WM_POWERBROADCAST, PBT_APMSUSPEND) => set_constraint(app, PauseReason::Suspended, true),
        (WM_POWERBROADCAST, PBT_APMRESUMEAUTOMATIC | PBT_APMRESUMESUSPEND) => {
            set_constraint(app, PauseReason::Suspended, false);
        }
        (WM_SETTINGCHANGE, _) => publish_motion(app),
        _ => {}
    }
    DefSubclassProc(hwnd, message, wparam, lparam)
}
