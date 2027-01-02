use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use sha2::{Digest, Sha256};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

#[tokio::main]
async fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let get_arg = |flag: &str| -> Option<String> {
        args.iter()
            .position(|a| a == flag)
            .and_then(|i| args.get(i + 1))
            .cloned()
    };

    let size_mb: usize = get_arg("--size-mb")
        .and_then(|s| s.parse().ok())
        .unwrap_or(64);
    let port: u16 = get_arg("--port")
        .and_then(|s| s.parse().ok())
        .unwrap_or(18080);
    let max_conns: usize = get_arg("--max-conns")
        .and_then(|s| s.parse().ok())
        .unwrap_or(0);
    let per_conn_mbps: f64 = get_arg("--throttle-mbps")
        .and_then(|s| s.parse().ok())
        .unwrap_or(0.0);

    let total_bytes = size_mb * 1024 * 1024;
    let payload: Vec<u8> = (0..total_bytes)
        .map(|i| ((i.wrapping_mul(131).wrapping_add(7)) & 0xFF) as u8)
        .collect();
    let sha256 = hex::encode(Sha256::digest(&payload));
    let data = Arc::new(payload);
    let active = Arc::new(AtomicUsize::new(0));

    let listener = TcpListener::bind(("127.0.0.1", port))
        .await
        .expect("bind bench server");
    println!("BENCH_URL=http://127.0.0.1:{port}/payload.bin");
    println!("BENCH_BYTES={total_bytes}");
    println!("BENCH_SHA256={sha256}");

    loop {
        let Ok((mut sock, _)) = listener.accept().await else {
            break;
        };
        let data = data.clone();
        let active = active.clone();
        tokio::spawn(async move {
            let mut req_buf = vec![0u8; 4096];
            let n = match sock.read(&mut req_buf).await {
                Ok(n) if n > 0 => n,
                _ => return,
            };
            let req = String::from_utf8_lossy(&req_buf[..n]);
            let is_head = req.starts_with("HEAD ");
            let range = req.lines().find_map(|line| {
                let lower = line.to_ascii_lowercase();
                lower.strip_prefix("range: bytes=").map(|v| {
                    let (a, b) = v.trim().split_once('-').unwrap_or(("0", ""));
                    (a.parse::<usize>().unwrap_or(0), b.parse::<usize>().ok())
                })
            });

            if is_head {
                let hdr = format!(
                    "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nAccept-Ranges: bytes\r\nConnection: close\r\n\r\n",
                    data.len()
                );
                let _ = sock.write_all(hdr.as_bytes()).await;
                return;
            }

            let cur = active.fetch_add(1, Ordering::AcqRel) + 1;
            if max_conns > 0 && cur > max_conns {
                active.fetch_sub(1, Ordering::AcqRel);
                let body = b"too many connections";
                let hdr = format!(
                    "HTTP/1.1 503 Service Unavailable\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    body.len()
                );
                let _ = sock.write_all(hdr.as_bytes()).await;
                let _ = sock.write_all(body).await;
                return;
            }

            let (start, end) = match range {
                Some((s, e)) => (s.min(data.len().saturating_sub(1)), e.unwrap_or(data.len() - 1).min(data.len() - 1)),
                None => (0, data.len() - 1),
            };
            let slice = &data[start..=end];
            let hdr = if range.is_some() {
                format!(
                    "HTTP/1.1 206 Partial Content\r\nContent-Range: bytes {start}-{end}/{}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    data.len(),
                    slice.len()
                )
            } else {
                format!(
                    "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nAccept-Ranges: bytes\r\nConnection: close\r\n\r\n",
                    slice.len()
                )
            };
            if sock.write_all(hdr.as_bytes()).await.is_ok() {
                let chunk_size = 64 * 1024;
                let started = Instant::now();
                let mut sent: usize = 0;
                for chunk in slice.chunks(chunk_size) {
                    if sock.write_all(chunk).await.is_err() {
                        break;
                    }
                    sent += chunk.len();
                    if per_conn_mbps > 0.0 {
                        let target_secs = (sent as f64) / (per_conn_mbps * 1024.0 * 1024.0);
                        let elapsed = started.elapsed().as_secs_f64();
                        if target_secs > elapsed {
                            tokio::time::sleep(Duration::from_secs_f64(target_secs - elapsed)).await;
                        }
                    }
                }
            }
            active.fetch_sub(1, Ordering::AcqRel);
        });
    }
}
