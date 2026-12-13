use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Condvar, LazyLock, Mutex};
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
const MINI_CLOSE_DURATION_MS: u64 = 145;
const MINI_RESIZE_DURATION_MS: u64 = 170;
const MINI_FIRST_PAINT_TIMEOUT_MS: u64 = 220;
const MINI_FRAME_INTERVAL_MS: u64 = 12;

static MINI_GATE: LazyLock<MiniLifecycleGate> = LazyLock::new(MiniLifecycleGate::new);
static MINI_DESIRED: LazyLock<Mutex<MiniDesiredPresentation>> =
    LazyLock::new(|| Mutex::new(MiniDesiredPresentation::default()));

/// Outside left-clicks and focus changes never auto-close the mini window
/// in any mode (Detected, Progress, or Completed).
pub const fn should_auto_close_mini_on_blur(_mode: MiniWindowMode) -> bool {
    false
}

/// Returns whether automatic Mini Window popups (progress/completion) should be
/// suppressed because the user is actively viewing or fullscreen in DropDock's main window.
pub const fn should_suppress_mini_popup_for_main_window(
    main_visible: bool,
    main_minimized: bool,
    main_focused: bool,
    main_fullscreen: bool,
    mini_already_visible: bool,
) -> bool {
    if mini_already_visible {
        return false;
    }
    main_visible && !main_minimized && (main_focused || main_fullscreen)
}

pub fn should_suppress_mini_popup(app: &AppHandle) -> bool {
    let Some(main_win) = app.get_webview_window("main") else {
        return false;
    };
    let main_visible = main_win.is_visible().unwrap_or(false);
    let main_minimized = main_win.is_minimized().unwrap_or(false);
    let main_focused = main_win.is_focused().unwrap_or(false);
    let main_fullscreen = main_win.is_fullscreen().unwrap_or(false);
    let mini_already_visible = app
        .get_webview_window(MINI_WINDOW_LABEL)
        .is_some_and(|mini| {
            mini.is_visible().unwrap_or(false) && !mini.is_minimized().unwrap_or(false)
        });
    should_suppress_mini_popup_for_main_window(
        main_visible,
        main_minimized,
        main_focused,
        main_fullscreen,
        mini_already_visible,
    )
}

/// Coordinates open/close/resize epochs so rapid calls never cancel a show into invisibility
/// and a stale close timer can never hide a newly reopened mini window.
#[derive(Debug)]
pub struct MiniLifecycleGate {
    epoch: AtomicU64,
    should_be_visible: AtomicBool,
}

impl MiniLifecycleGate {
    pub const fn new() -> Self {
        Self {
            epoch: AtomicU64::new(0),
            should_be_visible: AtomicBool::new(false),
        }
    }

    pub fn begin_open(&self) -> u64 {
        self.should_be_visible.store(true, Ordering::Release);
        self.epoch.fetch_add(1, Ordering::AcqRel) + 1
    }

    pub fn begin_close(&self) -> u64 {
        self.should_be_visible.store(false, Ordering::Release);
        self.epoch.fetch_add(1, Ordering::AcqRel) + 1
    }

    pub fn current_epoch(&self) -> u64 {
        self.epoch.load(Ordering::Acquire)
    }

    pub fn should_commit_show(&self) -> bool {
        self.should_be_visible.load(Ordering::Acquire)
    }

    pub fn should_commit_hide(&self, close_epoch: u64) -> bool {
        !self.should_be_visible.load(Ordering::Acquire)
            && self.epoch.load(Ordering::Acquire) == close_epoch
    }
}

#[derive(Debug, Clone)]
struct MiniDesiredPresentation {
    title: String,
    mode: MiniWindowMode,
    focus: bool,
}

impl Default for MiniDesiredPresentation {
    fn default() -> Self {
        Self {
            title: "DropDock — Mini".to_owned(),
            mode: MiniWindowMode::Detected,
            focus: true,
        }
    }
}

fn update_desired_presentation(title: &str, mode: MiniWindowMode, focus: bool) {
    if let Ok(mut guard) = MINI_DESIRED.lock() {
        guard.title = title.to_owned();
        guard.mode = mode;
        guard.focus = focus;
    }
}

fn read_desired_presentation() -> MiniDesiredPresentation {
    MINI_DESIRED
        .lock()
        .map(|g| g.clone())
        .unwrap_or_default()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MiniRect {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
}

/// Returns whether the mini window should be omitted from the Windows taskbar.
/// Visible or minimized mini windows stay on the taskbar so clicking the DropDock
/// taskbar icon restores the mini window directly; hidden/dismissed windows do not.
pub const fn mini_skip_taskbar_for_visibility(visible: bool) -> bool {
    !visible
}

/// Returns whether an existing mini window should be treated as present so a
/// taskbar / tray restore unminimizes the live window instead of reopening a
/// fresh (possibly empty) mode.
pub const fn is_mini_window_present(visible: bool, minimized: bool) -> bool {
    visible || minimized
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
        // Measured natural Detected content height is ~366 CSS px (footer bottom)
        // at 468 px width; 384 px leaves a small bottom inset (~12 px padding +
        // ~6 px safety) instead of the previous ~59 px blank area.
        MiniWindowMode::Detected => (468.0, 384.0),
        MiniWindowMode::Progress => (468.0, 564.0),
        MiniWindowMode::Completed => (448.0, 264.0),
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

fn present_mini_window_on_main_thread(app: &AppHandle) {
    if !MINI_GATE.should_commit_show() {
        return;
    }
    let Some(win) = app.get_webview_window(MINI_WINDOW_LABEL) else {
        return;
    };
    let desired = read_desired_presentation();
    let (width, height) = mini_dimensions_for_mode(desired.mode);

    let _ = win.set_title(&desired.title);
    // Always unminimize BEFORE sizing/positioning so Win32 never ignores geometry on an iconic HWND.
    if win.is_minimized().unwrap_or(false) {
        let _ = win.unminimize();
    }
    let _ = win.set_size(Size::Logical(LogicalSize::new(width, height)));
    position_center(app, &win, width, height);
    let _ = win.set_always_on_top(true);
    let _ = win.set_skip_taskbar(mini_skip_taskbar_for_visibility(true));
    let _ = win.show();
    if desired.focus {
        let _ = win.set_focus();
    }
    let _ = app.emit_to(MINI_WINDOW_LABEL, "dropdock://mini-lifecycle", "opening");
}

fn spawn_wait_ready_and_show(
    app: AppHandle,
    wait_ready: Arc<(Mutex<bool>, Condvar)>,
) {
    std::thread::spawn(move || {
        let (lock, cvar) = &*wait_ready;
        if let Ok(guard) = lock.lock()
            && !*guard
        {
            let _ = cvar.wait_timeout_while(
                guard,
                Duration::from_millis(MINI_FIRST_PAINT_TIMEOUT_MS),
                |ready| !*ready,
            );
        }

        if !MINI_GATE.should_commit_show() {
            return;
        }
        let app_for_main = app.clone();
        let _ = app.run_on_main_thread(move || {
            present_mini_window_on_main_thread(&app_for_main);
        });
    });
}

fn spawn_resize_animation(
    app: AppHandle,
    win: tauri::WebviewWindow,
    target_rect: MiniRect,
    epoch: u64,
) {
    let from_rect = win
        .outer_position()
        .ok()
        .zip(win.outer_size().ok())
        .map(|(pos, sz)| MiniRect {
            x: pos.x,
            y: pos.y,
            width: i32::try_from(sz.width).unwrap_or(target_rect.width).max(1),
            height: i32::try_from(sz.height).unwrap_or(target_rect.height).max(1),
        });

    let Some(from_rect) = from_rect.filter(|r| *r != target_rect) else {
        let app_for_main = app.clone();
        let _ = app.run_on_main_thread(move || {
            present_mini_window_on_main_thread(&app_for_main);
        });
        return;
    };

    let app_for_open = app.clone();
    let _ = app.run_on_main_thread(move || {
        if !MINI_GATE.should_commit_show() {
            return;
        }
        if let Some(w) = app_for_open.get_webview_window(MINI_WINDOW_LABEL) {
            let desired = read_desired_presentation();
            let _ = w.set_title(&desired.title);
            let _ = w.set_always_on_top(true);
            let _ = w.set_skip_taskbar(mini_skip_taskbar_for_visibility(true));
            let _ = w.show();
            if desired.focus {
                let _ = w.set_focus();
            }
        }
        let _ = app_for_open.emit_to(MINI_WINDOW_LABEL, "dropdock://mini-lifecycle", "opening");
    });

    std::thread::spawn(move || {
        let started = Instant::now();
        let duration = Duration::from_millis(MINI_RESIZE_DURATION_MS);
        loop {
            if !MINI_GATE.should_commit_show() || MINI_GATE.current_epoch() != epoch {
                return;
            }
            let progress =
                (started.elapsed().as_secs_f64() / duration.as_secs_f64()).clamp(0.0, 1.0);
            let step = interpolate_rect(from_rect, target_rect, progress);
            let app_step = app.clone();
            let _ = app.run_on_main_thread(move || {
                if !MINI_GATE.should_commit_show() || MINI_GATE.current_epoch() != epoch {
                    return;
                }
                if let Some(w) = app_step.get_webview_window(MINI_WINDOW_LABEL) {
                    let _ = w.set_position(Position::Physical(PhysicalPosition::new(
                        step.x, step.y,
                    )));
                    let _ = w.set_size(Size::Physical(tauri::PhysicalSize::new(
                        u32::try_from(step.width).unwrap_or(468),
                        u32::try_from(step.height).unwrap_or(424),
                    )));
                }
            });
            if progress >= 1.0 {
                break;
            }
            std::thread::sleep(Duration::from_millis(MINI_FRAME_INTERVAL_MS));
        }

        if MINI_GATE.should_commit_show() && MINI_GATE.current_epoch() == epoch {
            let app_final = app.clone();
            let _ = app.run_on_main_thread(move || {
                present_mini_window_on_main_thread(&app_final);
            });
        }
    });
}

/// Smoothly fades out the floating mini window via CSS compositor and hides it on the main thread.
pub fn hide_mini_window_smooth(app: &AppHandle) -> Result<(), String> {
    let state = app.state::<AppState>();
    if let Ok(mut pending) = state.pending_detected.lock() {
        *pending = None;
    }
    if let Ok(mut hdrs) = state.pending_detected_headers.lock() {
        *hdrs = None;
    }
    if let Ok(mut mini) = state.mini_state.lock() {
        *mini = None;
    }

    let close_epoch = MINI_GATE.begin_close();
    let Some(win) = app.get_webview_window(MINI_WINDOW_LABEL) else {
        return Ok(());
    };

    let _ = app.emit_to(MINI_WINDOW_LABEL, "dropdock://mini-lifecycle", "closing");
    let is_visible = win.is_visible().unwrap_or(false);
    let is_minimized = win.is_minimized().unwrap_or(false);
    if !should_animate_mini_close(is_visible, is_minimized) {
        let app_for_main = app.clone();
        let _ = app.run_on_main_thread(move || {
            if MINI_GATE.should_commit_hide(close_epoch)
                && let Some(w) = app_for_main.get_webview_window(MINI_WINDOW_LABEL)
            {
                let _ = w.hide();
                let _ = w.set_skip_taskbar(mini_skip_taskbar_for_visibility(false));
            }
        });
        return Ok(());
    }

    let app_clone = app.clone();
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(MINI_CLOSE_DURATION_MS));
        if !MINI_GATE.should_commit_hide(close_epoch) {
            return;
        }
        let app_for_main = app_clone.clone();
        let _ = app_clone.run_on_main_thread(move || {
            if MINI_GATE.should_commit_hide(close_epoch)
                && let Some(w) = app_for_main.get_webview_window(MINI_WINDOW_LABEL)
            {
                let _ = w.hide();
                let _ = w.set_skip_taskbar(mini_skip_taskbar_for_visibility(false));
            }
        });
    });

    Ok(())
}

fn ensure_and_show_mini_window(
    app: &AppHandle,
    title: &str,
    mode: MiniWindowMode,
    focus: bool,
) -> Result<(), String> {
    let epoch = MINI_GATE.begin_open();
    update_desired_presentation(title, mode, focus);

    let (width, height) = mini_dimensions_for_mode(mode);
    let (target_rect, _) = compute_centered_rect(app, width, height);

    if let Some(existing) = app.get_webview_window(MINI_WINDOW_LABEL) {
        let was_visible =
            existing.is_visible().unwrap_or(false) && !existing.is_minimized().unwrap_or(false);
        if was_visible {
            spawn_resize_animation(app.clone(), existing, target_rect, epoch);
        } else {
            let app_for_main = app.clone();
            let _ = app.run_on_main_thread(move || {
                present_mini_window_on_main_thread(&app_for_main);
            });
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
    spawn_wait_ready_and_show(app.clone(), ready_pair);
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

const fn is_active_transfer(status: DownloadStatus) -> bool {
    matches!(
        status,
        DownloadStatus::Downloading
            | DownloadStatus::Probing
            | DownloadStatus::Finalizing
            | DownloadStatus::Verifying
            | DownloadStatus::Queued
    )
}

/// Selects the best download to display when the mini window is reopened from the system tray.
pub fn resolve_tray_mini_target<'a>(
    downloads: &'a [DownloadItem],
    last_mini_download_id: Option<&str>,
) -> Option<&'a DownloadItem> {
    if let Some(last_id) = last_mini_download_id
        && let Some(item) = downloads
            .iter()
            .find(|d| d.id == last_id && is_active_transfer(d.status))
    {
        return Some(item);
    }
    if let Some(active) = downloads
        .iter()
        .find(|d| d.status == DownloadStatus::Downloading)
    {
        return Some(active);
    }
    if let Some(active) = downloads.iter().find(|d| is_active_transfer(d.status)) {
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
        && is_mini_window_present(
            existing.is_visible().unwrap_or(false),
            existing.is_minimized().unwrap_or(false),
        )
    {
        let _open_epoch = MINI_GATE.begin_open();
        let current_mode = app
            .state::<AppState>()
            .mini_state
            .lock()
            .ok()
            .and_then(|g| g.as_ref().map(|s| s.mode))
            .unwrap_or(MiniWindowMode::Progress);
        let current_title = existing
            .title()
            .unwrap_or_else(|_| "DropDock — Mini".to_owned());
        update_desired_presentation(&current_title, current_mode, true);
        let app_for_main = app.clone();
        let _ = app.run_on_main_thread(move || {
            present_mini_window_on_main_thread(&app_for_main);
        });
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
            open_mini_window_for_completion_with_policy(app, target.clone(), false);
            return Ok(());
        }
        return open_mini_window_for_download_with_policy(app, target.id.clone(), false);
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

fn open_mini_window_for_download_with_policy(
    app: &AppHandle,
    download_id: String,
    respect_main_suppression: bool,
) -> Result<(), String> {
    if respect_main_suppression && should_suppress_mini_popup(app) {
        return Ok(());
    }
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
    publish_mini_state(app, &next_state);
    ensure_and_show_mini_window(
        app,
        "DropDock — Downloading",
        MiniWindowMode::Progress,
        true,
    )?;
    publish_mini_state(app, &next_state);
    Ok(())
}

/// Opens or refreshes the mini window showing live download progress once a transfer begins,
/// unless the user is already working inside the main DropDock window.
pub fn open_mini_window_for_download(app: &AppHandle, download_id: String) -> Result<(), String> {
    open_mini_window_for_download_with_policy(app, download_id, true)
}

fn open_mini_window_for_completion_with_policy(
    app: &AppHandle,
    item: DownloadItem,
    respect_main_suppression: bool,
) {
    if respect_main_suppression && should_suppress_mini_popup(app) {
        return;
    }
    let state = app.state::<AppState>();
    let segments = state.db.list_segments(&item.id).unwrap_or_default();
    let next_state = MiniWindowState {
        mode: MiniWindowMode::Completed,
        detected: None,
        download_id: Some(item.id.clone()),
        download: Some(item),
        segments,
    };
    publish_mini_state(app, &next_state);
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

/// Opens or refreshes the mini window showing the completion dialog once a download finishes,
/// unless the user is already inside the main DropDock window.
pub fn open_mini_window_for_completion(app: &AppHandle, item: DownloadItem) {
    open_mini_window_for_completion_with_policy(app, item, true);
}

/// Updates the cached download item inside mini window state immediately after user edits (e.g. category/folder).
pub fn update_tracked_download_if_open(app: &AppHandle, updated: &DownloadItem) {
    let state = app.state::<AppState>();
    let next_snapshot = {
        let Ok(mut guard) = state.mini_state.lock() else {
            return;
        };
        let Some(ref mut current) = *guard else {
            return;
        };
        if current.download_id.as_deref() != Some(updated.id.as_str()) {
            return;
        }
        current.download = Some(updated.clone());
        current.clone()
    };
    if app.get_webview_window(MINI_WINDOW_LABEL).is_some() {
        let _ = app.emit_to(MINI_WINDOW_LABEL, "dropdock://mini-state", &next_snapshot);
    }
}

/// Pushes an updated snapshot of the currently tracked download to the open mini window if in progress mode.
pub fn sync_mini_window_progress(app: &AppHandle, downloads: &[DownloadItem]) {
    let Some(win) = app.get_webview_window(MINI_WINDOW_LABEL) else {
        return;
    };
    if !win.is_visible().unwrap_or(false) && !MINI_GATE.should_commit_show() {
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
    if let Ok(mut hdrs) = app.state::<AppState>().pending_detected_headers.lock() {
        *hdrs = None;
    }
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

    let initial_mini = MiniWindowState {
        mode: MiniWindowMode::Detected,
        detected: Some(initial.clone()),
        download_id: None,
        download: None,
        segments: Vec::new(),
    };
    publish_mini_state(app, &initial_mini);
    ensure_and_show_mini_window(
        app,
        "DropDock — File Detected",
        MiniWindowMode::Detected,
        true,
    )?;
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
    }

    #[test]
    fn mini_window_remains_on_taskbar_when_visible_or_minimized_and_skips_when_hidden() {
        assert!(!mini_skip_taskbar_for_visibility(true));
        assert!(mini_skip_taskbar_for_visibility(false));
        assert!(should_animate_mini_close(true, false));
        assert!(!should_animate_mini_close(true, true));
        assert!(!should_animate_mini_close(false, false));
    }

    #[test]
    fn lifecycle_gate_never_drops_show_on_rapid_open_and_cancels_stale_hide() {
        let gate = MiniLifecycleGate::new();

        // 1. Opening sets should_be_visible=true; rapid second open bumps epoch without cancelling first show!
        let open1 = gate.begin_open();
        assert!(gate.should_commit_show());
        let open2 = gate.begin_open();
        assert!(open2 > open1);
        assert!(gate.should_commit_show());

        // 2. Closing sets should_be_visible=false and creates a close epoch
        let close1 = gate.begin_close();
        assert!(!gate.should_commit_show());
        assert!(gate.should_commit_hide(close1));

        // 3. Re-opening during the close transition immediately invalidates the pending hide!
        let _open3 = gate.begin_open();
        assert!(gate.should_commit_show());
        assert!(!gate.should_commit_hide(close1));

        // 4. Starting a fresh close after open3 succeeds when matching its own epoch
        let close2 = gate.begin_close();
        assert!(gate.should_commit_hide(close2));
    }

    #[test]
    fn blur_never_auto_closes_mini_window_in_any_mode() {
        for mode in [
            MiniWindowMode::Detected,
            MiniWindowMode::Progress,
            MiniWindowMode::Completed,
        ] {
            assert!(!should_auto_close_mini_on_blur(mode));
        }
    }

    #[test]
    fn is_mini_window_present_includes_minimized() {
        assert!(is_mini_window_present(true, false));
        assert!(is_mini_window_present(false, true));
        assert!(!is_mini_window_present(false, false));
    }

    #[test]
    fn detected_and_completed_heights_fit_tightly() {
        let (dw, dh) = mini_dimensions_for_mode(MiniWindowMode::Detected);
        assert_eq!(dw, 468.0);
        assert!(dh < 424.0, "Detected height should shrink below 424px, got {dh}");
        assert!(dh >= 366.0, "Detected height must still fit natural content floor, got {dh}");

        let (cw, ch) = mini_dimensions_for_mode(MiniWindowMode::Completed);
        assert_eq!(cw, 448.0);
        assert!(ch < 288.0, "Completed height should shrink below 288px, got {ch}");
        assert!(ch >= 260.0, "Completed height must fit duration line cleanly, got {ch}");
    }

    #[test]
    fn suppress_mini_popup_when_user_is_active_or_fullscreen_in_main_window() {
        // User actively focused in DropDock main window -> suppress popup
        assert!(should_suppress_mini_popup_for_main_window(true, false, true, false, false));
        // User in fullscreen DropDock -> suppress popup
        assert!(should_suppress_mini_popup_for_main_window(true, false, false, true, false));
        // Main window closed/hidden to tray -> allow popup
        assert!(!should_suppress_mini_popup_for_main_window(false, false, false, false, false));
        // Main window minimized to taskbar -> allow popup
        assert!(!should_suppress_mini_popup_for_main_window(true, true, false, false, false));
        // Main window unfocused behind browser -> allow popup
        assert!(!should_suppress_mini_popup_for_main_window(true, false, false, false, false));
        // Mini window already open (e.g. Detected -> Progress transition) -> allow transition
        assert!(!should_suppress_mini_popup_for_main_window(true, false, false, true, true));
    }

    #[test]
    fn tray_target_prefers_queued_scheduled_download_over_stale_completed() {
        let downloads = vec![
            sample_download("dl-old", DownloadStatus::Completed),
            sample_download("dl-queue", DownloadStatus::Queued),
        ];
        let picked = resolve_tray_mini_target(&downloads, Some("dl-old")).unwrap();
        assert_eq!(picked.id, "dl-queue");
    }
}
