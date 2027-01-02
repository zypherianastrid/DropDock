use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use bytes::Bytes;
use futures_util::StreamExt;
use reqwest::header::{AUTHORIZATION, IF_RANGE, RANGE};
use reqwest::{Client, StatusCode};
use tokio::sync::{Mutex as AsyncMutex, Notify};
use tokio_util::sync::CancellationToken;
use tracing::debug;

use crate::error::EngineError;
use crate::host_limits::HostLimits;
use crate::http_auth::{
    AuthChallengeKind, build_digest_authorization, build_ntlm_type1_header,
    build_ntlm_type3_header, parse_www_authenticate, request_uri_for_url,
    split_domain_username,
};
use crate::limiter::SpeedLimitCoordinator;
use crate::probe::{
    EarlyBodyPoison, RequestHeaders, TransferFailure, apply_request_headers, classify_http_status,
    classify_http_status_with_body, classify_reqwest_error, detect_early_body_poison,
};
use crate::retry::{
    MAX_CONSECUTIVE_NO_PROGRESS_RETRIES, MAX_PROGRESS_RECONNECTS_PER_SEGMENT,
    progress_reconnect_delay, retry_delay_for_no_progress,
};
use crate::segment::{SegmentProgressWindow, steal_segment_range};

/// Shared runtime state passed to all parallel segment workers belonging to one transfer.
pub(crate) struct WorkerContext {
    pub(crate) download_id: String,
    pub(crate) client: Client,
    pub(crate) url: String,
    pub(crate) sources: Vec<String>,
    pub(crate) headers: RequestHeaders,
    pub(crate) etag: Option<String>,
    pub(crate) last_modified: Option<String>,
    pub(crate) resumable: bool,
    pub(crate) known_total: Option<u64>,
    pub(crate) writer: crate::writer::PositionalWriter,
    pub(crate) speed_limiter: SpeedLimitCoordinator,
    pub(crate) windows: Arc<AsyncMutex<Vec<SegmentProgressWindow>>>,
    pub(crate) total_written: Arc<AtomicU64>,
    pub(crate) restart_flag: Arc<AtomicBool>,
    pub(crate) fatal_error: Arc<AsyncMutex<Option<String>>>,
    pub(crate) cancel: CancellationToken,
    pub(crate) seg_speeds: Arc<Mutex<HashMap<u32, u64>>>,
    pub(crate) progress_notify: Arc<Notify>,
    pub(crate) live_workers: Arc<AtomicUsize>,
    pub(crate) connected_workers: Arc<AtomicUsize>,
    pub(crate) any_worker_connected: Arc<AtomicBool>,
    pub(crate) host_limits: HostLimits,
    pub(crate) had_concurrency_cap: Arc<AtomicBool>,
    pub(crate) expected_binary_ext: Option<String>,
}

struct ConnectedWorkerGuard {
    counter: Arc<AtomicUsize>,
}

impl Drop for ConnectedWorkerGuard {
    fn drop(&mut self) {
        self.counter.fetch_sub(1, Ordering::AcqRel);
    }
}

/// Atomically retires an excess worker while guaranteeing at least one worker remains alive.
pub(crate) fn try_retire_excess_worker(live_workers: &AtomicUsize) -> bool {
    let mut current = live_workers.load(Ordering::Acquire);
    while current > 1 {
        match live_workers.compare_exchange_weak(
            current,
            current - 1,
            Ordering::AcqRel,
            Ordering::Acquire,
        ) {
            Ok(_) => return true,
            Err(observed) => current = observed,
        }
    }
    false
}

async fn claim_next_window(
    windows: &AsyncMutex<Vec<SegmentProgressWindow>>,
) -> Option<SegmentProgressWindow> {
    let mut guard = windows.lock().await;
    if let Some(pending) = guard
        .iter_mut()
        .find(|w| !w.active && !w.completed && (w.end_byte == 0 || w.current_offset <= w.end_byte))
    {
        pending.active = true;
        return Some(pending.clone());
    }

    if let Some(stolen) = steal_segment_range(&mut guard) {
        return Some(stolen);
    }
    None
}

/// Main work-stealing loop executed by each parallel download worker task.
pub(crate) async fn worker_loop(ctx: Arc<WorkerContext>) {
    let mut sole_worker_limit_retries: u8 = 0;

    loop {
        if ctx.cancel.is_cancelled() || ctx.restart_flag.load(Ordering::Acquire) {
            let _ = try_retire_excess_worker(&ctx.live_workers);
            break;
        }

        let Some(win) = claim_next_window(&ctx.windows).await else {
            let _ = try_retire_excess_worker(&ctx.live_workers);
            break;
        };
        ctx.progress_notify.notify_one();
        let seg_idx = win.segment_index;

        let result = download_single_segment(ctx.clone(), seg_idx).await;
        match result {
            Ok(()) => {
                sole_worker_limit_retries = 0;
                let mut guard = ctx.windows.lock().await;
                if let Some(entry) = guard.iter_mut().find(|w| w.segment_index == seg_idx) {
                    entry.active = false;
                    entry.completed = true;
                }
                drop(guard);
                if let Ok(mut map) = ctx.seg_speeds.lock() {
                    map.remove(&seg_idx);
                }
                ctx.progress_notify.notify_one();
            }
            Err(TransferFailure::Cancelled) => {
                let mut guard = ctx.windows.lock().await;
                if let Some(entry) = guard.iter_mut().find(|w| w.segment_index == seg_idx) {
                    entry.active = false;
                }
                drop(guard);
                if let Ok(mut map) = ctx.seg_speeds.lock() {
                    map.remove(&seg_idx);
                }
                ctx.progress_notify.notify_one();
                let _ = try_retire_excess_worker(&ctx.live_workers);
                break;
            }
            Err(TransferFailure::ConcurrencyLimited {
                retry_after,
                message,
            }) => {
                ctx.had_concurrency_cap.store(true, Ordering::Release);
                let active_peers = ctx.connected_workers.load(Ordering::Acquire);
                let learned_cap = ctx.host_limits.record_cap(&ctx.url, active_peers);
                {
                    let mut guard = ctx.windows.lock().await;
                    if let Some(entry) = guard.iter_mut().find(|w| w.segment_index == seg_idx) {
                        entry.active = false;
                    }
                }
                if let Ok(mut map) = ctx.seg_speeds.lock() {
                    map.remove(&seg_idx);
                }
                ctx.progress_notify.notify_one();

                if try_retire_excess_worker(&ctx.live_workers) {
                    debug!(
                        download_id = %ctx.download_id,
                        segment = seg_idx,
                        active_peers,
                        learned_cap = ?learned_cap,
                        remaining_workers = ctx.live_workers.load(Ordering::Acquire),
                        reason = %message,
                        "Retiring excess worker after server concurrent-connection cap"
                    );
                    break;
                }

                sole_worker_limit_retries = sole_worker_limit_retries.saturating_add(1);
                if sole_worker_limit_retries <= 5 {
                    let wait = retry_after.unwrap_or(Duration::from_millis(
                        500 * u64::from(sole_worker_limit_retries),
                    ));
                    tokio::select! {
                        _ = ctx.cancel.cancelled() => break,
                        _ = tokio::time::sleep(wait) => {}
                    }
                    continue;
                }

                {
                    let mut guard = ctx.fatal_error.lock().await;
                    if guard.is_none() {
                        *guard = Some(EngineError::Io(message).to_string());
                    }
                }
                ctx.cancel.cancel();
                break;
            }
            Err(TransferFailure::RestartFromZero(_)) => {
                ctx.restart_flag.store(true, Ordering::Release);
                ctx.cancel.cancel();
                break;
            }
            Err(err) => {
                let msg = err.into_engine_error().to_string();
                {
                    let mut guard = ctx.fatal_error.lock().await;
                    if guard.is_none() {
                        *guard = Some(msg);
                    }
                }
                ctx.cancel.cancel();
                break;
            }
        }
    }
}

async fn attempt_segment_once(
    ctx: Arc<WorkerContext>,
    seg_idx: u32,
) -> Result<(), TransferFailure> {
    let source_count = ctx.sources.len().max(1);
    let start_idx = (seg_idx as usize) % source_count;
    let mut last_err: Option<TransferFailure> = None;

    for offset in 0..source_count {
        let source_url = ctx
            .sources
            .get((start_idx + offset) % source_count)
            .unwrap_or(&ctx.url);
        let res = if crate::ftp::is_ftp_url(source_url) {
            attempt_ftp_segment_once(ctx.clone(), seg_idx, source_url).await
        } else {
            attempt_http_segment_once(ctx.clone(), seg_idx, source_url).await
        };
        match res {
            Ok(()) => return Ok(()),
            Err(TransferFailure::Cancelled) => return Err(TransferFailure::Cancelled),
            Err(TransferFailure::RestartFromZero(msg)) => {
                return Err(TransferFailure::RestartFromZero(msg));
            }
            Err(err) if offset + 1 < source_count => {
                last_err = Some(err);
                continue;
            }
            Err(err) => return Err(err),
        }
    }

    Err(last_err.unwrap_or_else(|| {
        TransferFailure::Fatal(EngineError::Io("no download sources available".to_owned()))
    }))
}

async fn attempt_ftp_segment_once(
    ctx: Arc<WorkerContext>,
    seg_idx: u32,
    source_url: &str,
) -> Result<(), TransferFailure> {
    let (start_byte, current_offset, end_byte) = {
        let guard = ctx.windows.lock().await;
        let Some(live) = guard.iter().find(|w| w.segment_index == seg_idx) else {
            return Ok(());
        };
        (live.start_byte, live.current_offset, live.end_byte)
    };
    if ctx.known_total.is_some() && end_byte > 0 && current_offset > end_byte {
        return Ok(());
    }
    if ctx.cancel.is_cancelled() {
        return Err(TransferFailure::Cancelled);
    }

    let writer = Arc::new(ctx.writer.clone());
    let limiter = Arc::new(ctx.speed_limiter.clone());
    let end_opt = if ctx.resumable && end_byte > 0 {
        Some(end_byte)
    } else {
        None
    };

    let mut prev_downloaded = 0_u64;
    let windows_ref = ctx.windows.clone();
    let total_ref = ctx.total_written.clone();
    let seg_speeds_ref = ctx.seg_speeds.clone();
    let mut last_tick = Instant::now();
    let mut bytes_since_tick = 0_u64;

    let _written = crate::ftp::download_ftp_range(
        &ctx.download_id,
        source_url,
        current_offset,
        end_opt,
        writer,
        limiter,
        ctx.cancel.clone(),
        |cum_bytes| {
            let delta = cum_bytes.saturating_sub(prev_downloaded);
            prev_downloaded = cum_bytes;
            if delta > 0 {
                total_ref.fetch_add(delta, Ordering::Relaxed);
                bytes_since_tick += delta;
                if let Ok(mut guard) = windows_ref.try_lock()
                    && let Some(win) = guard.iter_mut().find(|w| w.segment_index == seg_idx)
                {
                    win.current_offset = current_offset + cum_bytes;
                }
                let elapsed = last_tick.elapsed().as_secs_f64();
                if elapsed >= 0.25 {
                    let speed = (bytes_since_tick as f64 / elapsed) as u64;
                    if let Ok(mut map) = seg_speeds_ref.lock() {
                        map.insert(seg_idx, speed);
                    }
                    last_tick = Instant::now();
                    bytes_since_tick = 0;
                }
            }
        },
    )
    .await?;

    let mut guard = ctx.windows.lock().await;
    if let Some(win) = guard.iter_mut().find(|w| w.segment_index == seg_idx) {
        win.current_offset = current_offset + prev_downloaded;
        win.completed = true;
    }
    if let Ok(mut map) = ctx.seg_speeds.lock() {
        map.insert(seg_idx, 0);
    }
    let _ = start_byte;
    Ok(())
}

async fn attempt_http_segment_once(
    ctx: Arc<WorkerContext>,
    seg_idx: u32,
    source_url: &str,
) -> Result<(), TransferFailure> {
    let (start_byte, mut current_offset, mut end_byte) = {
        let guard = ctx.windows.lock().await;
        let Some(live) = guard.iter().find(|w| w.segment_index == seg_idx) else {
            return Ok(());
        };
        (live.start_byte, live.current_offset, live.end_byte)
    };

    if ctx.known_total.is_some() && end_byte > 0 && current_offset > end_byte {
        return Ok(());
    }
    if ctx.cancel.is_cancelled() {
        return Err(TransferFailure::Cancelled);
    }

    let mut req = apply_request_headers(ctx.client.get(source_url), &ctx.headers);
    if ctx.resumable && end_byte > 0 {
        req = req.header(RANGE, format!("bytes={current_offset}-{end_byte}"));
        if current_offset > start_byte
            && let Some(validator) = ctx.etag.as_deref().or(ctx.last_modified.as_deref())
        {
            req = req.header(IF_RANGE, validator);
        }
    }

    let mut resp = tokio::select! {
        _ = ctx.cancel.cancelled() => return Err(TransferFailure::Cancelled),
        res = req.send() => res.map_err(|err| classify_reqwest_error(&err))?,
    };

    if resp.status() == StatusCode::UNAUTHORIZED
        && let Some(user) = ctx
            .headers
            .basic_auth_username
            .as_deref()
            .filter(|s| !s.is_empty())
    {
        let pass = ctx.headers.basic_auth_password.as_deref().unwrap_or("");
        if let Some((scheme, challenge)) = parse_www_authenticate(resp.headers()) {
            let auth_header_opt = match scheme {
                AuthChallengeKind::Digest => {
                    let uri = request_uri_for_url(source_url);
                    build_digest_authorization(&challenge, user, pass, &uri, None).ok()
                }
                AuthChallengeKind::Ntlm => {
                    let (domain, _) = split_domain_username(user);
                    let type1_res = build_ntlm_type1_header(&domain, "DROPDOCK");
                    if let Ok(type1) = type1_res {
                        let mut r1 = apply_request_headers(ctx.client.get(source_url), &ctx.headers);
                        r1 = r1.header(AUTHORIZATION, type1);
                        if let Ok(resp1) = r1.send().await
                            && resp1.status() == StatusCode::UNAUTHORIZED
                            && let Some((AuthChallengeKind::Ntlm, challenge2)) =
                                parse_www_authenticate(resp1.headers())
                        {
                            build_ntlm_type3_header(&challenge2, user, pass, "DROPDOCK").ok()
                        } else {
                            None
                        }
                    } else {
                        None
                    }
                }
                AuthChallengeKind::Basic => None,
            };

            if let Some(auth_val) = auth_header_opt {
                let mut retry_req = apply_request_headers(ctx.client.get(source_url), &ctx.headers);
                retry_req = retry_req.header(AUTHORIZATION, auth_val);
                if ctx.resumable && end_byte > 0 {
                    retry_req = retry_req.header(RANGE, format!("bytes={current_offset}-{end_byte}"));
                    if current_offset > start_byte
                        && let Some(validator) = ctx.etag.as_deref().or(ctx.last_modified.as_deref())
                    {
                        retry_req = retry_req.header(IF_RANGE, validator);
                    }
                }
                resp = tokio::select! {
                    _ = ctx.cancel.cancelled() => return Err(TransferFailure::Cancelled),
                    res = retry_req.send() => res.map_err(|err| classify_reqwest_error(&err))?,
                };
            }
        }
    }

    let status = resp.status();
    if status == StatusCode::RANGE_NOT_SATISFIABLE {
        if let Some(total) = ctx.known_total
            && current_offset >= total
        {
            return Ok(());
        }
        return Err(TransferFailure::RestartFromZero(
            "HTTP 416 Range Not Satisfiable on segment".to_owned(),
        ));
    }

    if status == StatusCode::OK && current_offset > 0 {
        return Err(TransferFailure::RestartFromZero(
            "Server returned 200 OK instead of 206 Partial Content on resume".to_owned(),
        ));
    }

    if status == StatusCode::OK && ctx.resumable && start_byte > 0 {
        return Err(TransferFailure::RestartFromZero(
            "Server ignored Range header for non-zero offset".to_owned(),
        ));
    }

    if !(status == StatusCode::PARTIAL_CONTENT || status == StatusCode::OK) {
        if status == StatusCode::FORBIDDEN
            || status == StatusCode::TOO_MANY_REQUESTS
            || status == StatusCode::SERVICE_UNAVAILABLE
        {
            let headers = resp.headers().clone();
            let mut resp = resp;
            let body_snippet = resp
                .chunk()
                .await
                .ok()
                .flatten()
                .map(|b| String::from_utf8_lossy(&b[..b.len().min(1024)]).into_owned());
            let has_active_peers = ctx.connected_workers.load(Ordering::Acquire) > 0
                || ctx.any_worker_connected.load(Ordering::Acquire);
            return Err(classify_http_status_with_body(
                status,
                &headers,
                body_snippet.as_deref(),
                has_active_peers,
            ));
        }
        return Err(classify_http_status(status, resp.headers()));
    }

    ctx.any_worker_connected.store(true, Ordering::Release);
    ctx.connected_workers.fetch_add(1, Ordering::AcqRel);
    let _connected_guard = ConnectedWorkerGuard {
        counter: ctx.connected_workers.clone(),
    };

    let bounded = status == StatusCode::PARTIAL_CONTENT && end_byte > 0;
    let mut stream = resp.bytes_stream();
    let mut last_tick = Instant::now();
    let mut bytes_since_tick: u64 = 0;
    let mut checked_first_chunk = false;

    loop {
        let next_chunk = tokio::select! {
            _ = ctx.cancel.cancelled() => return Err(TransferFailure::Cancelled),
            chunk = stream.next() => chunk,
        };

        let Some(chunk_res) = next_chunk else {
            break;
        };

        let mut chunk: Bytes = chunk_res.map_err(|err| classify_reqwest_error(&err))?;
        if chunk.is_empty() {
            continue;
        }

        if !checked_first_chunk {
            checked_first_chunk = true;
            if let Some(ref ext) = ctx.expected_binary_ext
                && let Some(poison) = detect_early_body_poison(&chunk)
            {
                let is_offset_zero = current_offset == 0 && start_byte == 0;
                let short_for_expected = if bounded && end_byte >= current_offset {
                    (chunk.len() as u64) < (end_byte - current_offset + 1)
                } else {
                    ctx.known_total.is_none_or(|t| t < 256 * 1024)
                };
                match poison {
                    EarlyBodyPoison::ConcurrencyLimit if is_offset_zero || short_for_expected => {
                        return Err(TransferFailure::ConcurrencyLimited {
                            retry_after: None,
                            message: "Server returned a concurrent-connection limit message inside the response body".to_owned(),
                        });
                    }
                    EarlyBodyPoison::HtmlWebpage if is_offset_zero && short_for_expected => {
                        return Err(TransferFailure::Fatal(EngineError::Io(format!(
                            "Server returned an HTML webpage instead of a .{ext} file; browser cookies, login, or an active session token may be required"
                        ))));
                    }
                    EarlyBodyPoison::ErrorMessage if is_offset_zero && short_for_expected => {
                        return Err(TransferFailure::Fatal(EngineError::Io(format!(
                            "Server returned an error response instead of a .{ext} file; check access permissions or refresh the download URL"
                        ))));
                    }
                    _ => {}
                }
            }
        }

        let effective_end = {
            let guard = ctx.windows.lock().await;
            guard
                .iter()
                .find(|w| w.segment_index == seg_idx)
                .map_or(end_byte, |w| w.end_byte)
        };
        end_byte = effective_end;

        if bounded && effective_end > 0 {
            if current_offset > effective_end {
                break;
            }
            let allowed = usize::try_from(effective_end - current_offset + 1).unwrap_or(usize::MAX);
            if chunk.len() > allowed {
                chunk = chunk.slice(..allowed);
            }
        }

        if !ctx
            .speed_limiter
            .acquire_for(&ctx.download_id, chunk.len(), &ctx.cancel)
            .await
        {
            return Err(TransferFailure::Cancelled);
        }

        let len = chunk.len() as u64;
        ctx.writer
            .write_at(current_offset, chunk)
            .await
            .map_err(TransferFailure::Fatal)?;

        current_offset += len;
        bytes_since_tick += len;
        ctx.total_written.fetch_add(len, Ordering::Relaxed);

        {
            let mut guard = ctx.windows.lock().await;
            if let Some(live) = guard.iter_mut().find(|w| w.segment_index == seg_idx) {
                live.current_offset = current_offset;
            }
        }

        let elapsed = last_tick.elapsed();
        if elapsed >= Duration::from_millis(250) {
            let speed = (bytes_since_tick as f64 / elapsed.as_secs_f64()) as u64;
            if let Ok(mut map) = ctx.seg_speeds.lock() {
                map.insert(seg_idx, speed);
            }
            bytes_since_tick = 0;
            last_tick = Instant::now();
        }

        if bounded && effective_end > 0 && current_offset > effective_end {
            break;
        }
    }

    if bounded && end_byte > 0 && current_offset <= end_byte {
        return Err(TransferFailure::Retryable {
            retry_after: None,
            message: format!(
                "segment {seg_idx} ended prematurely at {current_offset} (expected {end_byte})"
            ),
        });
    }

    Ok(())
}

async fn segment_current_offset(ctx: &WorkerContext, seg_idx: u32) -> u64 {
    let guard = ctx.windows.lock().await;
    guard
        .iter()
        .find(|w| w.segment_index == seg_idx)
        .map_or(0, |w| w.current_offset)
}

async fn download_single_segment(
    ctx: Arc<WorkerContext>,
    seg_idx: u32,
) -> Result<(), TransferFailure> {
    let mut consecutive_no_progress: u32 = 0;
    let mut progress_reconnects: u32 = 0;

    loop {
        if ctx.cancel.is_cancelled() {
            return Err(TransferFailure::Cancelled);
        }

        let offset_before = segment_current_offset(&ctx, seg_idx).await;
        match attempt_segment_once(ctx.clone(), seg_idx).await {
            Ok(()) => return Ok(()),
            Err(TransferFailure::Retryable {
                retry_after,
                message,
            }) => {
                let offset_after = segment_current_offset(&ctx, seg_idx).await;
                let wait = if offset_after > offset_before {
                    progress_reconnects = progress_reconnects.saturating_add(1);
                    if progress_reconnects > MAX_PROGRESS_RECONNECTS_PER_SEGMENT {
                        return Err(TransferFailure::Retryable {
                            retry_after,
                            message,
                        });
                    }
                    consecutive_no_progress = 0;
                    debug!(
                        download_id = %ctx.download_id,
                        segment = seg_idx,
                        bytes_gained = offset_after - offset_before,
                        offset = offset_after,
                        reconnect = progress_reconnects,
                        reason = %message,
                        "Segment stream dropped after progress; resuming from current offset"
                    );
                    retry_after
                        .unwrap_or_else(|| progress_reconnect_delay(progress_reconnects, seg_idx))
                } else {
                    consecutive_no_progress = consecutive_no_progress.saturating_add(1);
                    if consecutive_no_progress > MAX_CONSECUTIVE_NO_PROGRESS_RETRIES {
                        return Err(TransferFailure::Retryable {
                            retry_after,
                            message,
                        });
                    }
                    debug!(
                        download_id = %ctx.download_id,
                        segment = seg_idx,
                        attempt = consecutive_no_progress,
                        offset = offset_after,
                        reason = %message,
                        "Retrying segment after transient failure"
                    );
                    retry_after.unwrap_or_else(|| {
                        retry_delay_for_no_progress(consecutive_no_progress, seg_idx)
                    })
                };

                tokio::select! {
                    _ = ctx.cancel.cancelled() => return Err(TransferFailure::Cancelled),
                    _ = tokio::time::sleep(wait) => {}
                }
            }
            Err(err) => return Err(err),
        }
    }
}
