use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use axum::Router;
use axum::body::Body;
use axum::extract::State;
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::{IntoResponse, Redirect, Response};
use axum::routing::get;
use bytes::Bytes;
use engine::{
    Category, DbConfig, DbHandle, DownloadManager, DownloadStatus, EnqueueDownloadInput,
    IntegrityStatus, RequestHeaders, SegmentStatus,
};
use futures_util::stream;
use rusqlite::Connection;
use sha2::{Digest, Sha256};
use tempfile::TempDir;
use tokio::net::TcpListener;

#[derive(Clone)]
struct MockServerState {
    payload_v1: Arc<Vec<u8>>,
    payload_v2: Arc<Vec<u8>>,
    use_v2: Arc<AtomicBool>,
    no_range_payload: Arc<Vec<u8>>,
    transient_attempts: Arc<AtomicUsize>,
    throttle_chunks: Arc<AtomicBool>,
}

fn deterministic_bytes(len: usize, seed: u64) -> Vec<u8> {
    let mut out = vec![0u8; len];
    let mut state = seed.wrapping_add(0x9E37_79B9_7F4A_7C15);
    for chunk in out.chunks_mut(8) {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        let bytes = state.to_le_bytes();
        let take = chunk.len();
        chunk.copy_from_slice(&bytes[..take]);
    }
    out
}

/// Generates a deterministic chunk at any arbitrary byte offset for streaming 2 GiB without allocating 2 GiB in RAM.
fn deterministic_stream_chunk(offset: u64, len: usize) -> Bytes {
    let mut buf = vec![0u8; len];
    let block_start = offset / 8;
    let first_skip = usize::try_from(offset % 8).unwrap_or(0);
    let mut written = 0usize;
    let mut block_idx = block_start;

    while written < len {
        let mut x = block_idx
            .wrapping_mul(0x9E37_79B9_7F4A_7C15)
            .wrapping_add(0xBF58_476D_1CE4_E5B9);
        x = (x ^ (x >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        x = (x ^ (x >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        x ^= x >> 31;
        let b = x.to_le_bytes();
        let start_in_block = if written == 0 { first_skip } else { 0 };
        let copy_len = (8 - start_in_block).min(len - written);
        buf[written..written + copy_len]
            .copy_from_slice(&b[start_in_block..start_in_block + copy_len]);
        written += copy_len;
        block_idx += 1;
    }

    Bytes::from(buf)
}

fn sha256_hex(data: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(data);
    hex::encode(hasher.finalize())
}

fn sha256_file(path: &Path) -> String {
    let mut file = std::fs::File::open(path).expect("open file for sha256");
    let mut hasher = Sha256::new();
    let mut buf = vec![0u8; 512 * 1024];
    loop {
        let n = std::io::Read::read(&mut file, &mut buf).expect("read file");
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    hex::encode(hasher.finalize())
}

fn parse_range_header(headers: &HeaderMap, total_len: usize) -> Option<(usize, usize)> {
    let raw = headers.get(header::RANGE)?.to_str().ok()?;
    let spec = raw.strip_prefix("bytes=")?;
    let (start_s, end_s) = spec.split_once('-')?;
    let start: usize = start_s.parse().ok()?;
    if start >= total_len {
        return None;
    }
    let end = if end_s.is_empty() {
        total_len - 1
    } else {
        end_s.parse::<usize>().ok()?.min(total_len - 1)
    };
    if start > end {
        None
    } else {
        Some((start, end))
    }
}

async fn handle_ranged_asset(State(state): State<MockServerState>, headers: HeaderMap) -> Response {
    let use_v2 = state.use_v2.load(Ordering::Acquire);
    let data = if use_v2 {
        &state.payload_v2
    } else {
        &state.payload_v1
    };
    let etag = if use_v2 { "\"v2\"" } else { "\"v1\"" };
    let total = data.len();

    let if_range_mismatch = headers
        .get(header::IF_RANGE)
        .and_then(|v| v.to_str().ok())
        .is_some_and(|val| val.trim() != etag);

    if if_range_mismatch || headers.get(header::RANGE).is_none() {
        let slice = data.clone();
        let mut resp_headers = HeaderMap::new();
        resp_headers.insert(header::ACCEPT_RANGES, "bytes".parse().expect("hdr"));
        resp_headers.insert(header::ETAG, etag.parse().expect("hdr"));
        resp_headers.insert(
            header::CONTENT_LENGTH,
            total.to_string().parse().expect("hdr"),
        );
        resp_headers.insert(
            header::CONTENT_DISPOSITION,
            "attachment; filename=\"fallback.bin\"; filename*=UTF-8''release%20pack.bin"
                .parse()
                .expect("hdr"),
        );
        return (
            StatusCode::OK,
            resp_headers,
            Body::from(Arc::unwrap_or_clone(slice)),
        )
            .into_response();
    }

    let Some((start, end)) = parse_range_header(&headers, total) else {
        return StatusCode::RANGE_NOT_SATISFIABLE.into_response();
    };
    let slice_len = end - start + 1;
    let slice_bytes = Bytes::copy_from_slice(&data[start..=end]);

    let mut resp_headers = HeaderMap::new();
    resp_headers.insert(header::ACCEPT_RANGES, "bytes".parse().expect("hdr"));
    resp_headers.insert(header::ETAG, etag.parse().expect("hdr"));
    resp_headers.insert(
        header::CONTENT_RANGE,
        format!("bytes {start}-{end}/{total}").parse().expect("hdr"),
    );
    resp_headers.insert(
        header::CONTENT_LENGTH,
        slice_len.to_string().parse().expect("hdr"),
    );
    resp_headers.insert(
        header::CONTENT_DISPOSITION,
        "attachment; filename=\"fallback.bin\"; filename*=UTF-8''release%20pack.bin"
            .parse()
            .expect("hdr"),
    );

    if state.throttle_chunks.load(Ordering::Acquire) {
        let mut chunks: Vec<Bytes> = Vec::new();
        for pos in (0..slice_bytes.len()).step_by(32 * 1024) {
            chunks.push(slice_bytes.slice(pos..(pos + 32 * 1024).min(slice_bytes.len())));
        }
        let body_stream = stream::unfold(chunks.into_iter(), |mut iter| async move {
            let chunk = iter.next()?;
            tokio::time::sleep(Duration::from_millis(8)).await;
            Some((Ok::<Bytes, std::io::Error>(chunk), iter))
        });
        return (
            StatusCode::PARTIAL_CONTENT,
            resp_headers,
            Body::from_stream(body_stream),
        )
            .into_response();
    }

    (
        StatusCode::PARTIAL_CONTENT,
        resp_headers,
        Body::from(slice_bytes),
    )
        .into_response()
}

async fn handle_redirect() -> Redirect {
    Redirect::temporary("/files/release")
}

async fn handle_no_range(State(state): State<MockServerState>) -> Response {
    let data = Arc::unwrap_or_clone(state.no_range_payload.clone());
    let mut headers = HeaderMap::new();
    headers.insert(
        header::CONTENT_LENGTH,
        data.len().to_string().parse().expect("hdr"),
    );
    headers.insert(header::ACCEPT_RANGES, "none".parse().expect("hdr"));
    headers.insert(
        header::CONTENT_TYPE,
        "application/octet-stream".parse().expect("hdr"),
    );
    (StatusCode::OK, headers, Body::from(data)).into_response()
}

async fn handle_flaky(State(state): State<MockServerState>, headers: HeaderMap) -> Response {
    let attempt = state.transient_attempts.fetch_add(1, Ordering::AcqRel);
    // Attempt 0: 429 Retry-After: 0, Attempt 1: 503 Service Unavailable
    if attempt == 0 {
        let mut h = HeaderMap::new();
        h.insert(header::RETRY_AFTER, "0".parse().expect("hdr"));
        return (StatusCode::TOO_MANY_REQUESTS, h, "slow down").into_response();
    }
    if attempt == 1 {
        return (StatusCode::SERVICE_UNAVAILABLE, "temporary outage").into_response();
    }
    handle_ranged_asset(State(state), headers).await
}

async fn handle_gofile_html_redirect() -> Redirect {
    Redirect::temporary("/d/e6d88f8a")
}

async fn handle_html_landing_page() -> Response {
    let body =
        "<!doctype html><html><title>Gofile</title><body>Login or token required</body></html>";
    let mut headers = HeaderMap::new();
    headers.insert(
        header::CONTENT_TYPE,
        "text/html; charset=utf-8".parse().expect("hdr"),
    );
    headers.insert(
        header::CONTENT_LENGTH,
        body.len().to_string().parse().expect("hdr"),
    );
    (StatusCode::OK, headers, Body::from(body)).into_response()
}

async fn handle_not_found() -> StatusCode {
    StatusCode::NOT_FOUND
}

async fn handle_2gb_stream(headers: HeaderMap) -> Response {
    const TOTAL_2GB: u64 = 2 * 1024 * 1024 * 1024;
    let mut resp_headers = HeaderMap::new();
    resp_headers.insert(header::ACCEPT_RANGES, "bytes".parse().expect("hdr"));
    resp_headers.insert(header::ETAG, "\"big-2gb-v1\"".parse().expect("hdr"));

    let range_str = headers
        .get(header::RANGE)
        .and_then(|v| v.to_str().ok())
        .and_then(|s| s.strip_prefix("bytes="));

    let Some((start_s, end_s)) = range_str.and_then(|s| s.split_once('-')) else {
        resp_headers.insert(
            header::CONTENT_LENGTH,
            TOTAL_2GB.to_string().parse().expect("hdr"),
        );
        return (StatusCode::OK, resp_headers, Body::empty()).into_response();
    };

    let Ok(start) = start_s.parse::<u64>() else {
        return StatusCode::RANGE_NOT_SATISFIABLE.into_response();
    };
    let end = if end_s.is_empty() {
        TOTAL_2GB - 1
    } else {
        end_s
            .parse::<u64>()
            .unwrap_or(TOTAL_2GB - 1)
            .min(TOTAL_2GB - 1)
    };
    if start >= TOTAL_2GB || start > end {
        return StatusCode::RANGE_NOT_SATISFIABLE.into_response();
    }

    let len = end - start + 1;
    resp_headers.insert(
        header::CONTENT_RANGE,
        format!("bytes {start}-{end}/{TOTAL_2GB}")
            .parse()
            .expect("hdr"),
    );
    resp_headers.insert(
        header::CONTENT_LENGTH,
        len.to_string().parse().expect("hdr"),
    );

    let body_stream = stream::unfold((start, end), |(cursor, max_end)| async move {
        if cursor > max_end {
            return None;
        }
        let chunk_len =
            usize::try_from((max_end - cursor + 1).min(512 * 1024)).unwrap_or(512 * 1024);
        let chunk = deterministic_stream_chunk(cursor, chunk_len);
        Some((
            Ok::<Bytes, std::io::Error>(chunk),
            (cursor + chunk_len as u64, max_end),
        ))
    });

    (
        StatusCode::PARTIAL_CONTENT,
        resp_headers,
        Body::from_stream(body_stream),
    )
        .into_response()
}

async fn start_test_server(state: MockServerState) -> SocketAddr {
    let app = Router::new()
        .route("/redirect", get(handle_redirect))
        .route("/files/release", get(handle_ranged_asset))
        .route("/no-range", get(handle_no_range))
        .route("/flaky", get(handle_flaky))
        .route("/missing", get(handle_not_found))
        .route(
            "/download/web/e6d88f8a/Illstrator.7z",
            get(handle_gofile_html_redirect),
        )
        .route("/d/e6d88f8a", get(handle_html_landing_page))
        .route("/large-2gb", get(handle_2gb_stream))
        .with_state(state);

    let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
    let addr = listener.local_addr().expect("addr");
    tokio::spawn(async move {
        let _ = axum::serve(listener, app).await;
    });
    addr
}

fn open_test_env(dir: &TempDir) -> (DbConfig, DbHandle, DownloadManager) {
    let cfg = DbConfig {
        db_path: dir.path().join("dropdock.db"),
        default_downloads_dir: dir.path().join("Downloads"),
        default_cache_dir: dir.path().join("Cache"),
    };
    let (db, _) = DbHandle::open(cfg.clone()).expect("open db");
    let manager = DownloadManager::new(db.clone(), tokio::runtime::Handle::current());
    (cfg, db, manager)
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn multi_segment_redirect_checksum_and_motw_succeed() {
    let payload_v1 = Arc::new(deterministic_bytes(10 * 1024 * 1024 + 321, 11));
    let expected_sha = sha256_hex(&payload_v1);
    let addr = start_test_server(MockServerState {
        payload_v1: payload_v1.clone(),
        payload_v2: payload_v1,
        use_v2: Arc::new(AtomicBool::new(false)),
        no_range_payload: Arc::new(Vec::new()),
        transient_attempts: Arc::new(AtomicUsize::new(0)),
        throttle_chunks: Arc::new(AtomicBool::new(false)),
    })
    .await;

    let tmp = TempDir::new().expect("tempdir");
    let (_cfg, db, manager) = open_test_env(&tmp);
    let dl = manager
        .start_download(EnqueueDownloadInput {
            library_id: "default".to_owned(),
            url: format!("http://{addr}/redirect"),
            filename_override: None,
            save_dir: tmp.path().join("Downloads").to_string_lossy().into_owned(),
            category: Some(Category::Compressed),
            apply_routing: None,
            referrer: Some("https://example.com/releases".to_owned()),
            user_agent: None,
            basic_auth_username: None,
            basic_auth_password: None,
            expected_sha256: Some(expected_sha.clone()),
            max_connections: Some(8),
            priority: None,
            start_paused: false,
            schedule_for_next_window: None,
            scheduled_for: None,
        })
        .await
        .expect("enqueue download");

    let finished = manager.wait_until_idle(&dl.id).await.expect("wait");
    assert_eq!(finished.status, DownloadStatus::Completed);
    assert_eq!(finished.filename, "release pack.bin");
    assert_eq!(
        finished.final_url.as_deref(),
        Some(format!("http://{addr}/files/release").as_str())
    );
    assert_eq!(finished.integrity_status, IntegrityStatus::Sha256Verified);
    assert_eq!(
        finished.verified_hash.as_deref(),
        Some(expected_sha.as_str())
    );
    assert_eq!(sha256_file(Path::new(&finished.save_path)), expected_sha);

    #[cfg(windows)]
    {
        let ads = format!("{}:Zone.Identifier", finished.save_path);
        if let Ok(content) = std::fs::read_to_string(ads) {
            assert!(content.contains("ZoneId=3"));
            assert!(content.contains("ReferrerUrl=https://example.com/releases"));
        }
    }

    assert_eq!(db.list_history(None).expect("history").len(), 1);
    db.shutdown().expect("shutdown");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn pause_crash_recovery_and_if_range_etag_change_recover_cleanly() {
    let payload_v1 = Arc::new(deterministic_bytes(8 * 1024 * 1024, 42));
    let payload_v2 = Arc::new(deterministic_bytes(6 * 1024 * 1024 + 55, 99));
    let sha_v1 = sha256_hex(&payload_v1);
    let sha_v2 = sha256_hex(&payload_v2);

    let use_v2 = Arc::new(AtomicBool::new(false));
    let throttle = Arc::new(AtomicBool::new(true));
    let addr = start_test_server(MockServerState {
        payload_v1,
        payload_v2,
        use_v2: use_v2.clone(),
        no_range_payload: Arc::new(Vec::new()),
        transient_attempts: Arc::new(AtomicUsize::new(0)),
        throttle_chunks: throttle.clone(),
    })
    .await;

    let tmp = TempDir::new().expect("tempdir");
    let cfg = DbConfig {
        db_path: tmp.path().join("dropdock.db"),
        default_downloads_dir: tmp.path().join("Downloads"),
        default_cache_dir: tmp.path().join("Cache"),
    };

    // Scenario A: Pause mid-way, simulate unclean crash, reopen DB & resume to identical SHA-256
    let dl_id = {
        let (db, _) = DbHandle::open(cfg.clone()).expect("open db");
        let manager = DownloadManager::new(db.clone(), tokio::runtime::Handle::current());
        let dl = manager
            .start_download(EnqueueDownloadInput {
                library_id: "default".to_owned(),
                url: format!("http://{addr}/files/release"),
                filename_override: Some("pause-resume.bin".to_owned()),
                save_dir: cfg.default_downloads_dir.to_string_lossy().into_owned(),
                category: Some(Category::Others),
                apply_routing: None,
                referrer: None,
                user_agent: None,
                basic_auth_username: None,
                basic_auth_password: None,
                expected_sha256: Some(sha_v1.clone()),
                max_connections: Some(4),
                priority: None,
                start_paused: false,
                schedule_for_next_window: None,
                scheduled_for: None,
            })
            .await
            .expect("enqueue");

        tokio::time::sleep(Duration::from_millis(120)).await;
        manager.pause_download(&dl.id).await.expect("pause");
        db.shutdown().expect("shutdown");
        dl.id
    };

    // Force status back to 'downloading' directly in SQLite to simulate power loss crash
    {
        let conn = Connection::open(&cfg.db_path).expect("raw sqlite");
        conn.execute(
            "UPDATE downloads SET status = 'downloading' WHERE id = ?1",
            rusqlite::params![dl_id],
        )
        .expect("simulate crash row");
    }

    throttle.store(false, Ordering::Release);
    {
        let (db2, report) = DbHandle::open(cfg.clone()).expect("reopen after crash");
        assert_eq!(report.recovered_downloads, 1);
        let recovered = db2.get_download(&dl_id).expect("get").expect("row");
        assert_eq!(recovered.status, DownloadStatus::Paused);

        let manager2 = DownloadManager::new(db2.clone(), tokio::runtime::Handle::current());
        manager2.resume_download(&dl_id).await.expect("resume");
        let done = manager2.wait_until_idle(&dl_id).await.expect("wait");
        assert_eq!(done.status, DownloadStatus::Completed);
        assert_eq!(sha256_file(Path::new(&done.save_path)), sha_v1);
        db2.shutdown().expect("shutdown");
    }

    // Scenario B: Server swaps asset + ETag while paused -> If-Range mismatch triggers clean byte-0 restart
    throttle.store(true, Ordering::Release);
    let (db3, _) = DbHandle::open(cfg.clone()).expect("reopen");
    let manager3 = DownloadManager::new(db3.clone(), tokio::runtime::Handle::current());
    let dl2 = manager3
        .start_download(EnqueueDownloadInput {
            library_id: "default".to_owned(),
            url: format!("http://{addr}/files/release"),
            filename_override: Some("etag-swap.bin".to_owned()),
            save_dir: cfg.default_downloads_dir.to_string_lossy().into_owned(),
            category: Some(Category::Others),
            apply_routing: None,
            referrer: None,
            user_agent: None,
            basic_auth_username: None,
            basic_auth_password: None,
            expected_sha256: Some(sha_v2.clone()),
            max_connections: Some(4),
            priority: None,
            start_paused: false,
            schedule_for_next_window: None,
            scheduled_for: None,
        })
        .await
        .expect("enqueue v1");

    tokio::time::sleep(Duration::from_millis(120)).await;
    manager3
        .pause_download(&dl2.id)
        .await
        .expect("pause before etag swap");

    use_v2.store(true, Ordering::Release);
    throttle.store(false, Ordering::Release);

    manager3
        .resume_download(&dl2.id)
        .await
        .expect("resume after etag swap");
    let done2 = manager3.wait_until_idle(&dl2.id).await.expect("wait v2");
    assert_eq!(done2.status, DownloadStatus::Completed);
    assert_eq!(done2.total_bytes, Some((6 * 1024 * 1024 + 55) as u64));
    assert_eq!(sha256_file(Path::new(&done2.save_path)), sha_v2);
    db3.shutdown().expect("shutdown");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn fallback_single_stream_retries_fatal_404_and_disk_full_behave_safely() {
    let single_payload = Arc::new(deterministic_bytes(2 * 1024 * 1024 + 77, 7));
    let single_sha = sha256_hex(&single_payload);
    let ranged_payload = Arc::new(deterministic_bytes(3 * 1024 * 1024, 3));
    let ranged_sha = sha256_hex(&ranged_payload);

    let addr = start_test_server(MockServerState {
        payload_v1: ranged_payload.clone(),
        payload_v2: ranged_payload,
        use_v2: Arc::new(AtomicBool::new(false)),
        no_range_payload: single_payload,
        transient_attempts: Arc::new(AtomicUsize::new(0)),
        throttle_chunks: Arc::new(AtomicBool::new(false)),
    })
    .await;

    let tmp = TempDir::new().expect("tempdir");
    let (_cfg, db, manager) = open_test_env(&tmp);

    // 1. Single-stream fallback (Accept-Ranges: none)
    let single_dl = manager
        .start_download(EnqueueDownloadInput {
            library_id: "default".to_owned(),
            url: format!("http://{addr}/no-range"),
            filename_override: Some("stream.bin".to_owned()),
            save_dir: tmp.path().join("Downloads").to_string_lossy().into_owned(),
            category: Some(Category::Others),
            apply_routing: None,
            referrer: None,
            user_agent: None,
            basic_auth_username: None,
            basic_auth_password: None,
            expected_sha256: Some(single_sha.clone()),
            max_connections: Some(8),
            priority: None,
            start_paused: false,
            schedule_for_next_window: None,
            scheduled_for: None,
        })
        .await
        .expect("start single");
    let single_done = manager
        .wait_until_idle(&single_dl.id)
        .await
        .expect("wait single");
    assert_eq!(single_done.status, DownloadStatus::Completed);
    assert!(!single_done.resumable);
    assert_eq!(sha256_file(Path::new(&single_done.save_path)), single_sha);

    // 2. Retry 429 + 503 succeeds cleanly
    let flaky_dl = manager
        .start_download(EnqueueDownloadInput {
            library_id: "default".to_owned(),
            url: format!("http://{addr}/flaky"),
            filename_override: Some("flaky.bin".to_owned()),
            save_dir: tmp.path().join("Downloads").to_string_lossy().into_owned(),
            category: Some(Category::Others),
            apply_routing: None,
            referrer: None,
            user_agent: None,
            basic_auth_username: None,
            basic_auth_password: None,
            expected_sha256: Some(ranged_sha.clone()),
            max_connections: Some(4),
            priority: None,
            start_paused: false,
            schedule_for_next_window: None,
            scheduled_for: None,
        })
        .await
        .expect("start flaky");
    let flaky_done = manager
        .wait_until_idle(&flaky_dl.id)
        .await
        .expect("wait flaky");
    assert_eq!(flaky_done.status, DownloadStatus::Completed);
    assert_eq!(sha256_file(Path::new(&flaky_done.save_path)), ranged_sha);

    // 3. Fatal 404 fails cleanly
    let missing_dl = manager
        .start_download(EnqueueDownloadInput {
            library_id: "default".to_owned(),
            url: format!("http://{addr}/missing"),
            filename_override: Some("missing.bin".to_owned()),
            save_dir: tmp.path().join("Downloads").to_string_lossy().into_owned(),
            category: Some(Category::Others),
            apply_routing: None,
            referrer: None,
            user_agent: None,
            basic_auth_username: None,
            basic_auth_password: None,
            expected_sha256: None,
            max_connections: Some(4),
            priority: None,
            start_paused: false,
            schedule_for_next_window: None,
            scheduled_for: None,
        })
        .await
        .expect("start 404");
    let missing_done = manager
        .wait_until_idle(&missing_dl.id)
        .await
        .expect("wait 404");
    assert_eq!(missing_done.status, DownloadStatus::Failed);
    assert!(
        missing_done
            .error_message
            .as_deref()
            .is_some_and(|m| m.contains("404"))
    );

    // 4. Low disk space pre-flight pauses cleanly with clear error
    manager.set_simulated_free_bytes(Some(1024));
    let disk_dl = manager
        .start_download(EnqueueDownloadInput {
            library_id: "default".to_owned(),
            url: format!("http://{addr}/files/release"),
            filename_override: Some("low-disk.bin".to_owned()),
            save_dir: tmp.path().join("Downloads").to_string_lossy().into_owned(),
            category: Some(Category::Others),
            apply_routing: None,
            referrer: None,
            user_agent: None,
            basic_auth_username: None,
            basic_auth_password: None,
            expected_sha256: None,
            max_connections: Some(4),
            priority: None,
            start_paused: false,
            schedule_for_next_window: None,
            scheduled_for: None,
        })
        .await
        .expect("start low disk");
    let disk_done = manager
        .wait_until_idle(&disk_dl.id)
        .await
        .expect("wait low disk");
    assert_eq!(disk_done.status, DownloadStatus::Paused);
    assert!(
        disk_done
            .error_message
            .as_deref()
            .is_some_and(|m| m.contains("Insufficient disk space"))
    );
    manager.set_simulated_free_bytes(None);

    // 5. Headers & Proxy probe support verification
    let probed = manager
        .probe_url(
            &format!("http://{addr}/files/release"),
            RequestHeaders::default(),
        )
        .await
        .expect("probe");
    assert_eq!(probed.filename, "release pack.bin");

    db.shutdown().expect("shutdown");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn large_2gb_transfer_pause_reopen_resume_produces_identical_stream_hash() {
    const TOTAL_2GB: u64 = 2 * 1024 * 1024 * 1024;
    let addr = start_test_server(MockServerState {
        payload_v1: Arc::new(Vec::new()),
        payload_v2: Arc::new(Vec::new()),
        use_v2: Arc::new(AtomicBool::new(false)),
        no_range_payload: Arc::new(Vec::new()),
        transient_attempts: Arc::new(AtomicUsize::new(0)),
        throttle_chunks: Arc::new(AtomicBool::new(false)),
    })
    .await;

    let tmp = TempDir::new().expect("tempdir");
    let cfg = DbConfig {
        db_path: tmp.path().join("dropdock.db"),
        default_downloads_dir: tmp.path().join("Downloads"),
        default_cache_dir: tmp.path().join("Cache"),
    };

    let started = Instant::now();
    let dl_id = {
        let (db, _) = DbHandle::open(cfg.clone()).expect("open db");
        let manager = DownloadManager::new(db.clone(), tokio::runtime::Handle::current());
        let dl = manager
            .start_download(EnqueueDownloadInput {
                library_id: "default".to_owned(),
                url: format!("http://{addr}/large-2gb"),
                filename_override: Some("two_gig_test.bin".to_owned()),
                save_dir: cfg.default_downloads_dir.to_string_lossy().into_owned(),
                category: Some(Category::Others),
                apply_routing: None,
                referrer: None,
                user_agent: None,
                basic_auth_username: None,
                basic_auth_password: None,
                expected_sha256: None,
                max_connections: Some(8),
                priority: None,
                start_paused: false,
                schedule_for_next_window: None,
                scheduled_for: None,
            })
            .await
            .expect("enqueue 2GB");

        // Let workers write at least 128 MiB before pausing & reopening DB
        loop {
            tokio::time::sleep(Duration::from_millis(80)).await;
            if let Ok(Some(cur)) = db.get_download(&dl.id)
                && cur.downloaded_bytes >= 128 * 1024 * 1024
            {
                break;
            }
        }
        manager
            .pause_download(&dl.id)
            .await
            .expect("pause 2GB mid-flight");
        db.shutdown().expect("shutdown mid-flight");
        dl.id
    };

    let (db2, _) = DbHandle::open(cfg.clone()).expect("reopen 2GB");
    let manager2 = DownloadManager::new(db2.clone(), tokio::runtime::Handle::current());
    manager2.resume_download(&dl_id).await.expect("resume 2GB");
    let done = manager2.wait_until_idle(&dl_id).await.expect("finish 2GB");
    let elapsed = started.elapsed();

    assert_eq!(done.status, DownloadStatus::Completed);
    assert_eq!(done.total_bytes, Some(TOTAL_2GB));

    let save_path = PathBuf::from(&done.save_path);
    assert_eq!(
        std::fs::metadata(&save_path).expect("meta").len(),
        TOTAL_2GB
    );

    // Spot-check & full sequential streaming verification across all 2 GiB (without holding 2 GiB in RAM)
    let mut file = std::fs::File::open(&save_path).expect("open 2gb file");
    let mut buf = vec![0u8; 4 * 1024 * 1024];
    let mut cursor: u64 = 0;
    let mut hasher_actual = Sha256::new();
    let mut hasher_expected = Sha256::new();
    loop {
        let n = std::io::Read::read(&mut file, &mut buf).expect("read chunk");
        if n == 0 {
            break;
        }
        let expected_chunk = deterministic_stream_chunk(cursor, n);
        assert_eq!(
            &buf[..n],
            &expected_chunk[..],
            "byte mismatch at offset {cursor}"
        );
        hasher_actual.update(&buf[..n]);
        hasher_expected.update(&expected_chunk[..]);
        cursor += n as u64;
    }
    assert_eq!(cursor, TOTAL_2GB);
    assert_eq!(
        hex::encode(hasher_actual.finalize()),
        hex::encode(hasher_expected.finalize())
    );

    let mb_per_sec = (TOTAL_2GB as f64 / (1024.0 * 1024.0)) / elapsed.as_secs_f64();
    let pid = std::process::id();
    let mem_mib = std::process::Command::new("powershell")
        .args([
            "-NoProfile",
            "-Command",
            &format!("(Get-Process -Id {pid}).PeakWorkingSet64 / 1MB"),
        ])
        .output()
        .ok()
        .and_then(|o| String::from_utf8(o.stdout).ok())
        .map(|s| s.trim().to_owned())
        .unwrap_or_else(|| "unknown".to_owned());
    println!(
        "2 GiB multi-segment pause/resume completed in {:.2}s ({:.1} MiB/s, PeakWorkingSet={} MiB)",
        elapsed.as_secs_f64(),
        mb_per_sec,
        mem_mib
    );
    db2.shutdown().expect("shutdown");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn queue_concurrency_priority_routing_and_manual_integrity_checks() {
    let payload_v1 = Arc::new(deterministic_bytes(2 * 1024 * 1024 + 123, 77));
    let expected_sha = sha256_hex(&payload_v1);
    let addr = start_test_server(MockServerState {
        payload_v1: payload_v1.clone(),
        payload_v2: payload_v1,
        use_v2: Arc::new(AtomicBool::new(false)),
        no_range_payload: Arc::new(Vec::new()),
        transient_attempts: Arc::new(AtomicUsize::new(0)),
        throttle_chunks: Arc::new(AtomicBool::new(false)),
    })
    .await;

    let tmp = TempDir::new().expect("tempdir");
    let (_cfg, db, manager) = open_test_env(&tmp);

    // Restrict simultaneous_downloads = 1 and apply a routing rule for .bin files
    let routed_dir = tmp.path().join("RoutedBins");
    db.upsert_rule(engine::RoutingRule {
        id: "rule-bin".to_owned(),
        name: "Binary Vault".to_owned(),
        enabled: true,
        priority: 0,
        condition_type: engine::RuleConditionType::Extension,
        pattern: ".bin".to_owned(),
        min_size_bytes: None,
        max_size_bytes: None,
        target_category: Category::Applications,
        target_dir: routed_dir.to_string_lossy().into_owned(),
        created_at: 1,
        updated_at: 1,
    })
    .expect("save rule");

    let mut settings = db.get_settings().expect("get settings");
    settings.simultaneous_downloads = 1;
    settings.total_connections = 8;
    let saved = db.update_settings(settings).expect("update settings");
    manager.apply_live_settings(&saved).await;

    // Enqueue a scheduled item first -> must stay Scheduled until start_queue_now
    let scheduled = manager
        .start_download(EnqueueDownloadInput {
            library_id: "default".to_owned(),
            url: format!("http://{addr}/files/release"),
            filename_override: Some("scheduled-app.bin".to_owned()),
            save_dir: tmp.path().join("Downloads").to_string_lossy().into_owned(),
            category: None,
            apply_routing: Some(true),
            referrer: None,
            user_agent: None,
            basic_auth_username: None,
            basic_auth_password: None,
            expected_sha256: None,
            max_connections: Some(4),
            priority: Some(5),
            start_paused: false,
            schedule_for_next_window: Some(true),
            scheduled_for: None,
        })
        .await
        .expect("enqueue scheduled");
    assert_eq!(scheduled.status, DownloadStatus::Scheduled);
    assert_eq!(scheduled.category, Category::Applications);
    assert!(scheduled.save_path.contains("RoutedBins"));

    manager.start_queue_now().await.expect("start queue now");
    loop {
        tokio::time::sleep(Duration::from_millis(50)).await;
        if let Ok(Some(cur)) = db.get_download(&scheduled.id)
            && cur.status == DownloadStatus::Completed
        {
            break;
        }
    }

    let report = manager
        .verify_download_checksum(
            &scheduled.id,
            engine::ChecksumAlgorithm::Sha256,
            Some(expected_sha.clone()),
        )
        .await
        .expect("manual verify sha256");
    assert_eq!(report.matches, Some(true));
    assert_eq!(report.integrity_status, IntegrityStatus::Sha256Verified);

    let updated = db
        .get_download(&scheduled.id)
        .expect("fetch updated")
        .expect("exists");
    assert_eq!(updated.integrity_status, IntegrityStatus::Sha256Verified);

    // Test Tahap 7 cleanup & redownload workflow on live manager + SQLite
    let paused_item = manager
        .start_download(EnqueueDownloadInput {
            library_id: "default".to_owned(),
            url: format!("http://{addr}/files/release"),
            filename_override: Some("paused-clean.bin".to_owned()),
            save_dir: tmp.path().join("Downloads").to_string_lossy().into_owned(),
            category: Some(Category::Others),
            apply_routing: Some(false),
            referrer: None,
            user_agent: None,
            basic_auth_username: None,
            basic_auth_password: None,
            expected_sha256: None,
            max_connections: Some(2),
            priority: Some(0),
            start_paused: true,
            schedule_for_next_window: Some(false),
            scheduled_for: None,
        })
        .await
        .expect("enqueue paused item");
    assert_eq!(paused_item.status, DownloadStatus::Paused);

    let cleared_paused = manager
        .clear_paused_downloads(Some("default"))
        .await
        .expect("clear paused");
    assert_eq!(cleared_paused, 1);

    let redownloaded = manager
        .redownload_item(&scheduled.id)
        .await
        .expect("redownload completed item");
    assert_ne!(redownloaded.id, scheduled.id);
    assert_eq!(redownloaded.filename, scheduled.filename);

    let removed_redownload = manager
        .remove_downloads(vec![redownloaded.id], false, false)
        .await
        .expect("remove redownload");
    assert_eq!(removed_redownload, 1);

    let cleared_completed = manager
        .clear_completed_downloads(Some("default"))
        .await
        .expect("clear completed");
    assert_eq!(cleared_completed, 1);

    // File on disk must remain intact after Clear History / Clear Completed
    assert!(Path::new(&updated.save_path).exists());

    db.shutdown().expect("shutdown");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn rejects_html_webpage_redirect_for_archive_and_supports_32_connections() {
    let payload_32 = Arc::new(deterministic_bytes(34 * 1024 * 1024, 123));
    let expected_sha = sha256_hex(&payload_32);
    let addr = start_test_server(MockServerState {
        payload_v1: payload_32.clone(),
        payload_v2: payload_32,
        use_v2: Arc::new(AtomicBool::new(false)),
        no_range_payload: Arc::new(Vec::new()),
        transient_attempts: Arc::new(AtomicUsize::new(0)),
        throttle_chunks: Arc::new(AtomicBool::new(false)),
    })
    .await;

    let tmp = TempDir::new().expect("tempdir");
    let (_cfg, db, manager) = open_test_env(&tmp);

    // 1. Archive URL redirecting to an HTML webpage must fail with clear diagnostic instead of saving HTML/TXT
    let html_probe = manager
        .probe_url(
            &format!("http://{addr}/download/web/e6d88f8a/Illstrator.7z"),
            RequestHeaders::default(),
        )
        .await
        .expect("probe returns metadata with warning");
    assert!(html_probe.warning.is_some());

    let html_dl = manager
        .start_download(EnqueueDownloadInput {
            library_id: "default".to_owned(),
            url: format!("http://{addr}/download/web/e6d88f8a/Illstrator.7z"),
            filename_override: None,
            save_dir: tmp.path().join("Downloads").to_string_lossy().into_owned(),
            category: Some(Category::Compressed),
            apply_routing: None,
            referrer: None,
            user_agent: None,
            basic_auth_username: None,
            basic_auth_password: None,
            expected_sha256: None,
            max_connections: Some(8),
            priority: None,
            start_paused: false,
            schedule_for_next_window: None,
            scheduled_for: None,
        })
        .await
        .expect("enqueue");
    let html_done = manager
        .wait_until_idle(&html_dl.id)
        .await
        .expect("wait html");
    assert_eq!(html_done.status, DownloadStatus::Failed);
    assert!(
        html_done
            .error_message
            .as_deref()
            .is_some_and(|m| m.contains("text/html") && m.contains(".7z"))
    );

    // 2. 32 connections per download succeeds cleanly with 32 segments when total_connections >= 32
    let mut settings = db.get_settings().expect("get settings");
    settings.connections_per_download = 32;
    settings.total_connections = 32;
    let saved = db.update_settings(settings).expect("update settings");
    manager.apply_live_settings(&saved).await;

    let dl32 = manager
        .start_download(EnqueueDownloadInput {
            library_id: "default".to_owned(),
            url: format!("http://{addr}/files/release"),
            filename_override: Some("pack32.7z".to_owned()),
            save_dir: tmp.path().join("Downloads").to_string_lossy().into_owned(),
            category: Some(Category::Compressed),
            apply_routing: None,
            referrer: None,
            user_agent: None,
            basic_auth_username: None,
            basic_auth_password: None,
            expected_sha256: Some(expected_sha.clone()),
            max_connections: Some(32),
            priority: None,
            start_paused: false,
            schedule_for_next_window: None,
            scheduled_for: None,
        })
        .await
        .expect("enqueue 32");
    let done32 = manager.wait_until_idle(&dl32.id).await.expect("wait 32");
    assert_eq!(done32.status, DownloadStatus::Completed);
    assert_eq!(sha256_file(Path::new(&done32.save_path)), expected_sha);
    let segs32 = db.list_segments(&dl32.id).expect("segments");
    assert_eq!(segs32.len(), 32);

    db.shutdown().expect("shutdown");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn refresh_download_url_replaces_expired_link_and_completes_resumable_transfer() {
    let payload_v1 = Arc::new(deterministic_bytes(8 * 1024 * 1024, 999));
    let expected_sha = sha256_hex(&payload_v1);
    let addr = start_test_server(MockServerState {
        payload_v1: payload_v1.clone(),
        payload_v2: payload_v1,
        use_v2: Arc::new(AtomicBool::new(false)),
        no_range_payload: Arc::new(Vec::new()),
        transient_attempts: Arc::new(AtomicUsize::new(0)),
        throttle_chunks: Arc::new(AtomicBool::new(false)),
    })
    .await;

    let tmp = TempDir::new().expect("tempdir");
    let (_cfg, db, manager) = open_test_env(&tmp);

    // Enqueue initially pointing at a dead/expired URL (/missing returns 404)
    let dead_dl = manager
        .start_download(EnqueueDownloadInput {
            library_id: "default".to_owned(),
            url: format!("http://{addr}/missing"),
            filename_override: Some("refreshed-bundle.bin".to_owned()),
            save_dir: tmp.path().join("Downloads").to_string_lossy().into_owned(),
            category: Some(Category::Others),
            apply_routing: None,
            referrer: None,
            user_agent: None,
            basic_auth_username: None,
            basic_auth_password: None,
            expected_sha256: Some(expected_sha.clone()),
            max_connections: Some(4),
            priority: None,
            start_paused: false,
            schedule_for_next_window: None,
            scheduled_for: None,
        })
        .await
        .expect("enqueue dead url");

    let failed = manager
        .wait_until_idle(&dead_dl.id)
        .await
        .expect("wait failed");
    assert_eq!(failed.status, DownloadStatus::Failed);

    // Refresh expired URL to working mirror and resume
    let updated = manager
        .refresh_download_url(&dead_dl.id, format!("http://{addr}/files/release"), true)
        .await
        .expect("refresh url");
    assert_eq!(updated.url, format!("http://{addr}/files/release"));

    let completed = manager
        .wait_until_idle(&dead_dl.id)
        .await
        .expect("wait completed");
    assert_eq!(completed.status, DownloadStatus::Completed);
    assert_eq!(sha256_file(Path::new(&completed.save_path)), expected_sha);

    db.shutdown().expect("shutdown");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn active_range_download_reports_live_active_connections_and_segments() {
    let payload_v1 = Arc::new(deterministic_bytes(2 * 1024 * 1024, 515));
    let expected_sha = sha256_hex(&payload_v1);
    let addr = start_test_server(MockServerState {
        payload_v1: payload_v1.clone(),
        payload_v2: payload_v1,
        use_v2: Arc::new(AtomicBool::new(false)),
        no_range_payload: Arc::new(Vec::new()),
        transient_attempts: Arc::new(AtomicUsize::new(0)),
        throttle_chunks: Arc::new(AtomicBool::new(true)),
    })
    .await;

    let tmp = TempDir::new().expect("tempdir");
    let (_cfg, db, manager) = open_test_env(&tmp);

    let dl = manager
        .start_download(EnqueueDownloadInput {
            library_id: "default".to_owned(),
            url: format!("http://{addr}/files/release"),
            filename_override: Some("live-connections.bin".to_owned()),
            save_dir: tmp.path().join("Downloads").to_string_lossy().into_owned(),
            category: Some(Category::Others),
            apply_routing: None,
            referrer: None,
            user_agent: None,
            basic_auth_username: None,
            basic_auth_password: None,
            expected_sha256: Some(expected_sha.clone()),
            max_connections: Some(8),
            priority: None,
            start_paused: false,
            schedule_for_next_window: None,
            scheduled_for: None,
        })
        .await
        .expect("enqueue active connections test");

    let mut observed_active_connections = 0_u32;
    let mut observed_active_segments = 0_usize;
    let deadline = tokio::time::Instant::now() + Duration::from_secs(10);

    while tokio::time::Instant::now() < deadline {
        let snap = db.build_snapshot().expect("snapshot");
        let segs = db.list_segments(&dl.id).expect("segments");
        let active_segs = segs
            .iter()
            .filter(|s| s.status == SegmentStatus::Active)
            .count();
        if snap.active_connections > 0 {
            observed_active_connections = observed_active_connections.max(snap.active_connections);
            observed_active_segments = observed_active_segments.max(active_segs);
            break;
        }
        if snap
            .downloads
            .iter()
            .any(|item| item.id == dl.id && item.status == DownloadStatus::Completed)
        {
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }

    let done = manager.wait_until_idle(&dl.id).await.expect("wait idle");
    assert_eq!(done.status, DownloadStatus::Completed);
    assert_eq!(sha256_file(Path::new(&done.save_path)), expected_sha);
    assert!(
        observed_active_connections > 0,
        "expected snapshot.active_connections > 0 during multi-segment download, got {observed_active_connections}"
    );
    assert!(
        observed_active_segments > 0,
        "expected at least one SegmentStatus::Active during download, got {observed_active_segments}"
    );

    db.shutdown().expect("shutdown");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn backs_down_gracefully_on_http_403_max_concurrent_downloads() {
    use axum::http::HeaderValue;
    use std::sync::atomic::Ordering;

    struct ActiveConnGuard(Arc<AtomicUsize>);
    impl Drop for ActiveConnGuard {
        fn drop(&mut self) {
            self.0.fetch_sub(1, Ordering::AcqRel);
        }
    }

    let payload = Arc::new(deterministic_bytes(6 * 1024 * 1024 + 513, 73));
    let expected_sha = sha256_hex(&payload);
    let open_streams = Arc::new(AtomicUsize::new(0));
    let rejected_403_count = Arc::new(AtomicUsize::new(0));

    let payload_for_route = payload.clone();
    let open_for_route = open_streams.clone();
    let rejected_for_route = rejected_403_count.clone();

    let app = Router::new().route(
        "/api/file/capped",
        get(move |method: axum::http::Method, headers: HeaderMap| {
            let payload = payload_for_route.clone();
            let open_streams = open_for_route.clone();
            let rejected_403 = rejected_for_route.clone();
            async move {
                let total = payload.len();
                if method == axum::http::Method::HEAD {
                    let mut h = HeaderMap::new();
                    h.insert(header::ACCEPT_RANGES, HeaderValue::from_static("bytes"));
                    h.insert(header::CONTENT_TYPE, HeaderValue::from_static("video/mp4"));
                    h.insert(
                        header::CONTENT_LENGTH,
                        HeaderValue::from_str(&total.to_string()).unwrap(),
                    );
                    h.insert(
                        header::CONTENT_DISPOSITION,
                        HeaderValue::from_static("attachment; filename=pixeldrain-sample.mp4"),
                    );
                    return (StatusCode::OK, h, Body::empty()).into_response();
                }

                let cur = open_streams.fetch_add(1, Ordering::AcqRel) + 1;
                if cur > 4 {
                    open_streams.fetch_sub(1, Ordering::AcqRel);
                    rejected_403.fetch_add(1, Ordering::Relaxed);
                    return (
                        StatusCode::FORBIDDEN,
                        [(header::CONTENT_TYPE, "application/json")],
                        r#"{"success":false,"value":"max_concurrent_downloads","message":"You have reached the maximum number of open download connections for free/anonymous accounts."}"#,
                    )
                        .into_response();
                }

                let (start, end) = parse_range_header(&headers, total).unwrap_or((0, total - 1));
                let slice = payload[start..=end].to_vec();
                let mut h = HeaderMap::new();
                h.insert(header::ACCEPT_RANGES, HeaderValue::from_static("bytes"));
                h.insert(header::CONTENT_TYPE, HeaderValue::from_static("video/mp4"));
                h.insert(
                    header::CONTENT_LENGTH,
                    HeaderValue::from_str(&slice.len().to_string()).unwrap(),
                );
                h.insert(
                    header::CONTENT_RANGE,
                    HeaderValue::from_str(&format!("bytes {start}-{end}/{total}")).unwrap(),
                );

                let guard = ActiveConnGuard(open_streams.clone());
                let body_stream = futures_util::stream::unfold(
                    (slice, 0usize, guard),
                    |(buf, offset, guard)| async move {
                        if offset >= buf.len() {
                            drop(guard);
                            return None;
                        }
                        tokio::time::sleep(Duration::from_millis(8)).await;
                        let next = (offset + 64 * 1024).min(buf.len());
                        let chunk = Bytes::copy_from_slice(&buf[offset..next]);
                        Some((Ok::<Bytes, std::io::Error>(chunk), (buf, next, guard)))
                    },
                );
                (StatusCode::PARTIAL_CONTENT, h, Body::from_stream(body_stream)).into_response()
            }
        }),
    );

    let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
    let addr = listener.local_addr().expect("addr");
    tokio::spawn(async move {
        let _ = axum::serve(listener, app).await;
    });

    let tmp = TempDir::new().expect("tempdir");
    let (_cfg, db, manager) = open_test_env(&tmp);
    let dl = manager
        .start_download(EnqueueDownloadInput {
            library_id: "default".to_owned(),
            url: format!("http://{addr}/api/file/capped?download"),
            filename_override: None,
            save_dir: tmp.path().join("Downloads").to_string_lossy().into_owned(),
            category: Some(Category::Media),
            apply_routing: None,
            referrer: None,
            user_agent: None,
            basic_auth_username: None,
            basic_auth_password: None,
            expected_sha256: Some(expected_sha.clone()),
            max_connections: Some(16),
            priority: None,
            start_paused: false,
            schedule_for_next_window: None,
            scheduled_for: None,
        })
        .await
        .expect("enqueue capped download");

    let finished = manager.wait_until_idle(&dl.id).await.expect("wait idle");
    assert_eq!(
        finished.status,
        DownloadStatus::Completed,
        "download failed instead of backing down concurrency: {:?}",
        finished.error_message
    );
    assert_eq!(sha256_file(Path::new(&finished.save_path)), expected_sha);
    assert!(
        rejected_403_count.load(Ordering::Relaxed) > 0,
        "test server must have returned at least one 403 max_concurrent_downloads"
    );

    db.shutdown().expect("shutdown");
}
