#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::time::Duration;

use tauri::{
    menu::{Menu, MenuItem},
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
    AppHandle, Manager, Url, WebviewUrl, WebviewWindow, WebviewWindowBuilder, WindowEvent,
};

const MAIN_LABEL: &str = "main";
const X_URL: &str = "https://x.com";

#[cfg(target_os = "windows")]
const WEBVIEW2_ARGS: &str = concat!(
    "--disable-features=msWebOOUI,msPdfOOUI,msSmartScreenProtection,BackForwardCache,Translate,InterestFeedContentSuggestions",
    " --disable-background-networking",
    " --disable-component-update",
    " --disable-sync",
    " --media-cache-size=33554432",
    " --disk-cache-size=67108864",
);

const INIT_SCRIPT: &str = r#"(function () {
  if (window.__xliteInit) return;
  window.__xliteInit = true;

  // Reduce off-screen layout/paint cost on long timelines
  const injectStyle = () => {
    const parent = document.head || document.documentElement;
    if (!parent) return false;
    const style = document.createElement('style');
    style.textContent = 'article[data-testid="tweet"] { content-visibility: auto; contain-intrinsic-size: auto 320px; }';
    parent.appendChild(style);
    return true;
  };
  if (!injectStyle()) {
    document.addEventListener('DOMContentLoaded', injectStyle, { once: true });
  }

  // Pause media immediately when window is hidden/minimized
  document.addEventListener('visibilitychange', () => {
    if (document.hidden) {
      document.querySelectorAll('video, audio').forEach((m) => {
        try { m.pause(); } catch (_) {}
      });
    }
  });
})();"#;

const PAUSE_MEDIA_JS: &str = r#"(function () {
  document.querySelectorAll('video, audio').forEach((m) => {
    try { m.pause(); } catch (_) {}
  });
})();"#;

static WEBVIEW_BROWSER_PID: AtomicU32 = AtomicU32::new(0);
static HIDDEN_TO_TRAY: AtomicBool = AtomicBool::new(false);

fn show_main(app: &AppHandle) {
    let app_c = app.clone();
    let _ = app.run_on_main_thread(move || {
        HIDDEN_TO_TRAY.store(false, Ordering::Release);
        if let Some(win) = app_c.get_webview_window(MAIN_LABEL) {
            win_mem::resume(&win);
            win_mem::set_memory_low(&win, false);
            win_mem::set_eco_qos_tree(false);
            let _ = win.unminimize();
            let _ = win.show();
            let _ = win.set_focus();
        }
    });
}

fn hide_to_tray(app: &AppHandle) {
    let app_c = app.clone();
    let _ = app.run_on_main_thread(move || {
        if HIDDEN_TO_TRAY.swap(true, Ordering::AcqRel) {
            return;
        }
        if let Some(win) = app_c.get_webview_window(MAIN_LABEL) {
            let _ = win.eval(PAUSE_MEDIA_JS);
            let _ = win.hide();
            win_mem::set_memory_low(&win, true);
            win_mem::set_eco_qos_tree(true);
            win_mem::suspend(&win);
            let app_bg = app_c.clone();
            std::thread::spawn(move || {
                std::thread::sleep(Duration::from_millis(600));
                if HIDDEN_TO_TRAY.load(Ordering::Acquire) {
                    win_mem::trim_working_set_tree();
                }
                let _ = app_bg;
            });
        }
    });
}

fn free_ram(app: &AppHandle) {
    let app_c = app.clone();
    let _ = app.run_on_main_thread(move || {
        if let Some(win) = app_c.get_webview_window(MAIN_LABEL) {
            let _ = win.eval(PAUSE_MEDIA_JS);
            win_mem::clear_temp_cache(&win);
            win_mem::trim_working_set_tree();
        }
    });
}

#[cfg(target_os = "windows")]
mod win_mem {
    use super::*;
    use std::collections::{HashMap, HashSet, VecDeque};
    use webview2_com::{
        ClearBrowsingDataCompletedHandler,
        Microsoft::Web::WebView2::Win32::{
            ICoreWebView2Profile2, ICoreWebView2_13, ICoreWebView2_19, ICoreWebView2_3,
            COREWEBVIEW2_BROWSING_DATA_KINDS_CACHE_STORAGE,
            COREWEBVIEW2_BROWSING_DATA_KINDS_DISK_CACHE,
            COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_LOW,
            COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_NORMAL,
        },
        TrySuspendCompletedHandler,
    };
    use windows::core::Interface;
    use windows::Win32::Foundation::{CloseHandle, HANDLE};
    use windows::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W,
        TH32CS_SNAPPROCESS,
    };
    use windows::Win32::System::Memory::{
        SetProcessWorkingSetSizeEx, SETPROCESSWORKINGSETSIZEEX_FLAGS,
    };
    use windows::Win32::System::Threading::{
        GetCurrentProcess, OpenProcess, ProcessPowerThrottling, SetProcessInformation,
        PROCESS_POWER_THROTTLING_CURRENT_VERSION, PROCESS_POWER_THROTTLING_EXECUTION_SPEED,
        PROCESS_POWER_THROTTLING_STATE, PROCESS_SET_INFORMATION, PROCESS_SET_QUOTA,
    };

    pub fn record_browser_pid(win: &WebviewWindow) {
        let _ = win.with_webview(|wv| unsafe {
            if let Ok(core) = wv.controller().CoreWebView2() {
                let mut pid = 0u32;
                if core.BrowserProcessId(&mut pid).is_ok() && pid != 0 {
                    WEBVIEW_BROWSER_PID.store(pid, Ordering::Release);
                }
            }
        });
    }

    pub fn set_memory_low(win: &WebviewWindow, low: bool) {
        let level = if low {
            COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_LOW
        } else {
            COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_NORMAL
        };
        let _ = win.with_webview(move |wv| unsafe {
            if let Ok(core) = wv.controller().CoreWebView2() {
                if let Ok(core19) = core.cast::<ICoreWebView2_19>() {
                    let _ = core19.SetMemoryUsageTargetLevel(level);
                }
            }
        });
    }

    pub fn suspend(win: &WebviewWindow) {
        let _ = win.with_webview(|wv| unsafe {
            let controller = wv.controller();
            let _ = controller.SetIsVisible(false);
            if let Ok(core) = controller.CoreWebView2() {
                if let Ok(core3) = core.cast::<ICoreWebView2_3>() {
                    let handler = TrySuspendCompletedHandler::create(Box::new(|_, _| Ok(())));
                    let _ = core3.TrySuspend(&handler);
                }
            }
        });
    }

    pub fn resume(win: &WebviewWindow) {
        let _ = win.with_webview(|wv| unsafe {
            let controller = wv.controller();
            let _ = controller.SetIsVisible(true);
            if let Ok(core) = controller.CoreWebView2() {
                if let Ok(core3) = core.cast::<ICoreWebView2_3>() {
                    let _ = core3.Resume();
                }
            }
        });
    }

    pub fn clear_temp_cache(win: &WebviewWindow) {
        let _ = win.with_webview(|wv| unsafe {
            if let Ok(core) = wv.controller().CoreWebView2() {
                if let Ok(core13) = core.cast::<ICoreWebView2_13>() {
                    if let Ok(profile) = core13.Profile() {
                        if let Ok(profile2) = profile.cast::<ICoreWebView2Profile2>() {
                            let kinds = COREWEBVIEW2_BROWSING_DATA_KINDS_DISK_CACHE
                                | COREWEBVIEW2_BROWSING_DATA_KINDS_CACHE_STORAGE;
                            let handler =
                                ClearBrowsingDataCompletedHandler::create(Box::new(|_| Ok(())));
                            let _ = profile2.ClearBrowsingData(kinds, &handler);
                        }
                    }
                }
            }
        });
    }

    fn collect_webview_pids() -> Vec<u32> {
        let root = WEBVIEW_BROWSER_PID.load(Ordering::Acquire);
        if root == 0 {
            return Vec::new();
        }
        unsafe {
            let Ok(snap) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else {
                return vec![root];
            };
            let mut children: HashMap<u32, Vec<u32>> = HashMap::new();
            let mut entry = PROCESSENTRY32W {
                dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32,
                ..Default::default()
            };
            if Process32FirstW(snap, &mut entry).is_ok() {
                loop {
                    children
                        .entry(entry.th32ParentProcessID)
                        .or_default()
                        .push(entry.th32ProcessID);
                    if Process32NextW(snap, &mut entry).is_err() {
                        break;
                    }
                }
            }
            let _ = CloseHandle(snap);

            let mut out = Vec::new();
            let mut seen = HashSet::new();
            let mut q = VecDeque::from([root]);
            while let Some(pid) = q.pop_front() {
                if seen.insert(pid) {
                    out.push(pid);
                    if let Some(kids) = children.get(&pid) {
                        for &kid in kids {
                            q.push_back(kid);
                        }
                    }
                }
            }
            out
        }
    }

    fn trim_handle(handle: HANDLE) {
        unsafe {
            let _ = SetProcessWorkingSetSizeEx(
                handle,
                usize::MAX,
                usize::MAX,
                SETPROCESSWORKINGSETSIZEEX_FLAGS(0),
            );
        }
    }

    pub fn trim_working_set_tree() {
        unsafe {
            trim_handle(GetCurrentProcess());
            for pid in collect_webview_pids() {
                if let Ok(h) = OpenProcess(PROCESS_SET_QUOTA, false, pid) {
                    trim_handle(h);
                    let _ = CloseHandle(h);
                }
            }
        }
    }

    pub fn set_eco_qos_tree(enable: bool) {
        let state = PROCESS_POWER_THROTTLING_STATE {
            Version: PROCESS_POWER_THROTTLING_CURRENT_VERSION,
            ControlMask: PROCESS_POWER_THROTTLING_EXECUTION_SPEED,
            StateMask: if enable {
                PROCESS_POWER_THROTTLING_EXECUTION_SPEED
            } else {
                0
            },
        };
        let size = std::mem::size_of::<PROCESS_POWER_THROTTLING_STATE>() as u32;
        unsafe {
            for pid in collect_webview_pids() {
                if let Ok(h) = OpenProcess(PROCESS_SET_INFORMATION, false, pid) {
                    let _ = SetProcessInformation(
                        h,
                        ProcessPowerThrottling,
                        (&state as *const PROCESS_POWER_THROTTLING_STATE).cast(),
                        size,
                    );
                    let _ = CloseHandle(h);
                }
            }
        }
    }
}

#[cfg(not(target_os = "windows"))]
mod win_mem {
    use super::*;
    pub fn record_browser_pid(_win: &WebviewWindow) {}
    pub fn set_memory_low(_win: &WebviewWindow, _low: bool) {}
    pub fn suspend(_win: &WebviewWindow) {}
    pub fn resume(_win: &WebviewWindow) {}
    pub fn clear_temp_cache(_win: &WebviewWindow) {}
    pub fn trim_working_set_tree() {}
    pub fn set_eco_qos_tree(_enable: bool) {}
}

fn main() {
    tauri::Builder::default()
        .setup(|app| {
            let url = Url::parse(X_URL).expect("valid X URL");
            let builder = WebviewWindowBuilder::new(app, MAIN_LABEL, WebviewUrl::External(url))
                .title("X")
                .inner_size(1150.0, 820.0)
                .min_inner_size(420.0, 500.0)
                .resizable(true)
                .initialization_script(INIT_SCRIPT);

            #[cfg(target_os = "windows")]
            let builder = builder.additional_browser_args(WEBVIEW2_ARGS);

            let win = builder.build()?;
            win_mem::record_browser_pid(&win);

            let open_item = MenuItem::with_id(app, "open", "Abrir X", true, None::<&str>)?;
            let trim_item = MenuItem::with_id(app, "trim", "Limpar RAM", true, None::<&str>)?;
            let quit_item = MenuItem::with_id(app, "quit", "Sair", true, None::<&str>)?;
            let menu = Menu::with_items(app, &[&open_item, &trim_item, &quit_item])?;

            let mut tray_builder = TrayIconBuilder::new()
                .menu(&menu)
                .tooltip("X Lite")
                .on_menu_event(|app, ev| match ev.id.as_ref() {
                    "open" => show_main(app),
                    "trim" => free_ram(app),
                    "quit" => app.exit(0),
                    _ => {}
                })
                .on_tray_icon_event(|tray, ev| {
                    if let TrayIconEvent::Click {
                        button: MouseButton::Left,
                        button_state: MouseButtonState::Up,
                        ..
                    } = ev
                    {
                        let app = tray.app_handle();
                        if HIDDEN_TO_TRAY.load(Ordering::Acquire) {
                            show_main(app);
                        } else {
                            hide_to_tray(app);
                        }
                    }
                });

            if let Some(icon) = app.default_window_icon() {
                tray_builder = tray_builder.icon(icon.clone());
            }
            let _tray = tray_builder.build(app)?;

            Ok(())
        })
        .on_window_event(|window, event| match event {
            WindowEvent::CloseRequested { api, .. } => {
                api.prevent_close();
                hide_to_tray(window.app_handle());
            }
            WindowEvent::Focused(true) => {
                if let Some(win) = window.app_handle().get_webview_window(MAIN_LABEL) {
                    win_mem::set_memory_low(&win, false);
                    win_mem::set_eco_qos_tree(false);
                }
            }
            WindowEvent::Resized(_) => {
                if window.is_minimized().unwrap_or(false) {
                    if let Some(win) = window.app_handle().get_webview_window(MAIN_LABEL) {
                        win_mem::set_memory_low(&win, true);
                        win_mem::set_eco_qos_tree(true);
                        win_mem::trim_working_set_tree();
                    }
                } else if !HIDDEN_TO_TRAY.load(Ordering::Acquire) {
                    if let Some(win) = window.app_handle().get_webview_window(MAIN_LABEL) {
                        win_mem::set_memory_low(&win, false);
                        win_mem::set_eco_qos_tree(false);
                    }
                }
            }
            _ => {}
        })
        .run(tauri::generate_context!())
        .expect("error while running X Lite");
}
