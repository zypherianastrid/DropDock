use tauri::AppHandle;

#[cfg(windows)]
pub fn spawn_clipboard_listener(app: AppHandle) {
    use std::sync::{Mutex, OnceLock};
    use std::time::{Duration, Instant};

    use engine::{extract_downloadable_urls, looks_like_direct_file_url};
    use tauri::Manager;
    use tracing::{debug, warn};
    use windows::Win32::Foundation::{HANDLE, HGLOBAL, HWND, LPARAM, LRESULT, WPARAM};
    use windows::Win32::System::DataExchange::{
        AddClipboardFormatListener, CloseClipboard, GetClipboardData, OpenClipboard,
        RemoveClipboardFormatListener,
    };
    use std::sync::atomic::Ordering;
    use windows::Win32::System::Memory::{GlobalLock, GlobalSize, GlobalUnlock};
    use windows::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, DefWindowProcW, DispatchMessageW, GetMessageW, HWND_MESSAGE, MSG,
        RegisterClassW, TranslateMessage, WINDOW_EX_STYLE, WM_CLIPBOARDUPDATE, WNDCLASSW,
        WS_OVERLAPPED,
    };
    use windows::core::w;

    use crate::ipc::AppState;
    use crate::mini_window::open_mini_window_for_url;

    const CF_UNICODETEXT_ID: u32 = 13;

    struct ListenerContext {
        app: AppHandle,
        last_seen: Option<(String, Instant)>,
    }

    static LISTENER_CTX: OnceLock<Mutex<ListenerContext>> = OnceLock::new();
    let _ = LISTENER_CTX.set(Mutex::new(ListenerContext {
        app,
        last_seen: None,
    }));

    struct ClipboardGuard;
    impl Drop for ClipboardGuard {
        fn drop(&mut self) {
            unsafe {
                let _ = CloseClipboard();
            }
        }
    }

    fn read_clipboard_unicode_text() -> Option<String> {
        unsafe {
            if OpenClipboard(None).is_err() {
                return None;
            }
            let _guard = ClipboardGuard;
            let Ok(handle): Result<HANDLE, _> = GetClipboardData(CF_UNICODETEXT_ID) else {
                return None;
            };
            if handle.is_invalid() || handle.0.is_null() {
                return None;
            }
            struct GlobalLockGuard(HGLOBAL);
            impl Drop for GlobalLockGuard {
                fn drop(&mut self) {
                    unsafe {
                        let _ = GlobalUnlock(self.0);
                    }
                }
            }
            let hglobal = HGLOBAL(handle.0);
            let byte_size = GlobalSize(hglobal);
            let max_u16 = (byte_size / 2).min(16 * 1024);
            if max_u16 == 0 {
                return None;
            }
            let ptr = GlobalLock(hglobal) as *const u16;
            if ptr.is_null() {
                return None;
            }
            let _lock_guard = GlobalLockGuard(hglobal);
            let mut len = 0usize;
            while len < max_u16 && *ptr.add(len) != 0 {
                len += 1;
            }
            let slice = std::slice::from_raw_parts(ptr, len);
            Some(String::from_utf16_lossy(slice))
        }
    }

    unsafe extern "system" fn wnd_proc(
        hwnd: HWND,
        msg: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> LRESULT {
        if msg == WM_CLIPBOARDUPDATE
            && let Some(ctx_mutex) = LISTENER_CTX.get()
            && let Some(text) = read_clipboard_unicode_text()
        {
            let urls = extract_downloadable_urls(&text);
            if let Some(first_url) = urls.into_iter().find(|u| looks_like_direct_file_url(u))
                && let Ok(mut ctx) = ctx_mutex.lock()
            {
                let recently_seen = ctx.last_seen.as_ref().is_some_and(|(prev, at)| {
                    prev == &first_url && at.elapsed() < Duration::from_secs(10)
                });
                if !recently_seen {
                    let monitoring_enabled = ctx
                        .app
                        .state::<AppState>()
                        .clipboard_monitoring
                        .load(Ordering::Relaxed);
                    if monitoring_enabled {
                        ctx.last_seen = Some((first_url.clone(), Instant::now()));
                        let app_clone = ctx.app.clone();
                        debug!(url = %first_url, "Detected downloadable URL via WM_CLIPBOARDUPDATE");
                        app_clone.state::<AppState>().runtime_handle().spawn(async move {
                            if let Err(err) =
                                open_mini_window_for_url(&app_clone, first_url, "clipboard")
                            {
                                warn!(error = %err, "Failed opening mini window from clipboard event");
                            }
                        });
                    }
                }
            }
        }
        unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
    }

    if let Err(err) = std::thread::Builder::new()
        .name("dropdock-clipboard".to_owned())
        .spawn(move || unsafe {
            let class_name = w!("DropDockClipboardListener");
            let wc = WNDCLASSW {
                lpfnWndProc: Some(wnd_proc),
                lpszClassName: class_name,
                ..Default::default()
            };
            let _ = RegisterClassW(&wc);

            let Ok(hwnd) = CreateWindowExW(
                WINDOW_EX_STYLE(0),
                class_name,
                w!("DropDockClipboard"),
                WS_OVERLAPPED,
                0,
                0,
                0,
                0,
                Some(HWND_MESSAGE),
                None,
                None,
                None,
            ) else {
                warn!("Could not create message-only clipboard window");
                return;
            };

            if AddClipboardFormatListener(hwnd).is_err() {
                warn!("AddClipboardFormatListener failed");
                return;
            }

            let mut msg = MSG::default();
            while GetMessageW(&mut msg, None, 0, 0).as_bool() {
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }

            let _ = RemoveClipboardFormatListener(hwnd);
        })
    {
        warn!(error = %err, "Failed spawning clipboard monitor thread");
    }
}

#[cfg(not(windows))]
pub fn spawn_clipboard_listener(_app: AppHandle) {}
