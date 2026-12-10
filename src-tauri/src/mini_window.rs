use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use engine::{
    Category, DownloadItem, DownloadStatus, RequestHeaders, SegmentItem, infer_filename_from_url,
    resolve_routing_target, validate_http_url,
};
use serde::{Deserialize, Serialize};
use specta::Type;
use tauri::{
    AppHandle, Emitter, Listener, LogicalSize, Manager, PhysicalPosition, Position, Size,
    WebviewUrl, WebviewWindowBuilder,
};
use tracing::warn;

use crate::ipc::AppState;

pub const MINI_WINDOW_LABEL: &str = "mini";
const MINI_OPEN_DURATION_MS: u64 = 200;
const MINI_CLOSE_DURATION_MS: u64 = 150;
const MINI_RESIZE_DURATION_MS: u64 = 180;
const MINI_FIRST_PAINT_TIMEOUT_MS: u64 = 280;
const MINI_FRAME_INTERVAL_MS: u64 = 8;
const MINI_OPEN_SLIDE_LOGICAL_PX: f64 = 10.0;
const MINI_CLOSE_SLIDE_LOGICAL_PX: f64 = 8.0;

static MINI_ANIM_SEQ: AtomicU64 = AtomicU64::new(0);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MiniTransitionKind {
    Open,
    Close,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MiniTransitionFrame {
    pub alpha: u8,
    pub y: i32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MiniRect {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
}

fn begin_mini_animation(seq: &AtomicU64) -> u64 {
    seq.fetch_add(1, Ordering::AcqRel) + 1
}

fn is_mini_animation_current(seq: &AtomicU64, token: u64) -> bool {
    seq.load(Ordering::Acquire) == token
}

/// Returns whether the mini window should be omitted from the Windows taskbar.
/// Visible or minimized mini windows stay on the taskbar so clicking the DropDock
/// taskbar icon restores the mini window directly; hidden/dismissed windows do not.
pub const fn mini_skip_taskbar_for_visibility(visible: bool) -> bool {
    !visible
}

/// Returns whether closing the mini window should play the on-screen fade/glide exit.
/// Already-minimized windows sit off-screen (`-32000,-32000`) on Win32 and hide immediately.
pub const fn should_animate_mini_close(visible: bool, minimized: bool) -> bool {
    visible && !minimized
}

/// Evaluates DropDock's surface motion curve `cubic-bezier(0.22, 1.0, 0.36, 1.0)`.
pub fn ease_surface_cubic_bezier(progress: f64) -> f64 {
    let t = progress.clamp(0.0, 1.0);
    if t <= 0.0 {
        return 0.0;
    }
    if t >= 1.0 {
        return 1.0;
    }
    const P1X: f64 = 0.22;
    const P1Y: f64 = 1.0;
    const P2X: f64 = 0.36;
    const P2Y: f64 = 1.0;

    let sample_x = |u: f64| {
        let inv = 1.0 - u;
        3.0 * inv * inv * u * P1X + 3.0 * inv * u * u * P2X + u * u * u
    };
    let sample_dx = |u: f64| {
        let inv = 1.0 - u;
        3.0 * inv * inv * P1X
            + 6.0 * inv * u * (P2X - P1X)
            + 3.0 * u * u * (1.0 - P2X)
    };
    let sample_y = |u: f64| {
        let inv = 1.0 - u;
        3.0 * inv * inv * u * P1Y + 3.0 * inv * u * u * P2Y + u * u * u
    };

    let mut u = t;
    for _ in 0..8 {
        let err = sample_x(u) - t;
        let dx = sample_dx(u);
        if err.abs() < 1e-6 || dx.abs() < 1e-6 {
            break;
        }
        u = (u - err / dx).clamp(0.0, 1.0);
    }
    sample_y(u).clamp(0.0, 1.0)
}

pub fn compute_transition_frame(
    kind: MiniTransitionKind,
    progress: f64,
    anchor_y: i32,
    scale: f64,
) -> MiniTransitionFrame {
    let eased = ease_surface_cubic_bezier(progress);
    let safe_scale = scale.max(0.5);
    match kind {
        MiniTransitionKind::Open => {
            let alpha = (eased * 255.0).round().clamp(0.0, 255.0) as u8;
            let offset = ((1.0 - eased) * MINI_OPEN_SLIDE_LOGICAL_PX * safe_scale).round() as i32;
            MiniTransitionFrame {
                alpha,
                y: anchor_y + offset,
            }
        }
        MiniTransitionKind::Close => {
            let alpha = ((1.0 - eased) * 255.0).round().clamp(0.0, 255.0) as u8;
            let offset = (eased * MINI_CLOSE_SLIDE_LOGICAL_PX * safe_scale).round() as i32;
            MiniTransitionFrame {
                alpha,
                y: anchor_y + offset,
            }
        }
    }
}

pub fn interpolate_rect(from: MiniRect, to: MiniRect, progress: f64) -> MiniRect {
    let eased = ease_surface_cubic_bezier(progress);
    let lerp = |a: i32, b: i32| (f64::from(a) + (f64::from(b - a) * eased)).round() as i32;
    MiniRect {
        x: lerp(from.x, to.x),
        y: lerp(from.y, to.y),
        width: lerp(from.width, to.width).max(1),
        height: lerp(from.height, to.height).max(1),
    }
}

fn mini_dimensions_for_mode(mode: MiniWindowMode) -> (f64, f64) {
    match mode {
        MiniWindowMode::Detected => (468.0, 408.0),
        MiniWindowMode::Progress => (468.0, 512.0),
        MiniWindowMode::Completed => (448.0, 272.0),
    }
}

/// Active view mode presented inside the secondary floating mini window (`#/mini`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub enum MiniWindowMode {
    Detected,
    Progress,
    Completed,
}

/// Full state synchronized to the floating mini window across detection, active transfer, and completion.
#[derive(Debug, Clone, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct MiniWindowState {
    pub mode: MiniWindowMode,
    pub detected: Option<DetectedDownloadPayload>,
    pub download_id: Option<String>,
    pub download: Option<DownloadItem>,
    #[serde(default)]
    pub segments: Vec<SegmentItem>,
}

/// Metadata payload shown inside the on-demand Download Detected mini window (`#/mini`).
#[derive(Debug, Clone, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct DetectedDownloadPayload {
    pub url: String,
    pub filename: String,
    pub total_bytes: Option<u64>,
    pub resumable: bool,
    pub content_type: Option<String>,
    pub etag: Option<String>,
    pub header_sha256: Option<String>,
    pub category: Category,
    pub save_dir: String,
    pub matched_rule_id: Option<String>,
    pub matched_rule_name: Option<String>,
    pub probing: bool,
    pub source: String,
    pub detected_at: i64,
}

fn current_epoch_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| i64::try_from(d.as_millis()).unwrap_or(i64::MAX))
}

fn build_initial_payload(
    state: &AppState,
    url: String,
    filename_hint: Option<String>,
    mime_hint: Option<String>,
    size_hint: Option<u64>,
    source: String,
) -> Result<DetectedDownloadPayload, String> {
    let valid_url = validate_http_url(&url).map_err(|err| err.to_string())?;
    let inferred = infer_filename_from_url(&valid_url);
    let filename = filename_hint
        .as_deref()
        .and_then(|f| {
            std::path::Path::new(f)
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
        })
        .map(|s| s.trim().to_owned())
        .filter(|s| !s.is_empty())
        .unwrap_or(inferred);
    let settings = state.db.get_settings().map_err(|err| err.to_string())?;
    let libs = state.db.list_libraries().map_err(|err| err.to_string())?;
    let lib_root = libs
        .into_iter()
        .find(|lib| lib.id == settings.active_library_id)
        .map(|lib| PathBuf::from(lib.root_dir))
        .unwrap_or_else(|| state.default_downloads_dir.clone());
    let rules = state.db.list_rules().unwrap_or_default();
    let decision = resolve_routing_target(
        &rules,
        &lib_root,
        &valid_url,
        &filename,
        size_hint,
        mime_hint.as_deref(),
    );

    Ok(DetectedDownloadPayload {
        url: valid_url,
        filename,
        total_bytes: size_hint,
        resumable: false,
        content_type: mime_hint,
        etag: None,
        header_sha256: None,
        category: decision.category,
        save_dir: decision.target_dir,
        matched_rule_id: decision.matched_rule_id,
        matched_rule_name: decision.matched_rule_name,
        probing: true,
        source,
        detected_at: current_epoch_ms(),
    })
}

fn compute_centered_rect(app: &AppHandle, width: f64, height: f64) -> (MiniRect, f64) {
    if let Ok(Some(monitor)) = app.primary_monitor() {
        let scale = monitor.scale_factor();
        let work = monitor.work_area();
        let width_px = (width * scale).round() as i32;
        let height_px = (height * scale).round() as i32;
        let work_w = i32::try_from(work.size.width).unwrap_or(width_px);
        let work_h = i32::try_from(work.size.height).unwrap_or(height_px);
        let x = work.position.x + (work_w - width_px) / 2;
        let y = work.position.y + (work_h - height_px) / 2;
        (
            MiniRect {
                x,
                y,
                width: width_px,
                height: height_px,
            },
            scale,
        )
    } else {
        (
            MiniRect {
                x: 0,
                y: 0,
                width: width.round() as i32,
                height: height.round() as i32,
            },
            1.0,
        )
    }
}

fn position_center(app: &AppHandle, win: &tauri::WebviewWindow, width: f64, height: f64) {
    if app.primary_monitor().ok().flatten().is_some() {
        let (rect, _) = compute_centered_rect(app, width, height);
        let _ = win.set_position(Position::Physical(PhysicalPosition::new(rect.x, rect.y)));
    } else {
        let _ = win.center();
    }
}

#[cfg(windows)]
mod win32_anim {
    use std::ffi::c_void;

    use windows::Win32::Foundation::{COLORREF, HWND, RECT};
    use windows::Win32::UI::WindowsAndMessaging::{
        GWL_EXSTYLE, GetWindowLongW, GetWindowRect, IsWindow, LWA_ALPHA, SPI_GETCLIENTAREAANIMATION,
        SWP_NOACTIVATE, SWP_NOOWNERZORDER, SWP_NOSIZE, SWP_NOZORDER,
        SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS, SetLayeredWindowAttributes, SetWindowLongW,
        SetWindowPos, SystemParametersInfoW, WS_EX_LAYERED,
    };

    use super::MiniRect;

    pub fn raw_hwnd(win: &tauri::WebviewWindow) -> Option<isize> {
        win.hwnd().ok().map(|h| h.0 as isize)
    }

    pub fn animations_enabled() -> bool {
        let mut enabled: i32 = 1;
        let ok = unsafe {
            SystemParametersInfoW(
                SPI_GETCLIENTAREAANIMATION,
                0,
                Some((&mut enabled as *mut i32).cast::<c_void>()),
                SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
            )
            .is_ok()
        };
        !ok || enabled != 0
    }

    pub fn is_valid(raw: isize) -> bool {
        unsafe { IsWindow(Some(HWND(raw as *mut c_void))).as_bool() }
    }

    pub fn get_rect(raw: isize) -> Option<MiniRect> {
        let mut rect = RECT::default();
        let ok = unsafe { GetWindowRect(HWND(raw as *mut c_void), &mut rect).is_ok() };
        if ok {
            Some(MiniRect {
                x: rect.left,
                y: rect.top,
                width: (rect.right - rect.left).max(1),
                height: (rect.bottom - rect.top).max(1),
            })
        } else {
            None
        }
    }

    pub fn enable_layered_alpha(raw: isize, alpha: u8) -> bool {
        let hwnd = HWND(raw as *mut c_void);
        unsafe {
            if !IsWindow(Some(hwnd)).as_bool() {
                return false;
            }
            let ex = GetWindowLongW(hwnd, GWL_EXSTYLE);
            let layered_bit = WS_EX_LAYERED.0 as i32;
            if (ex & layered_bit) == 0 {
                SetWindowLongW(hwnd, GWL_EXSTYLE, ex | layered_bit);
            }
            SetLayeredWindowAttributes(hwnd, COLORREF(0), alpha, LWA_ALPHA).is_ok()
        }
    }

    pub fn set_alpha(raw: isize, alpha: u8) -> bool {
        let hwnd = HWND(raw as *mut c_void);
        unsafe {
            if !IsWindow(Some(hwnd)).as_bool() {
                return false;
            }
            SetLayeredWindowAttributes(hwnd, COLORREF(0), alpha, LWA_ALPHA).is_ok()
        }
    }

    pub fn clear_layered_style(raw: isize) {
        let hwnd = HWND(raw as *mut c_void);
        unsafe {
            if !IsWindow(Some(hwnd)).as_bool() {
                return;
            }
            let _ = SetLayeredWindowAttributes(hwnd, COLORREF(0), 255, LWA_ALPHA);
            let ex = GetWindowLongW(hwnd, GWL_EXSTYLE);
            let layered_bit = WS_EX_LAYERED.0 as i32;
            if (ex & layered_bit) != 0 {
                SetWindowLongW(hwnd, GWL_EXSTYLE, ex & !layered_bit);
            }
        }
    }

    pub fn move_window_no_activate(raw: isize, x: i32, y: i32) {
        let hwnd = HWND(raw as *mut c_void);
        unsafe {
            if !IsWindow(Some(hwnd)).as_bool() {
                return;
            }
            let _ = SetWindowPos(
                hwnd,
                None,
                x,
                y,
                0,
                0,
                SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_NOOWNERZORDER,
            );
        }
    }

    pub fn set_rect_no_activate(raw: isize, rect: MiniRect) {
        let hwnd = HWND(raw as *mut c_void);
        unsafe {
            if !IsWindow(Some(hwnd)).as_bool() {
                return;
            }
            let _ = SetWindowPos(
                hwnd,
                None,
                rect.x,
                rect.y,
                rect.width,
                rect.height,
                SWP_NOZORDER | SWP_NOACTIVATE | SWP_NOOWNERZORDER,
            );
        }
    }
}

fn spawn_open_animation(
    app: AppHandle,
    win: tauri::WebviewWindow,
    target_rect: MiniRect,
    scale: f64,
    focus: bool,
    wait_ready: Option<Arc<(Mutex<bool>, Condvar)>>,
) {
    let token = begin_mini_animation(&MINI_ANIM_SEQ);
    std::thread::spawn(move || {
        if let Some(ready_pair) = wait_ready {
            let (lock, cvar) = &*ready_pair;
            if let Ok(guard) = lock.lock()
                && !*guard
            {
                let _ = cvar.wait_timeout_while(
                    guard,
                    Duration::from_millis(MINI_FIRST_PAINT_TIMEOUT_MS),
                    |ready| !*ready,
                );
            }
        }

        if !is_mini_animation_current(&MINI_ANIM_SEQ, token) {
            return;
        }

        #[cfg(windows)]
        {
            if let Some(raw) = win32_anim::raw_hwnd(&win) {
                if !win32_anim::animations_enabled() {
                    win32_anim::clear_layered_style(raw);
                    let _ = win.unminimize();
                    win32_anim::move_window_no_activate(raw, target_rect.x, target_rect.y);
                    let _ = win.show();
                    let _ = win.set_skip_taskbar(mini_skip_taskbar_for_visibility(true));
                    if focus {
                        let _ = win.set_focus();
                    }
                    let _ = app.emit_to(MINI_WINDOW_LABEL, "dropdock://mini-lifecycle", "opening");
                    return;
                }

                let start_frame =
                    compute_transition_frame(MiniTransitionKind::Open, 0.0, target_rect.y, scale);
                let _ = win32_anim::enable_layered_alpha(raw, start_frame.alpha);
                let _ = win.unminimize();
                win32_anim::move_window_no_activate(raw, target_rect.x, start_frame.y);
                let _ = win.show();
                let _ = win.set_skip_taskbar(mini_skip_taskbar_for_visibility(true));
                if focus {
                    let _ = win.set_focus();
                }
                let _ = app.emit_to(MINI_WINDOW_LABEL, "dropdock://mini-lifecycle", "opening");

                let started = Instant::now();
                let duration = Duration::from_millis(MINI_OPEN_DURATION_MS);
                loop {
                    if !is_mini_animation_current(&MINI_ANIM_SEQ, token)
                        || !win32_anim::is_valid(raw)
                    {
                        return;
                    }
                    let elapsed = started.elapsed();
                    let progress =
                        (elapsed.as_secs_f64() / duration.as_secs_f64()).clamp(0.0, 1.0);
                    let frame = compute_transition_frame(
                        MiniTransitionKind::Open,
                        progress,
                        target_rect.y,
                        scale,
                    );
                    let _ = win32_anim::set_alpha(raw, frame.alpha);
                    win32_anim::move_window_no_activate(raw, target_rect.x, frame.y);
                    if progress >= 1.0 {
                        break;
                    }
                    std::thread::sleep(Duration::from_millis(MINI_FRAME_INTERVAL_MS));
                }

                if is_mini_animation_current(&MINI_ANIM_SEQ, token) && win32_anim::is_valid(raw) {
                    win32_anim::move_window_no_activate(raw, target_rect.x, target_rect.y);
                    win32_anim::clear_layered_style(raw);
                }
                return;
            }
        }

        let _ = win.unminimize();
        let _ = win.show();
        let _ = win.set_skip_taskbar(mini_skip_taskbar_for_visibility(true));
        if focus {
            let _ = win.set_focus();
        }
        let _ = app.emit_to(MINI_WINDOW_LABEL, "dropdock://mini-lifecycle", "opening");
    });
}

fn spawn_resize_animation(
    app: AppHandle,
    win: tauri::WebviewWindow,
    target_rect: MiniRect,
    width: f64,
    height: f64,
    focus: bool,
) {
    let token = begin_mini_animation(&MINI_ANIM_SEQ);
    std::thread::spawn(move || {
        #[cfg(windows)]
        {
            if let Some(raw) = win32_anim::raw_hwnd(&win) {
                win32_anim::clear_layered_style(raw);
                if win32_anim::animations_enabled()
                    && let Some(from_rect) = win32_anim::get_rect(raw)
                    && from_rect != target_rect
                {
                    let started = Instant::now();
                    let duration = Duration::from_millis(MINI_RESIZE_DURATION_MS);
                    loop {
                        if !is_mini_animation_current(&MINI_ANIM_SEQ, token)
                            || !win32_anim::is_valid(raw)
                        {
                            return;
                        }
                        let progress = (started.elapsed().as_secs_f64() / duration.as_secs_f64())
                            .clamp(0.0, 1.0);
                        let step = interpolate_rect(from_rect, target_rect, progress);
                        win32_anim::set_rect_no_activate(raw, step);
                        if progress >= 1.0 {
                            break;
                        }
                        std::thread::sleep(Duration::from_millis(MINI_FRAME_INTERVAL_MS));
                    }
                }
            }
        }

        if !is_mini_animation_current(&MINI_ANIM_SEQ, token) {
            return;
        }
        let _ = win.set_size(Size::Logical(LogicalSize::new(width, height)));
        position_center(&app, &win, width, height);
        let _ = win.unminimize();
        let _ = win.show();
        let _ = win.set_skip_taskbar(mini_skip_taskbar_for_visibility(true));
        if focus {
            let _ = win.set_focus();
        }
    });
}

/// Smoothly fades and glides the floating mini window out, then hides it for instant flash-free reuse.
pub fn hide_mini_window_smooth(app: &AppHandle) -> Result<(), String> {
    let state = app.state::<AppState>();
    if let Ok(mut pending) = state.pending_detected.lock() {
        *pending = None;
    }
    if let Ok(mut mini) = state.mini_state.lock() {
        *mini = None;
    }

    let Some(win) = app.get_webview_window(MINI_WINDOW_LABEL) else {
        return Ok(());
    };

    let _ = app.emit_to(MINI_WINDOW_LABEL, "dropdock://mini-lifecycle", "closing");
    let is_visible = win.is_visible().unwrap_or(false);
    let is_minimized = win.is_minimized().unwrap_or(false);
    if !is_visible {
        let _ = win.set_skip_taskbar(mini_skip_taskbar_for_visibility(false));
        return Ok(());
    }

    let token = begin_mini_animation(&MINI_ANIM_SEQ);
    if !should_animate_mini_close(is_visible, is_minimized) {
        let _ = win.hide();
        let _ = win.set_skip_taskbar(mini_skip_taskbar_for_visibility(false));
        return Ok(());
    }

    let scale = app
        .primary_monitor()
        .ok()
        .flatten()
        .map_or(1.0, |m| m.scale_factor());

    std::thread::spawn(move || {
        #[cfg(windows)]
        {
            if let Some(raw) = win32_anim::raw_hwnd(&win)
                && win32_anim::animations_enabled()
                && let Some(start_rect) = win32_anim::get_rect(raw)
            {
                let _ = win32_anim::enable_layered_alpha(raw, 255);
                let started = Instant::now();
                let duration = Duration::from_millis(MINI_CLOSE_DURATION_MS);
                loop {
                    if !is_mini_animation_current(&MINI_ANIM_SEQ, token)
                        || !win32_anim::is_valid(raw)
                    {
                        return;
                    }
                    let progress =
                        (started.elapsed().as_secs_f64() / duration.as_secs_f64()).clamp(0.0, 1.0);
                    let frame = compute_transition_frame(
                        MiniTransitionKind::Close,
                        progress,
                        start_rect.y,
                        scale,
                    );
                    let _ = win32_anim::set_alpha(raw, frame.alpha);
                    win32_anim::move_window_no_activate(raw, start_rect.x, frame.y);
                    if progress >= 1.0 {
                        break;
                    }
                    std::thread::sleep(Duration::from_millis(MINI_FRAME_INTERVAL_MS));
                }

                if is_mini_animation_current(&MINI_ANIM_SEQ, token) && win32_anim::is_valid(raw) {
                    let _ = win.hide();
                    let _ = win.set_skip_taskbar(mini_skip_taskbar_for_visibility(false));
                    win32_anim::move_window_no_activate(raw, start_rect.x, start_rect.y);
                    win32_anim::clear_layered_style(raw);
                }
                return;
            }
        }

        if is_mini_animation_current(&MINI_ANIM_SEQ, token) {
            let _ = win.hide();
            let _ = win.set_skip_taskbar(mini_skip_taskbar_for_visibility(false));
        }
    });

    Ok(())
}

fn ensure_and_show_mini_window(
    app: &AppHandle,
    title: &str,
    mode: MiniWindowMode,
    focus: bool,
) -> Result<(), String> {
    let (width, height) = mini_dimensions_for_mode(mode);
    let (target_rect, scale) = compute_centered_rect(app, width, height);

    if let Some(existing) = app.get_webview_window(MINI_WINDOW_LABEL) {
        let _ = existing.set_title(title);
        let was_visible =
            existing.is_visible().unwrap_or(false) && !existing.is_minimized().unwrap_or(false);
        if was_visible {
            spawn_resize_animation(app.clone(), existing, target_rect, width, height, focus);
        } else {
            let _ = existing.set_size(Size::Logical(LogicalSize::new(width, height)));
            position_center(app, &existing, width, height);
            spawn_open_animation(app.clone(), existing, target_rect, scale, focus, None);
        }
        return Ok(());
    }

    let ready_pair = Arc::new((Mutex::new(false), Condvar::new()));
    let ready_signal = Arc::clone(&ready_pair);
    app.once("dropdock://mini-ready", move |_| {
        let (lock, cvar) = &*ready_signal;
        if let Ok(mut ready) = lock.lock() {
            *ready = true;
            cvar.notify_all();
        }
    });

    let win = WebviewWindowBuilder::new(
        app,
        MINI_WINDOW_LABEL,
        WebviewUrl::App("index.html#/mini".into()),
    )
    .title(title)
    .inner_size(width, height)
    .center()
    .decorations(false)
    .resizable(false)
    .minimizable(true)
    .always_on_top(true)
    .skip_taskbar(false)
    .visible(false)
    .build()
    .map_err(|err| format!("failed to spawn mini window: {err}"))?;
    position_center(app, &win, width, height);
    spawn_open_animation(
        app.clone(),
        win,
        target_rect,
        scale,
        focus,
        Some(ready_pair),
    );
    Ok(())
}

fn publish_mini_state(app: &AppHandle, next: &MiniWindowState) {
    let state = app.state::<AppState>();
    if let Some(ref download_id) = next.download_id
        && let Ok(mut last_id) = state.last_mini_download_id.lock()
    {
        *last_id = Some(download_id.clone());
    }
    if let Ok(mut guard) = state.mini_state.lock() {
        *guard = Some(next.clone());
    }
    if app.get_webview_window(MINI_WINDOW_LABEL).is_some() {
        let _ = app.emit_to(MINI_WINDOW_LABEL, "dropdock://mini-state", next);
    }
}

/// Selects the best download to display when the mini window is reopened from the system tray.
pub fn resolve_tray_mini_target<'a>(
    downloads: &'a [DownloadItem],
    last_mini_download_id: Option<&str>,
) -> Option<&'a DownloadItem> {
    if let Some(last_id) = last_mini_download_id
        && let Some(item) = downloads
            .iter()
            .find(|d| d.id == last_id && d.status == DownloadStatus::Downloading)
    {
        return Some(item);
    }
    if let Some(active) = downloads
        .iter()
        .find(|d| d.status == DownloadStatus::Downloading)
    {
        return Some(active);
    }
    if let Some(last_id) = last_mini_download_id
        && let Some(item) = downloads.iter().find(|d| d.id == last_id)
    {
        return Some(item);
    }
    downloads.first()
}

/// Restores the mini window (or opens it with the active / most recent download) when double-clicking the tray icon.
pub fn restore_or_open_mini_window(app: &AppHandle) -> Result<(), String> {
    if let Some(existing) = app.get_webview_window(MINI_WINDOW_LABEL)
        && existing.is_visible().unwrap_or(false)
    {
        if existing.is_minimized().unwrap_or(false) {
            let scale = app
                .primary_monitor()
                .ok()
                .flatten()
                .map_or(1.0, |m| m.scale_factor());
            let (width, height) = mini_dimensions_for_mode(
                app.state::<AppState>()
                    .mini_state
                    .lock()
                    .ok()
                    .and_then(|g| g.as_ref().map(|s| s.mode))
                    .unwrap_or(MiniWindowMode::Progress),
            );
            let (rect, _) = compute_centered_rect(app, width, height);
            spawn_open_animation(app.clone(), existing, rect, scale, true, None);
        } else {
            let _ = existing.set_focus();
        }
        return Ok(());
    }

    let state = app.state::<AppState>();
    if let Ok(pending) = state.pending_detected.lock()
        && let Some(detected) = pending.clone()
    {
        let next_state = MiniWindowState {
            mode: MiniWindowMode::Detected,
            detected: Some(detected.clone()),
            download_id: None,
            download: None,
            segments: Vec::new(),
        };
        drop(pending);
        ensure_and_show_mini_window(
            app,
            "DropDock — File Detected",
            MiniWindowMode::Detected,
            true,
        )?;
        publish_mini_state(app, &next_state);
        return Ok(());
    }

    let active_library_id = state
        .db
        .get_settings()
        .map(|s| s.active_library_id)
        .unwrap_or_else(|_| "default".to_owned());
    let downloads = state
        .db
        .list_downloads(Some(&active_library_id), None, None)
        .unwrap_or_default();
    let last_mini_id = state
        .last_mini_download_id
        .lock()
        .ok()
        .and_then(|g| g.clone());

    if let Some(target) = resolve_tray_mini_target(&downloads, last_mini_id.as_deref()) {
        if target.status == DownloadStatus::Completed {
            open_mini_window_for_completion(app, target.clone());
            return Ok(());
        }
        return open_mini_window_for_download(app, target.id.clone());
    }

    let empty_state = MiniWindowState {
        mode: MiniWindowMode::Progress,
        detected: None,
        download_id: None,
        download: None,
        segments: Vec::new(),
    };
    ensure_and_show_mini_window(app, "DropDock — Mini", MiniWindowMode::Progress, true)?;
    publish_mini_state(app, &empty_state);
    Ok(())
}

/// Opens or refreshes the mini window showing live download progress once a transfer begins.
pub fn open_mini_window_for_download(app: &AppHandle, download_id: String) -> Result<(), String> {
    let state = app.state::<AppState>();
    let item = state.db.get_download(&download_id).ok().flatten();
    let segments = state.db.list_segments(&download_id).unwrap_or_default();
    let next_state = MiniWindowState {
        mode: MiniWindowMode::Progress,
        detected: None,
        download_id: Some(download_id),
        download: item,
        segments,
    };
    ensure_and_show_mini_window(
        app,
        "DropDock — Downloading",
        MiniWindowMode::Progress,
        false,
    )?;
    publish_mini_state(app, &next_state);
    Ok(())
}

/// Opens or refreshes the mini window showing the completion dialog once a download finishes.
pub fn open_mini_window_for_completion(app: &AppHandle, item: DownloadItem) {
    let state = app.state::<AppState>();
    let segments = state.db.list_segments(&item.id).unwrap_or_default();
    let next_state = MiniWindowState {
        mode: MiniWindowMode::Completed,
        detected: None,
        download_id: Some(item.id.clone()),
        download: Some(item),
        segments,
    };
    if let Err(err) = ensure_and_show_mini_window(
        app,
        "DropDock — Download Complete",
        MiniWindowMode::Completed,
        true,
    ) {
        warn!(error = %err, "Failed to open completion mini window");
        return;
    }
    publish_mini_state(app, &next_state);
}

/// Pushes an updated snapshot of the currently tracked download to the open mini window if in progress mode.
pub fn sync_mini_window_progress(app: &AppHandle, downloads: &[DownloadItem]) {
    let Some(win) = app.get_webview_window(MINI_WINDOW_LABEL) else {
        return;
    };
    if !win.is_visible().unwrap_or(false) {
        return;
    }
    let state = app.state::<AppState>();
    let updated_state = {
        let Ok(mut guard) = state.mini_state.lock() else {
            return;
        };
        let Some(ref mut current) = *guard else {
            return;
        };
        if current.mode != MiniWindowMode::Progress {
            return;
        }
        let Some(ref target_id) = current.download_id else {
            return;
        };
        let Some(found) = downloads.iter().find(|d| &d.id == target_id) else {
            return;
        };
        current.download = Some(found.clone());
        current.segments = state.db.list_segments(target_id).unwrap_or_default();
        current.clone()
    };
    let _ = app.emit_to(MINI_WINDOW_LABEL, "dropdock://mini-state", &updated_state);
}

/// Immediately opens (or refreshes) the on-demand secondary Mini Window (`#/mini`) centered
/// in the primary work area and asynchronously enriches it via HTTP probe.
pub fn open_mini_window_for_url(app: &AppHandle, url: String, source: &str) -> Result<(), String> {
    open_mini_window_for_url_with_hint(app, url, None, None, None, source)
}

/// Opens the detected mini window with optional browser-supplied filename, MIME, and byte size hints.
pub fn open_mini_window_for_url_with_hint(
    app: &AppHandle,
    url: String,
    filename_hint: Option<String>,
    mime_hint: Option<String>,
    size_hint: Option<u64>,
    source: &str,
) -> Result<(), String> {
    let state = app.state::<AppState>();
    let preferred_name = filename_hint
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned);
    let initial = build_initial_payload(
        &state,
        url,
        preferred_name.clone(),
        mime_hint,
        size_hint,
        source.to_owned(),
    )?;
    let probe_url = initial.url.clone();
    let detected_at = initial.detected_at;

    {
        if let Ok(mut pending) = state.pending_detected.lock() {
            *pending = Some(initial.clone());
        }
    }

    ensure_and_show_mini_window(
        app,
        "DropDock — File Detected",
        MiniWindowMode::Detected,
        true,
    )?;
    let initial_mini = MiniWindowState {
        mode: MiniWindowMode::Detected,
        detected: Some(initial.clone()),
        download_id: None,
        download: None,
        segments: Vec::new(),
    };
    publish_mini_state(app, &initial_mini);
    if app.get_webview_window(MINI_WINDOW_LABEL).is_some() {
        let _ = app.emit_to(MINI_WINDOW_LABEL, "dropdock://detected-download", &initial);
    }

    // Asynchronously probe HTTP metadata so window appears < 500ms while metadata resolves live
    let app_handle = app.clone();
    tauri::async_runtime::spawn(async move {
        let state = app_handle.state::<AppState>();
        let probe_res = state
            .manager
            .probe_url(&probe_url, RequestHeaders::default())
            .await;

        let mut updated = match probe_res {
            Ok(meta) => {
                let effective_filename = preferred_name
                    .as_deref()
                    .filter(|hint| {
                        meta.filename == "download.bin"
                            || meta.filename.eq_ignore_ascii_case("videoplayback")
                            || !hint.is_empty()
                    })
                    .map(str::to_owned)
                    .unwrap_or_else(|| meta.filename.clone());
                let effective_total = meta.total_bytes.or(initial.total_bytes);
                let effective_mime = meta
                    .content_type
                    .clone()
                    .or_else(|| initial.content_type.clone());
                let settings = state.db.get_settings().ok();
                let libs = state.db.list_libraries().unwrap_or_default();
                let lib_root = settings
                    .and_then(|s| libs.into_iter().find(|l| l.id == s.active_library_id))
                    .map(|l| PathBuf::from(l.root_dir))
                    .unwrap_or_else(|| state.default_downloads_dir.clone());
                let rules = state.db.list_rules().unwrap_or_default();
                let decision = resolve_routing_target(
                    &rules,
                    &lib_root,
                    &meta.final_url,
                    &effective_filename,
                    effective_total,
                    effective_mime.as_deref(),
                );
                DetectedDownloadPayload {
                    url: meta.final_url,
                    filename: effective_filename,
                    total_bytes: effective_total,
                    resumable: meta.resumable,
                    content_type: effective_mime,
                    etag: meta.etag,
                    header_sha256: meta.header_sha256,
                    category: decision.category,
                    save_dir: decision.target_dir,
                    matched_rule_id: decision.matched_rule_id,
                    matched_rule_name: decision.matched_rule_name,
                    probing: false,
                    source: initial.source.clone(),
                    detected_at,
                }
            }
            Err(err) => {
                warn!(error = %err, url = %probe_url, "Mini window background probe fell back to URL filename");
                let mut fallback = initial;
                fallback.probing = false;
                fallback
            }
        };

        // Preserve newer detection if user copied another URL before probe finished
        let mut should_emit = true;
        if let Ok(mut pending) = state.pending_detected.lock() {
            if pending
                .as_ref()
                .is_some_and(|cur| cur.detected_at > detected_at)
            {
                should_emit = false;
            } else {
                updated.detected_at = detected_at;
                *pending = Some(updated.clone());
            }
        }

        if should_emit && app_handle.get_webview_window(MINI_WINDOW_LABEL).is_some() {
            let next_mini = MiniWindowState {
                mode: MiniWindowMode::Detected,
                detected: Some(updated.clone()),
                download_id: None,
                download: None,
                segments: Vec::new(),
            };
            publish_mini_state(&app_handle, &next_mini);
            let _ = app_handle.emit_to(MINI_WINDOW_LABEL, "dropdock://detected-download", &updated);
        }
    });

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use engine::IntegrityStatus;

    fn sample_download(id: &str, status: DownloadStatus) -> DownloadItem {
        DownloadItem {
            id: id.to_owned(),
            library_id: "default".to_owned(),
            url: "https://example.com/archive.zip".to_owned(),
            final_url: None,
            filename: format!("{id}.zip"),
            save_path: format!("C:\\Downloads\\{id}.zip"),
            temp_path: None,
            category: Category::Compressed,
            status,
            total_bytes: Some(1024),
            downloaded_bytes: 512,
            speed_bytes_per_sec: 100,
            resumable: true,
            etag: None,
            last_modified: None,
            mime_type: None,
            referrer: None,
            user_agent: None,
            headers_json: "{}".to_owned(),
            expected_sha256: None,
            verified_hash: None,
            integrity_status: IntegrityStatus::None,
            error_message: None,
            priority: 0,
            max_connections: 32,
            scheduled_for: None,
            completed_at: None,
            created_at: 0,
            updated_at: 0,
            source_kind: engine::TransferSourceKind::Http,
            torrent_info_hash: None,
            torrent_files_json: None,
        }
    }

    #[test]
    fn tray_mini_target_prefers_active_then_last_tracked_then_latest() {
        let downloads = vec![
            sample_download("dl-recent", DownloadStatus::Completed),
            sample_download("dl-active", DownloadStatus::Downloading),
            sample_download("dl-last", DownloadStatus::Paused),
        ];
        // Active downloading item wins over non-active last_id
        assert_eq!(
            resolve_tray_mini_target(&downloads, Some("dl-last")).map(|d| d.id.as_str()),
            Some("dl-active")
        );
        // When no download is active, the previously tracked mini download is restored
        let idle_downloads = vec![
            sample_download("dl-recent", DownloadStatus::Completed),
            sample_download("dl-last", DownloadStatus::Completed),
        ];
        assert_eq!(
            resolve_tray_mini_target(&idle_downloads, Some("dl-last")).map(|d| d.id.as_str()),
            Some("dl-last")
        );
        assert_eq!(
            resolve_tray_mini_target(&idle_downloads, None).map(|d| d.id.as_str()),
            Some("dl-recent")
        );
    }

    #[test]
    fn surface_easing_is_monotonic_and_clamped() {
        assert_eq!(ease_surface_cubic_bezier(-0.5), 0.0);
        assert_eq!(ease_surface_cubic_bezier(0.0), 0.0);
        assert_eq!(ease_surface_cubic_bezier(1.0), 1.0);
        assert_eq!(ease_surface_cubic_bezier(1.5), 1.0);

        let mut prev = 0.0;
        for step in 1..=20 {
            let t = f64::from(step) / 20.0;
            let val = ease_surface_cubic_bezier(t);
            assert!(val >= prev, "easing must be monotonic at t={t}");
            prev = val;
        }
        // cubic-bezier(0.22, 1, 0.36, 1) eases out rapidly in the first half
        assert!(ease_surface_cubic_bezier(0.5) > 0.85);
    }

    #[test]
    fn open_and_close_transition_frames_glide_and_fade_smoothly() {
        let open_start = compute_transition_frame(MiniTransitionKind::Open, 0.0, 200, 1.5);
        let open_mid = compute_transition_frame(MiniTransitionKind::Open, 0.5, 200, 1.5);
        let open_end = compute_transition_frame(MiniTransitionKind::Open, 1.0, 200, 1.5);

        assert_eq!(open_start.alpha, 0);
        assert_eq!(open_start.y, 215);
        assert!(open_mid.alpha > 200 && open_mid.alpha < 255);
        assert!(open_mid.y >= 200 && open_mid.y < 215);
        assert_eq!(open_end.alpha, 255);
        assert_eq!(open_end.y, 200);

        let close_start = compute_transition_frame(MiniTransitionKind::Close, 0.0, 200, 1.0);
        let close_end = compute_transition_frame(MiniTransitionKind::Close, 1.0, 200, 1.0);
        assert_eq!(close_start.alpha, 255);
        assert_eq!(close_start.y, 200);
        assert_eq!(close_end.alpha, 0);
        assert_eq!(close_end.y, 208);
    }

    #[test]
    fn resize_interpolation_and_animation_cancellation_work() {
        let from = MiniRect {
            x: 100,
            y: 200,
            width: 468,
            height: 408,
        };
        let to = MiniRect {
            x: 110,
            y: 268,
            width: 448,
            height: 272,
        };
        assert_eq!(interpolate_rect(from, to, 0.0), from);
        assert_eq!(interpolate_rect(from, to, 1.0), to);
        let mid = interpolate_rect(from, to, 0.5);
        assert!(mid.x > from.x && mid.x <= to.x);
        assert!(mid.height < from.height && mid.height >= to.height);

        let seq = AtomicU64::new(0);
        let tok1 = begin_mini_animation(&seq);
        assert!(is_mini_animation_current(&seq, tok1));
        let tok2 = begin_mini_animation(&seq);
        assert!(!is_mini_animation_current(&seq, tok1));
        assert!(is_mini_animation_current(&seq, tok2));
    }

    #[test]
    fn mini_window_remains_on_taskbar_when_visible_or_minimized_and_skips_when_hidden() {
        assert!(!mini_skip_taskbar_for_visibility(true));
        assert!(mini_skip_taskbar_for_visibility(false));
        assert!(should_animate_mini_close(true, false));
        assert!(!should_animate_mini_close(true, true));
        assert!(!should_animate_mini_close(false, false));
    }
}
