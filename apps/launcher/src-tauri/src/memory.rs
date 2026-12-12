//! Keeps the launcher light while it is not on screen.
//!
//! When the window is minimized (by the user, or by the launcher itself when a game starts) the WebView
//! is hidden and suspended — its scripts and timers stop and Chromium trims its memory — and the
//! physical memory of the launcher and its WebView processes is handed back to Windows, so the game gets
//! it. Restoring the window resumes everything and tells the UI to fetch what it missed
//! (`launcher-resumed`). Game output is not sent while in the background (see [`crate::game_logs`]).

use std::sync::atomic::{AtomicBool, Ordering};
use tauri::{AppHandle, Manager, Window};

static BACKGROUND: AtomicBool = AtomicBool::new(false);
/// The launcher minimized itself for a game, so it comes back when the game closes.
static MINIMIZED_FOR_GAME: AtomicBool = AtomicBool::new(false);

/// The UI is suspended: events sent to it would only pile up.
pub fn in_background() -> bool {
    BACKGROUND.load(Ordering::Relaxed)
}

fn main_window(app: &AppHandle) -> Option<Window> {
    app.get_window("main")
}

/// Window events: follow the minimized state.
pub fn on_window_event(window: &Window, event: &tauri::WindowEvent) {
    match event {
        tauri::WindowEvent::Resized(_) => {
            if window.is_minimized().unwrap_or(false) {
                enter_background(window);
            } else {
                leave_background(window);
            }
        }
        tauri::WindowEvent::Focused(true) => leave_background(window),
        _ => {}
    }
}

/// A game has started: minimize the launcher if the setting asks for it.
pub fn game_started(app: &AppHandle, minimize: bool) {
    let Some(window) = main_window(app) else { return };
    if !minimize || window.is_minimized().unwrap_or(false) {
        return;
    }
    MINIMIZED_FOR_GAME.store(true, Ordering::Relaxed);
    let _ = window.minimize();
    // The Resized event does the same, but it is not guaranteed on every Windows version.
    enter_background(&window);
}

/// No game is running any more: bring back a launcher that minimized itself.
pub fn games_finished(app: &AppHandle) {
    if !MINIMIZED_FOR_GAME.swap(false, Ordering::Relaxed) {
        return;
    }
    bring_to_front(app);
}

/// Show the launcher again, resuming its UI if it was minimized.
pub fn bring_to_front(app: &AppHandle) {
    if let Some(window) = main_window(app) {
        if window.is_minimized().unwrap_or(false) {
            let _ = window.unminimize();
        }
        leave_background(&window);
        let _ = window.set_focus();
    }
}

fn enter_background(window: &Window) {
    if BACKGROUND.swap(true, Ordering::Relaxed) {
        return;
    }
    tracing::debug!("launcher en segundo plano: WebView suspendido");
    platform::suspend(window);
}

fn leave_background(window: &Window) {
    if !BACKGROUND.swap(false, Ordering::Relaxed) {
        return;
    }
    // A manual restore cancels coming back by itself.
    MINIMIZED_FOR_GAME.store(false, Ordering::Relaxed);
    platform::resume(window);
    let _ = window.emit("launcher-resumed", ());
}

#[cfg(windows)]
mod platform {
    use tauri::Window;
    use webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2_3;
    use webview2_com::TrySuspendCompletedHandler;
    use windows::core::Interface;

    pub fn suspend(window: &Window) {
        let _ = window.with_webview(|webview| unsafe {
            let controller = webview.controller();
            // Suspending requires a hidden WebView.
            let _ = controller.SetIsVisible(false);
            let Ok(core) = controller.CoreWebView2() else { return };
            let mut browser_pid = 0u32;
            let _ = core.BrowserProcessId(&mut browser_pid);
            let handler = TrySuspendCompletedHandler::create(Box::new(move |_, _| {
                trim::process_tree(browser_pid);
                Ok(())
            }));
            match core.cast::<ICoreWebView2_3>() {
                Ok(core3) => {
                    if core3.TrySuspend(&handler).is_err() {
                        trim::process_tree(browser_pid);
                    }
                }
                Err(_) => trim::process_tree(browser_pid),
            }
        });
    }

    pub fn resume(window: &Window) {
        let _ = window.with_webview(|webview| unsafe {
            let controller = webview.controller();
            if let Ok(core3) = controller
                .CoreWebView2()
                .and_then(|core| core.cast::<ICoreWebView2_3>())
            {
                let _ = core3.Resume();
            }
            let _ = controller.SetIsVisible(true);
        });
    }

    mod trim {
        use windows_sys::Win32::Foundation::{CloseHandle, INVALID_HANDLE_VALUE};
        use windows_sys::Win32::System::Diagnostics::ToolHelp::{
            CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS,
        };
        use windows_sys::Win32::System::ProcessStatus::EmptyWorkingSet;
        use windows_sys::Win32::System::Threading::{
            GetCurrentProcess, GetCurrentProcessId, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SET_QUOTA,
        };

        /// Hands the physical memory of the launcher and of its WebView2 processes (the browser process
        /// and its children) back to Windows. Pages come back on demand when the window is shown again.
        pub fn process_tree(browser_pid: u32) {
            unsafe {
                EmptyWorkingSet(GetCurrentProcess());
                if browser_pid == 0 || browser_pid == GetCurrentProcessId() {
                    return;
                }
                let mut pids = vec![browser_pid];
                let snapshot = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
                if snapshot != INVALID_HANDLE_VALUE {
                    let mut entry: PROCESSENTRY32W = std::mem::zeroed();
                    entry.dwSize = std::mem::size_of::<PROCESSENTRY32W>() as u32;
                    if Process32FirstW(snapshot, &mut entry) != 0 {
                        loop {
                            if entry.th32ParentProcessID == browser_pid {
                                pids.push(entry.th32ProcessID);
                            }
                            if Process32NextW(snapshot, &mut entry) == 0 {
                                break;
                            }
                        }
                    }
                    CloseHandle(snapshot);
                }
                for pid in pids {
                    let process = OpenProcess(PROCESS_SET_QUOTA | PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
                    if !process.is_null() {
                        EmptyWorkingSet(process);
                        CloseHandle(process);
                    }
                }
            }
        }
    }
}

#[cfg(not(windows))]
mod platform {
    use tauri::Window;

    pub fn suspend(_window: &Window) {}
    pub fn resume(_window: &Window) {}
}
