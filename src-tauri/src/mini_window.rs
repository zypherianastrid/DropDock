use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Condvar, LazyLock, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use engine::{
    Category, DownloadItem, DownloadStatus, SegmentItem, infer_filename_from_url,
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
static MINI_RESIZE_EPOCH: AtomicU64 = AtomicU64::new(0);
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
    measured_height: Option<(MiniWindowMode, f64)>,
}

impl Default for MiniDesiredPresentation {
    fn default() -> Self {
        Self {
            title: "DropDock — Mini".to_owned(),
            mode: MiniWindowMode::Detected,
            focus: true,
            measured_height: None,
        }
    }
}

fn update_desired_presentation(title: &str, mode: MiniWindowMode, focus: bool) {
    if let Ok(mut guard) = MINI_DESIRED.lock() {
        if guard.mode != mode {
            guard.measured_height = None;
        }
        guard.title = title.to_owned();
        guard.mode = mode;
        guard.focus = focus;
    }
}

fn store_measured_height_for_mode(mode: MiniWindowMode, height: f64) {
    if let Ok(mut guard) = MINI_DESIRED.lock() {
        guard.mode = mode;
        guard.measured_height = Some((mode, height));
    }
}

fn effective_height_with_measured(
    default_height: f64,
    mode: MiniWindowMode,
    measured: Option<(MiniWindowMode, f64)>,
) -> f64 {
    match measured {
        Some((m, h)) if m == mode && h.is_finite() && h >= 180.0 => h.clamp(180.0, 720.0).ceil(),
        _ => default_height,
    }
}

fn resolve_mini_mode_from_state(
    desired_mode: MiniWindowMode,
    mini_state: Option<&MiniWindowState>,
) -> MiniWindowMode {
    let Some(state) = mini_state else {
        return desired_mode;
    };
    if state.mode == MiniWindowMode::Progress
        && state
            .download
            .as_ref()
            .is_some_and(|d| d.status == DownloadStatus::Completed)
    {
        return MiniWindowMode::Completed;
    }
    state.mode
}

fn resolve_active_mini_mode(app: &AppHandle, desired_mode: MiniWindowMode) -> MiniWindowMode {
    let state = app.state::<AppState>();
    let guard = state.mini_state.lock().ok();
    resolve_mini_mode_from_state(desired_mode, guard.as_deref().and_then(Option::as_ref))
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

/// Computes the logical `(width, height)` for `MiniWindowMode::Progress` from active segment count
/// and error-banner visibility so the mini window fits tightly without blank footer space.
pub fn mini_progress_height_for_state(segment_count: usize, has_error: bool) -> f64 {
    let visible_rows = segment_count.clamp(1, 6) as f64;
    let base = 416.0 + visible_rows * 26.0;
    if has_error { base + 36.0 } else { base }
}

fn mini_dimensions_for_mode(mode: MiniWindowMode) -> (f64, f64) {
    match mode {
        // Measured natural Detected content height is ~366 CSS px (footer bottom)
        // at 468 px width; 384 px leaves a small bottom inset (~12 px padding +
        // ~6 px safety) instead of the previous ~59 px blank area.
        MiniWindowMode::Detected => (468.0, 384.0),
        MiniWindowMode::Progress => (468.0, mini_progress_height_for_state(1, false)),
        MiniWindowMode::Completed => (448.0, 264.0),
    }
}

fn mini_dimensions_for_app_state(app: &AppHandle, mode: MiniWindowMode) -> (f64, f64) {
    if mode != MiniWindowMode::Progress {
        return mini_dimensions_for_mode(mode);
    }
    let state = app.state::<AppState>();
    let (seg_count, has_error) = state
        .mini_state
        .lock()
        .ok()
        .and_then(|g| {
            g.as_ref().map(|s| {
                let err = s
                    .download
                    .as_ref()
                    .is_some_and(|d| {
                        d.status == DownloadStatus::Failed
                            && d.error_message.as_ref().is_some_and(|m| !m.trim().is_empty())
                    });
                (s.segments.len(), err)
            })
        })
        .unwrap_or((1, false));
    (468.0, mini_progress_height_for_state(seg_count, has_error))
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

/// Selectable video/audio quality option with probed size metadata for video-page detections.
#[derive(Debug, Clone, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct DetectedQualityOption {
    pub id: String,
    pub label: String,
    pub size_bytes: Option<u64>,
    pub is_audio: bool,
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
    #[serde(default)]
    pub is_video_page: bool,
    #[serde(default)]
    pub quality_options: Vec<DetectedQualityOption>,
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

    let is_video_page = engine::is_video_page_url(&valid_url, Some(&source));
    Ok(DetectedDownloadPayload {
        url: valid_url,
        filename,
        total_bytes: size_hint,
        resumable: is_video_page,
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
        is_video_page,
        quality_options: Vec::new(),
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

fn present_mini_window_on_main_thread(app: &AppHandle, emit_opening: bool) {
    if !MINI_GATE.should_commit_show() {
        return;
    }
    let Some(win) = app.get_webview_window(MINI_WINDOW_LABEL) else {
        return;
    };
    let desired = read_desired_presentation();
    let effective_mode = resolve_active_mini_mode(app, desired.mode);
    let (width, default_height) = mini_dimensions_for_app_state(app, effective_mode);
    let height = effective_height_with_measured(
        default_height,
        effective_mode,
        desired.measured_height,
    );

    let _ = win.set_title(&desired.title);
    // Always unminimize BEFORE sizing/positioning so Win32 never ignores geometry on an iconic HWND.
    if win.is_minimized().unwrap_or(false) {
        let _ = win.unminimize();
    }
    let _ = win.set_size(Size::Logical(LogicalSize::new(width, height)));
    position_center(app, &win, width, height);
    let _ = win.set_always_on_top(false);
    let _ = win.set_skip_taskbar(mini_skip_taskbar_for_visibility(true));
    let _ = win.show();
    if desired.focus {
        let _ = win.set_focus();
    }
    if emit_opening {
        let _ = app.emit_to(MINI_WINDOW_LABEL, "dropdock://mini-lifecycle", "opening");
    }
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
            present_mini_window_on_main_thread(&app_for_main, true);
        });
    });
}

fn spawn_resize_animation(
    app: AppHandle,
    win: tauri::WebviewWindow,
    target_rect: MiniRect,
    epoch: u64,
    resize_epoch: u64,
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
            present_mini_window_on_main_thread(&app_for_main, true);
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
            let _ = w.set_always_on_top(false);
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
            if !MINI_GATE.should_commit_show()
                || MINI_GATE.current_epoch() != epoch
                || MINI_RESIZE_EPOCH.load(Ordering::Acquire) != resize_epoch
            {
                return;
            }
            let progress =
                (started.elapsed().as_secs_f64() / duration.as_secs_f64()).clamp(0.0, 1.0);
            let step = interpolate_rect(from_rect, target_rect, progress);
            let app_step = app.clone();
            let _ = app.run_on_main_thread(move || {
                if !MINI_GATE.should_commit_show()
                    || MINI_GATE.current_epoch() != epoch
                    || MINI_RESIZE_EPOCH.load(Ordering::Acquire) != resize_epoch
                {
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

        if MINI_GATE.should_commit_show()
            && MINI_GATE.current_epoch() == epoch
            && MINI_RESIZE_EPOCH.load(Ordering::Acquire) == resize_epoch
        {
            let app_final = app.clone();
            let _ = app.run_on_main_thread(move || {
                if MINI_RESIZE_EPOCH.load(Ordering::Acquire) == resize_epoch {
                    present_mini_window_on_main_thread(&app_final, false);
                }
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
    let resize_epoch = MINI_RESIZE_EPOCH.fetch_add(1, Ordering::AcqRel) + 1;
    update_desired_presentation(title, mode, focus);
    let desired = read_desired_presentation();

    let (width, default_height) = mini_dimensions_for_app_state(app, mode);
    let height = effective_height_with_measured(default_height, mode, desired.measured_height);
    let (target_rect, _) = compute_centered_rect(app, width, height);

    if let Some(existing) = app.get_webview_window(MINI_WINDOW_LABEL) {
        let was_visible =
            existing.is_visible().unwrap_or(false) && !existing.is_minimized().unwrap_or(false);
        if was_visible {
            spawn_resize_animation(app.clone(), existing, target_rect, epoch, resize_epoch);
        } else {
            let app_for_main = app.clone();
            let _ = app.run_on_main_thread(move || {
                present_mini_window_on_main_thread(&app_for_main, true);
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
    .always_on_top(false)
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
            present_mini_window_on_main_thread(&app_for_main, true);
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

/// Resizes the floating mini window to match its rendered DOM content height (zero bottom whitespace).
pub fn resize_mini_window_to_content_height(app: &AppHandle, height: f64) {
    if !height.is_finite() || height <= 0.0 {
        return;
    }
    if !MINI_GATE.should_commit_show() {
        return;
    }
    let Some(win) = app.get_webview_window(MINI_WINDOW_LABEL) else {
        return;
    };
    if win.is_minimized().unwrap_or(false) {
        return;
    }
    let desired = read_desired_presentation();
    let effective_mode = resolve_active_mini_mode(app, desired.mode);
    let (width, _) = mini_dimensions_for_mode(effective_mode);
    let target_h = height.clamp(180.0, 720.0).ceil();
    store_measured_height_for_mode(effective_mode, target_h);

    // Cancel any in-flight mode resize animation without disturbing open/close gate state.
    let my_resize_epoch = MINI_RESIZE_EPOCH.fetch_add(1, Ordering::AcqRel) + 1;
    let win_clone = win.clone();
    let _ = app.run_on_main_thread(move || {
        if !MINI_GATE.should_commit_show()
            || MINI_RESIZE_EPOCH.load(Ordering::Acquire) != my_resize_epoch
        {
            return;
        }
        if win_clone.is_minimized().unwrap_or(false) {
            return;
        }
        // Check live size on the main thread (never stale IPC-thread inner_size) so queued
        // resizes or completed animations can never skip the final content-fitted height.
        if let Ok(scale) = win_clone.scale_factor()
            && let Ok(sz) = win_clone.inner_size()
        {
            let cur_logical_w = (sz.width as f64) / scale.max(0.5);
            let cur_logical_h = (sz.height as f64) / scale.max(0.5);
            if (cur_logical_w - width).abs() <= 1.5 && (cur_logical_h - target_h).abs() <= 1.5 {
                return;
            }
        }
        let _ = win_clone.set_size(Size::Logical(LogicalSize::new(width, target_h)));
    });
}

fn build_quality_options(media_meta: &engine::MediaProbeResult) -> Vec<DetectedQualityOption> {
    let best_audio_bytes = media_meta
        .formats
        .iter()
        .filter(|f| !f.has_video && f.has_audio)
        .filter_map(|f| f.filesize_bytes)
        .max();

    let size_for_cap = |cap_height: Option<u32>| -> Option<u64> {
        let best_vid = media_meta
            .formats
            .iter()
            .filter(|f| f.has_video && cap_height.is_none_or(|cap| f.height.is_some_and(|h| h <= cap)))
            .max_by_key(|f| {
                (
                    f.height.unwrap_or(0),
                    u8::from(f.ext.eq_ignore_ascii_case("mp4")),
                    f.filesize_bytes.unwrap_or(0),
                )
            })?;
        if best_vid.has_audio {
            best_vid.filesize_bytes
        } else {
            best_vid
                .filesize_bytes
                .map(|v| v.saturating_add(best_audio_bytes.unwrap_or(0)))
        }
    };

    let mut out = vec![DetectedQualityOption {
        id: "best".to_owned(),
        label: "Best Video (Auto MP4)".to_owned(),
        size_bytes: size_for_cap(None),
        is_audio: false,
    }];

    for (id, cap, label) in [
        ("1080", 1080_u32, "1080p Full HD (MP4)"),
        ("720", 720_u32, "720p HD (MP4)"),
        ("480", 480_u32, "480p SD (MP4)"),
        ("360", 360_u32, "360p (MP4)"),
    ] {
        if media_meta
            .formats
            .iter()
            .any(|f| f.has_video && f.height.is_some_and(|h| h <= cap))
        {
            out.push(DetectedQualityOption {
                id: id.to_owned(),
                label: label.to_owned(),
                size_bytes: size_for_cap(Some(cap)),
                is_audio: false,
            });
        }
    }

    out.push(DetectedQualityOption {
        id: "mp3".to_owned(),
        label: "Audio Only (MP3)".to_owned(),
        size_bytes: best_audio_bytes,
        is_audio: true,
    });
    out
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
    let is_video_page = engine::is_video_page_url(&url, Some(source));
    let raw_hint = filename_hint
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned);
    let preferred_name = if is_video_page {
        Some(engine::normalize_video_filename_hint(raw_hint.as_deref()))
    } else {
        raw_hint
    };
    let effective_mime_hint = if is_video_page {
        Some("video/mp4".to_owned())
    } else {
        mime_hint
    };
    let initial = build_initial_payload(
        &state,
        url,
        preferred_name.clone(),
        effective_mime_hint,
        size_hint,
        source.to_owned(),
    )?;
    let probe_url = initial.url.clone();
    let detected_at = initial.detected_at;
    let captured_headers = state
        .pending_detected_headers
        .lock()
        .ok()
        .and_then(|guard| guard.as_ref().filter(|h| h.url == probe_url).cloned());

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

    // Asynchronously probe metadata so window appears < 500ms while metadata resolves live
    let app_handle = app.clone();
    let is_video_source = engine::is_video_page_url(&probe_url, Some(source));
    tauri::async_runtime::spawn(async move {
        let state = app_handle.state::<AppState>();
        if is_video_source {
            let updated = match engine::probe_media_url(&probe_url, None).await {
                Ok(media_meta) => {
                    let vid_name = engine::normalize_video_filename_hint(Some(&media_meta.title));
                    let quality_options = build_quality_options(&media_meta);
                    let est_bytes = quality_options
                        .first()
                        .and_then(|q| q.size_bytes)
                        .or_else(|| {
                            media_meta
                                .formats
                                .iter()
                                .filter_map(|f| f.filesize_bytes)
                                .max()
                        })
                        .or(initial.total_bytes);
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
                        &probe_url,
                        &vid_name,
                        est_bytes,
                        Some("video/mp4"),
                    );
                    DetectedDownloadPayload {
                        url: probe_url,
                        filename: vid_name,
                        total_bytes: est_bytes,
                        resumable: true,
                        content_type: Some("video/mp4".to_owned()),
                        etag: None,
                        header_sha256: None,
                        category: decision.category,
                        save_dir: decision.target_dir,
                        matched_rule_id: decision.matched_rule_id,
                        matched_rule_name: decision.matched_rule_name,
                        probing: false,
                        source: initial.source.clone(),
                        detected_at,
                        is_video_page: true,
                        quality_options,
                    }
                }
                Err(err) => {
                    warn!(error = %err, url = %probe_url, "Mini window media probe fell back to page title");
                    let mut fallback = initial;
                    fallback.probing = false;
                    fallback
                }
            };
            let mut should_emit = true;
            if let Ok(mut pending) = state.pending_detected.lock() {
                if pending.as_ref().is_some_and(|cur| cur.detected_at > detected_at) {
                    should_emit = false;
                } else {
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
            return;
        }
        let req_headers = captured_headers
            .as_ref()
            .map(|h| h.to_request_headers(&probe_url))
            .unwrap_or_default();
        let probe_res = state.manager.probe_url(&probe_url, req_headers).await;

        let mut updated = match probe_res {
            Ok(meta) => {
                let (
                    effective_url,
                    effective_filename,
                    effective_total,
                    effective_resumable,
                    effective_mime,
                    has_webpage_warning,
                ) = apply_probe_result_to_payload(
                    &initial,
                    &probe_url,
                    preferred_name.as_deref(),
                    &meta,
                );
                if has_webpage_warning {
                    warn!(
                        url = %probe_url,
                        final_url = %meta.final_url,
                        mime = ?meta.content_type,
                        bytes = ?meta.total_bytes,
                        "Mini window probe detected unexpected webpage redirect; preserving original URL and hints"
                    );
                } else if effective_url != probe_url
                    && let Ok(mut hdrs_guard) = state.pending_detected_headers.lock()
                    && let Some(ref mut hdrs) = *hdrs_guard
                    && hdrs.url == probe_url
                {
                    hdrs.resolved_url = Some(effective_url.clone());
                }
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
                    &effective_url,
                    &effective_filename,
                    effective_total,
                    effective_mime.as_deref(),
                );
                DetectedDownloadPayload {
                    url: effective_url,
                    filename: effective_filename,
                    total_bytes: effective_total,
                    resumable: effective_resumable,
                    content_type: effective_mime,
                    etag: if has_webpage_warning {
                        None
                    } else {
                        meta.etag
                    },
                    header_sha256: if has_webpage_warning {
                        None
                    } else {
                        meta.header_sha256
                    },
                    category: decision.category,
                    save_dir: decision.target_dir,
                    matched_rule_id: decision.matched_rule_id,
                    matched_rule_name: decision.matched_rule_name,
                    probing: false,
                    source: initial.source.clone(),
                    detected_at,
                    is_video_page: false,
                    quality_options: Vec::new(),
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

fn apply_probe_result_to_payload(
    initial: &DetectedDownloadPayload,
    probe_url: &str,
    preferred_name: Option<&str>,
    meta: &engine::ProbeMetadata,
) -> (String, String, Option<u64>, bool, Option<String>, bool) {
    let effective_filename = preferred_name
        .filter(|hint| {
            meta.filename == "download.bin"
                || meta.filename.eq_ignore_ascii_case("videoplayback")
                || !hint.is_empty()
        })
        .map(str::to_owned)
        .unwrap_or_else(|| meta.filename.clone());

    let extreme_size_drop = initial.total_bytes.is_some_and(|hint| hint >= 1024 * 1024)
        && meta
            .total_bytes
            .is_some_and(|probed| probed > 0 && probed < 64 * 1024 && probed * 100 < initial.total_bytes.unwrap_or(0))
        && (meta.final_url != probe_url
            || meta
                .content_type
                .as_deref()
                .is_none_or(|ct| {
                    let lower = ct.to_ascii_lowercase();
                    lower.starts_with("text/") || lower.contains("json") || lower.contains("html")
                }));
    let webpage_warning =
        extreme_size_drop || engine::probe_has_webpage_warning(probe_url, &effective_filename, meta);

    if webpage_warning {
        return (
            probe_url.to_owned(),
            effective_filename,
            initial.total_bytes,
            initial.resumable,
            initial.content_type.clone(),
            true,
        );
    }

    let effective_total = meta.total_bytes.filter(|&b| b > 0).or(initial.total_bytes);
    let effective_mime = meta
        .content_type
        .clone()
        .or_else(|| initial.content_type.clone());
    (
        meta.final_url.clone(),
        effective_filename,
        effective_total,
        meta.resumable,
        effective_mime,
        false,
    )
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
            mirror_urls: Vec::new(),
            proxy_override: None,
            browser_mode: false,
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

    #[test]
    fn progress_height_scales_with_segment_count_and_error() {
        let h0 = mini_progress_height_for_state(0, false);
        let h1 = mini_progress_height_for_state(1, false);
        let h4 = mini_progress_height_for_state(4, false);
        let h6 = mini_progress_height_for_state(6, false);
        let h12 = mini_progress_height_for_state(12, false);
        assert_eq!(h0, h1);
        assert!(h1 < 460.0, "1-segment mini window should be compact, got {h1}");
        assert!(h4 > h1 && h6 > h4);
        assert_eq!(h6, h12);
        assert!(mini_progress_height_for_state(1, true) > h1);
    }

    #[test]
    fn build_quality_options_computes_per_resolution_and_mp3_sizes() {
        let probe = engine::MediaProbeResult {
            url: "https://youtube.com/watch?v=abc".to_owned(),
            title: "Demo".to_owned(),
            extractor: Some("Youtube".to_owned()),
            duration_secs: Some(120),
            thumbnail: None,
            is_playlist: false,
            is_channel: false,
            subtitle_langs: Vec::new(),
            formats: vec![
                engine::MediaFormatOption {
                    format_id: "137".to_owned(),
                    label: "1080p".to_owned(),
                    ext: "mp4".to_owned(),
                    height: Some(1080),
                    fps: Some(60),
                    has_video: true,
                    has_audio: false,
                    filesize_bytes: Some(100_000_000),
                },
                engine::MediaFormatOption {
                    format_id: "136".to_owned(),
                    label: "720p".to_owned(),
                    ext: "mp4".to_owned(),
                    height: Some(720),
                    fps: Some(30),
                    has_video: true,
                    has_audio: false,
                    filesize_bytes: Some(50_000_000),
                },
                engine::MediaFormatOption {
                    format_id: "18".to_owned(),
                    label: "360p".to_owned(),
                    ext: "mp4".to_owned(),
                    height: Some(360),
                    fps: Some(30),
                    has_video: true,
                    has_audio: true,
                    filesize_bytes: Some(20_000_000),
                },
                engine::MediaFormatOption {
                    format_id: "140".to_owned(),
                    label: "m4a".to_owned(),
                    ext: "m4a".to_owned(),
                    height: None,
                    fps: None,
                    has_video: false,
                    has_audio: true,
                    filesize_bytes: Some(5_000_000),
                },
            ],
            entries: Vec::new(),
        };
        let opts = build_quality_options(&probe);
        let find = |id: &str| opts.iter().find(|o| o.id == id).unwrap().size_bytes;
        assert_eq!(find("best"), Some(105_000_000));
        assert_eq!(find("1080"), Some(105_000_000));
        assert_eq!(find("720"), Some(55_000_000));
        assert_eq!(find("360"), Some(20_000_000));
        assert_eq!(find("mp3"), Some(5_000_000));
    }

    #[test]
    fn probe_webpage_redirect_preserves_original_url_and_browser_size_hint() {
        let orig_url =
            "https://file-ap-sgp-3.gofile.io/download/web/fc54eb92-6893-4a1e-a4c3-e6cb02110d6e/Illstrtor.2027.31.0.1.8.kuyhAa.7z";
        let initial = DetectedDownloadPayload {
            url: orig_url.to_owned(),
            filename: "Illstrtor.2027.31.0.1.8.kuyhAa.7z".to_owned(),
            total_bytes: Some(4_402_341_478),
            resumable: false,
            content_type: Some("application/x-7z-compressed".to_owned()),
            etag: None,
            header_sha256: None,
            category: Category::Compressed,
            save_dir: "C:\\Downloads\\Compressed".to_owned(),
            matched_rule_id: None,
            matched_rule_name: None,
            probing: true,
            source: "browser-intercept".to_owned(),
            detected_at: 1,
            is_video_page: false,
            quality_options: Vec::new(),
        };
        let html_meta = engine::ProbeMetadata {
            final_url: "https://gofile.io/d/fc54eb92-6893-4a1e-a4c3-e6cb02110d6e".to_owned(),
            filename: "fc54eb92-6893-4a1e-a4c3-e6cb02110d6e".to_owned(),
            total_bytes: Some(3407),
            resumable: true,
            etag: None,
            last_modified: None,
            content_type: Some("text/html; charset=utf-8".to_owned()),
            header_sha256: None,
            warning: Some("Server returned text/html (gofile.io) instead of a .7z file".to_owned()),
        };

        let (url, fname, total, resumable, mime, warned) = apply_probe_result_to_payload(
            &initial,
            orig_url,
            Some("Illstrtor.2027.31.0.1.8.kuyhAa.7z"),
            &html_meta,
        );
        assert!(warned);
        assert_eq!(url, orig_url);
        assert_eq!(fname, "Illstrtor.2027.31.0.1.8.kuyhAa.7z");
        assert_eq!(total, Some(4_402_341_478));
        assert!(!resumable);
        assert_eq!(mime.as_deref(), Some("application/x-7z-compressed"));

        let ok_meta = engine::ProbeMetadata {
            final_url: orig_url.to_owned(),
            filename: "Illstrtor.2027.31.0.1.8.kuyhAa.7z".to_owned(),
            total_bytes: Some(4_402_341_478),
            resumable: true,
            etag: Some("\"etag\"".to_owned()),
            last_modified: None,
            content_type: Some("application/x-7z-compressed".to_owned()),
            header_sha256: None,
            warning: None,
        };
        let (url2, _, total2, resumable2, _, warned2) = apply_probe_result_to_payload(
            &initial,
            orig_url,
            Some("Illstrtor.2027.31.0.1.8.kuyhAa.7z"),
            &ok_meta,
        );
        assert!(!warned2);
        assert_eq!(url2, orig_url);
        assert_eq!(total2, Some(4_402_341_478));
        assert!(resumable2);

        // Universal extreme size-drop guard (e.g. non-gofile site redirecting 50MB file to 2KB error page)
        let generic_orig = "https://cdn.example-host.com/files/archive.zip";
        let generic_init = DetectedDownloadPayload {
            url: generic_orig.to_owned(),
            filename: "archive.zip".to_owned(),
            total_bytes: Some(50 * 1024 * 1024),
            resumable: false,
            content_type: Some("application/zip".to_owned()),
            ..initial
        };
        let suspicious_redirect = engine::ProbeMetadata {
            final_url: "https://example-host.com/login?next=1".to_owned(),
            filename: "login".to_owned(),
            total_bytes: Some(2048),
            resumable: false,
            etag: None,
            last_modified: None,
            content_type: Some("application/octet-stream".to_owned()),
            header_sha256: None,
            warning: None,
        };
        let (gu, _, gt, _, _, gw) = apply_probe_result_to_payload(
            &generic_init,
            generic_orig,
            Some("archive.zip"),
            &suspicious_redirect,
        );
        assert!(gw);
        assert_eq!(gu, generic_orig);
        assert_eq!(gt, Some(50 * 1024 * 1024));
    }

    #[test]
    fn measured_height_is_scoped_to_mode_and_completed_status_resolves_mode() {
        let completed_item = sample_download("dl-done", DownloadStatus::Completed);
        let stale_progress_state = MiniWindowState {
            mode: MiniWindowMode::Progress,
            detected: None,
            download_id: Some(completed_item.id.clone()),
            download: Some(completed_item),
            segments: Vec::new(),
        };
        assert_eq!(
            resolve_mini_mode_from_state(MiniWindowMode::Progress, Some(&stale_progress_state)),
            MiniWindowMode::Completed
        );
        assert_eq!(
            effective_height_with_measured(
                442.0,
                MiniWindowMode::Progress,
                Some((MiniWindowMode::Completed, 260.0))
            ),
            442.0
        );
        assert_eq!(
            effective_height_with_measured(
                264.0,
                MiniWindowMode::Completed,
                Some((MiniWindowMode::Completed, 258.2))
            ),
            259.0
        );
    }
}
