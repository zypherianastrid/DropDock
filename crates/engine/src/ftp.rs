use std::pin::Pin;
use std::sync::Arc;
use std::task::{Context, Poll};
use std::time::Duration;

use percent_encoding::percent_decode_str;
use tokio::io::{AsyncBufReadExt, AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt, BufReader, ReadBuf};
use tokio::net::TcpStream;
use tokio::time::timeout;
use tokio_native_tls::{TlsConnector, TlsStream};
use tokio_util::sync::CancellationToken;
use url::Url;

use crate::error::EngineError;
use crate::filename::resolve_download_filename;
use crate::limiter::SpeedLimitCoordinator;
use crate::probe::{ProbeMetadata, TransferFailure};
use crate::writer::PositionalWriter;

const FTP_IO_TIMEOUT: Duration = Duration::from_secs(20);
const FTP_CHUNK_SIZE: usize = 64 * 1024;

/// Unified async stream over plain TCP or TLS-encrypted FTP connections.
enum FtpStream {
    Plain(TcpStream),
    Tls(TlsStream<TcpStream>),
}

impl AsyncRead for FtpStream {
    fn poll_read(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &mut ReadBuf<'_>,
    ) -> Poll<std::io::Result<()>> {
        match &mut *self {
            Self::Plain(s) => Pin::new(s).poll_read(cx, buf),
            Self::Tls(s) => Pin::new(s).poll_read(cx, buf),
        }
    }
}

impl AsyncWrite for FtpStream {
    fn poll_write(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &[u8],
    ) -> Poll<std::io::Result<usize>> {
        match &mut *self {
            Self::Plain(s) => Pin::new(s).poll_write(cx, buf),
            Self::Tls(s) => Pin::new(s).poll_write(cx, buf),
        }
    }

    fn poll_flush(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<std::io::Result<()>> {
        match &mut *self {
            Self::Plain(s) => Pin::new(s).poll_flush(cx),
            Self::Tls(s) => Pin::new(s).poll_flush(cx),
        }
    }

    fn poll_shutdown(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<std::io::Result<()>> {
        match &mut *self {
            Self::Plain(s) => Pin::new(s).poll_shutdown(cx),
            Self::Tls(s) => Pin::new(s).poll_shutdown(cx),
        }
    }
}

/// Parsed FTP/FTPS target coordinates and credentials.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FtpTarget {
    pub host: String,
    pub port: u16,
    pub use_tls: bool,
    pub implicit_tls: bool,
    pub username: String,
    pub password: String,
    pub remote_path: String,
    pub filename: String,
}

/// Returns `true` when `raw_url` uses `ftp://` or `ftps://`.
pub fn is_ftp_url(raw_url: &str) -> bool {
    let lower = raw_url.trim().to_ascii_lowercase();
    lower.starts_with("ftp://") || lower.starts_with("ftps://")
}

/// Parses an `ftp://` or `ftps://` URL into connection and authentication parameters.
pub fn parse_ftp_url(raw_url: &str) -> Result<FtpTarget, EngineError> {
    parse_ftp_url_with_options(raw_url, false)
}

/// Parses an `ftp://` or `ftps://` directory URL, allowing `/` as a valid root path.
pub fn parse_ftp_dir_url(raw_url: &str) -> Result<FtpTarget, EngineError> {
    parse_ftp_url_with_options(raw_url, true)
}

fn parse_ftp_url_with_options(raw_url: &str, allow_root: bool) -> Result<FtpTarget, EngineError> {
    let parsed = Url::parse(raw_url.trim())
        .map_err(|err| EngineError::InvalidInput(format!("invalid FTP URL: {err}")))?;
    let scheme = parsed.scheme().to_ascii_lowercase();
    if scheme != "ftp" && scheme != "ftps" {
        return Err(EngineError::InvalidInput(
            "expected ftp:// or ftps:// URL".to_owned(),
        ));
    }
    let host = parsed
        .host_str()
        .filter(|h| !h.is_empty())
        .ok_or_else(|| EngineError::InvalidInput("FTP URL is missing host".to_owned()))?
        .to_owned();
    let use_tls = scheme == "ftps";
    let port = parsed.port().unwrap_or(if use_tls { 21 } else { 21 });
    let implicit_tls = use_tls && port == 990;

    let username = if parsed.username().is_empty() {
        "anonymous".to_owned()
    } else {
        percent_decode_str(parsed.username())
            .decode_utf8_lossy()
            .into_owned()
    };
    let password = match parsed.password() {
        Some(pass) => percent_decode_str(pass).decode_utf8_lossy().into_owned(),
        None => "dropdock@local".to_owned(),
    };

    let decoded_path = percent_decode_str(parsed.path())
        .decode_utf8_lossy()
        .into_owned();
    let remote_path = if decoded_path.is_empty() {
        "/".to_owned()
    } else {
        decoded_path
    };
    if !allow_root && remote_path == "/" {
        return Err(EngineError::InvalidInput(
            "FTP URL must point to a file path".to_owned(),
        ));
    }
    let filename = resolve_download_filename(&parsed, None, None);

    Ok(FtpTarget {
        host,
        port,
        use_tls,
        implicit_tls,
        username,
        password,
        remote_path,
        filename,
    })
}

fn tls_connector() -> Result<TlsConnector, EngineError> {
    let connector = native_tls::TlsConnector::builder()
        .build()
        .map_err(|err| EngineError::Io(format!("failed to initialize TLS connector: {err}")))?;
    Ok(TlsConnector::from(connector))
}

struct FtpControl {
    reader: BufReader<FtpStream>,
    target: FtpTarget,
}

impl FtpControl {
    async fn connect(target: FtpTarget) -> Result<Self, EngineError> {
        let addr = format!("{}:{}", target.host, target.port);
        let tcp = timeout(FTP_IO_TIMEOUT, TcpStream::connect(&addr))
            .await
            .map_err(|_| EngineError::Io(format!("FTP connect timeout to {addr}")))?
            .map_err(|err| EngineError::Io(format!("FTP connect failed to {addr}: {err}")))?;

        let stream = if target.implicit_tls {
            let connector = tls_connector()?;
            let tls = timeout(FTP_IO_TIMEOUT, connector.connect(&target.host, tcp))
                .await
                .map_err(|_| EngineError::Io("FTPS implicit TLS handshake timeout".to_owned()))?
                .map_err(|err| EngineError::Io(format!("FTPS implicit TLS handshake failed: {err}")))?;
            FtpStream::Tls(tls)
        } else {
            FtpStream::Plain(tcp)
        };

        let mut ctl = Self {
            reader: BufReader::new(stream),
            target,
        };
        let (code, msg) = ctl.read_response().await?;
        if code != 220 {
            return Err(EngineError::Io(format!("FTP greeting rejected ({code}): {msg}")));
        }

        if ctl.target.use_tls && !ctl.target.implicit_tls {
            let (auth_code, auth_msg) = ctl.command("AUTH TLS").await?;
            if auth_code != 234 {
                return Err(EngineError::Io(format!(
                    "FTPS AUTH TLS rejected ({auth_code}): {auth_msg}"
                )));
            }
            let inner = ctl.reader.into_inner();
            let tcp = match inner {
                FtpStream::Plain(t) => t,
                FtpStream::Tls(_) => unreachable!(),
            };
            let connector = tls_connector()?;
            let tls = timeout(FTP_IO_TIMEOUT, connector.connect(&ctl.target.host, tcp))
                .await
                .map_err(|_| EngineError::Io("FTPS AUTH TLS handshake timeout".to_owned()))?
                .map_err(|err| EngineError::Io(format!("FTPS AUTH TLS handshake failed: {err}")))?;
            ctl.reader = BufReader::new(FtpStream::Tls(tls));
        }

        let (user_code, user_msg) = ctl.command(&format!("USER {}", ctl.target.username)).await?;
        if user_code == 331 {
            let (pass_code, pass_msg) = ctl.command(&format!("PASS {}", ctl.target.password)).await?;
            if pass_code != 230 && pass_code != 202 {
                return Err(EngineError::InvalidInput(format!(
                    "FTP authentication failed ({pass_code}): {pass_msg}"
                )));
            }
        } else if user_code != 230 && user_code != 202 {
            return Err(EngineError::InvalidInput(format!(
                "FTP USER rejected ({user_code}): {user_msg}"
            )));
        }

        if ctl.target.use_tls {
            let _ = ctl.command("PBSZ 0").await;
            let (prot_code, prot_msg) = ctl.command("PROT P").await?;
            if prot_code != 200 {
                return Err(EngineError::Io(format!(
                    "FTPS PROT P rejected ({prot_code}): {prot_msg}"
                )));
            }
        }

        let (type_code, type_msg) = ctl.command("TYPE I").await?;
        if type_code != 200 {
            return Err(EngineError::Io(format!(
                "FTP TYPE I rejected ({type_code}): {type_msg}"
            )));
        }

        Ok(ctl)
    }

    async fn read_response(&mut self) -> Result<(u16, String), EngineError> {
        let mut first_line = String::new();
        let read_bytes = timeout(FTP_IO_TIMEOUT, self.reader.read_line(&mut first_line))
            .await
            .map_err(|_| EngineError::Io("FTP control read timeout".to_owned()))?
            .map_err(|err| EngineError::Io(format!("FTP control read error: {err}")))?;
        if read_bytes == 0 {
            return Err(EngineError::Io("FTP control connection closed unexpectedly".to_owned()));
        }

        let trimmed = first_line.trim_end_matches(&['\r', '\n'][..]);
        if trimmed.len() < 3 {
            return Err(EngineError::Io(format!("malformed FTP response: {trimmed}")));
        }
        let code: u16 = trimmed[..3]
            .parse()
            .map_err(|_| EngineError::Io(format!("invalid FTP status code: {trimmed}")))?;

        let mut lines = vec![trimmed.to_owned()];
        if trimmed.as_bytes().get(3) == Some(&b'-') {
            let end_prefix = format!("{code:03} ");
            loop {
                let mut next = String::new();
                let n = timeout(FTP_IO_TIMEOUT, self.reader.read_line(&mut next))
                    .await
                    .map_err(|_| EngineError::Io("FTP multiline read timeout".to_owned()))?
                    .map_err(|err| EngineError::Io(format!("FTP multiline read error: {err}")))?;
                if n == 0 {
                    break;
                }
                let next_trimmed = next.trim_end_matches(&['\r', '\n'][..]);
                lines.push(next_trimmed.to_owned());
                if next_trimmed.starts_with(&end_prefix) {
                    break;
                }
            }
        }

        Ok((code, lines.join("\n")))
    }

    async fn command(&mut self, cmd: &str) -> Result<(u16, String), EngineError> {
        let line = format!("{cmd}\r\n");
        timeout(FTP_IO_TIMEOUT, self.reader.get_mut().write_all(line.as_bytes()))
            .await
            .map_err(|_| EngineError::Io(format!("FTP write timeout for {cmd}")))?
            .map_err(|err| EngineError::Io(format!("FTP write error for {cmd}: {err}")))?;
        timeout(FTP_IO_TIMEOUT, self.reader.get_mut().flush())
            .await
            .map_err(|_| EngineError::Io("FTP flush timeout".to_owned()))?
            .map_err(|err| EngineError::Io(format!("FTP flush error: {err}")))?;
        self.read_response().await
    }

    async fn open_data_stream(&mut self) -> Result<FtpStream, EngineError> {
        let data_port = {
            let (epsv_code, epsv_msg) = self.command("EPSV").await?;
            if epsv_code == 229 {
                parse_epsv_port(&epsv_msg)?
            } else {
                let (pasv_code, pasv_msg) = self.command("PASV").await?;
                if pasv_code != 227 {
                    return Err(EngineError::Io(format!(
                        "FTP passive mode failed ({pasv_code}): {pasv_msg}"
                    )));
                }
                parse_pasv_port(&pasv_msg)?
            }
        };

        let data_addr = format!("{}:{}", self.target.host, data_port);
        let tcp = timeout(FTP_IO_TIMEOUT, TcpStream::connect(&data_addr))
            .await
            .map_err(|_| EngineError::Io(format!("FTP data connect timeout to {data_addr}")))?
            .map_err(|err| EngineError::Io(format!("FTP data connect failed to {data_addr}: {err}")))?;

        if self.target.use_tls {
            let connector = tls_connector()?;
            let tls = timeout(FTP_IO_TIMEOUT, connector.connect(&self.target.host, tcp))
                .await
                .map_err(|_| EngineError::Io("FTPS data TLS handshake timeout".to_owned()))?
                .map_err(|err| EngineError::Io(format!("FTPS data TLS handshake failed: {err}")))?;
            Ok(FtpStream::Tls(tls))
        } else {
            Ok(FtpStream::Plain(tcp))
        }
    }

    async fn quit(mut self) {
        let _ = self.command("QUIT").await;
    }
}

/// Parses an FTP `229 Entering Extended Passive Mode (|||port|)` response.
pub fn parse_epsv_port(msg: &str) -> Result<u16, EngineError> {
    let start = msg
        .find('(')
        .ok_or_else(|| EngineError::Io(format!("invalid EPSV response: {msg}")))?;
    let end = msg[start + 1..]
        .find(')')
        .ok_or_else(|| EngineError::Io(format!("invalid EPSV response: {msg}")))?;
    let inner = &msg[start + 1..start + 1 + end];
    let delim = inner
        .chars()
        .next()
        .ok_or_else(|| EngineError::Io(format!("empty EPSV payload: {msg}")))?;
    let parts: Vec<&str> = inner.split(delim).collect();
    let port_str = parts
        .get(3)
        .copied()
        .ok_or_else(|| EngineError::Io(format!("missing port in EPSV response: {msg}")))?;
    port_str
        .trim()
        .parse::<u16>()
        .map_err(|_| EngineError::Io(format!("invalid EPSV port '{port_str}'")))
}

/// Parses an FTP `227 Entering Passive Mode (h1,h2,h3,h4,p1,p2)` response and returns the port.
pub fn parse_pasv_port(msg: &str) -> Result<u16, EngineError> {
    let start = msg
        .find('(')
        .ok_or_else(|| EngineError::Io(format!("invalid PASV response: {msg}")))?;
    let end = msg[start + 1..]
        .find(')')
        .ok_or_else(|| EngineError::Io(format!("invalid PASV response: {msg}")))?;
    let inner = &msg[start + 1..start + 1 + end];
    let nums: Vec<u16> = inner
        .split(',')
        .filter_map(|s| s.trim().parse::<u16>().ok())
        .collect();
    if nums.len() < 6 {
        return Err(EngineError::Io(format!("malformed PASV tuple: {msg}")));
    }
    Ok(nums[4] * 256 + nums[5])
}

/// Probes an `ftp://` or `ftps://` URL for file size, modification timestamp, and `REST` resumability.
pub async fn probe_ftp_url(raw_url: &str) -> Result<ProbeMetadata, EngineError> {
    let target = parse_ftp_url(raw_url)?;
    let mut ctl = FtpControl::connect(target.clone()).await?;

    let total_bytes = match ctl.command(&format!("SIZE {}", target.remote_path)).await {
        Ok((213, msg)) => msg
            .split_whitespace()
            .nth(1)
            .and_then(|v| v.parse::<u64>().ok()),
        _ => None,
    };

    let last_modified = match ctl.command(&format!("MDTM {}", target.remote_path)).await {
        Ok((213, msg)) => msg.split_whitespace().nth(1).map(str::to_owned),
        _ => None,
    };

    let resumable = match ctl.command("REST 0").await {
        Ok((350, _)) => true,
        _ => false,
    };

    ctl.quit().await;

    Ok(ProbeMetadata {
        final_url: raw_url.trim().to_owned(),
        filename: target.filename,
        total_bytes,
        resumable,
        etag: None,
        last_modified,
        content_type: None,
        header_sha256: None,
        warning: None,
    })
}

/// Lists raw `LIST` entries for an `ftp://` or `ftps://` directory URL.
pub async fn list_ftp_directory(raw_url: &str) -> Result<Vec<String>, EngineError> {
    let target = parse_ftp_dir_url(raw_url)?;
    let mut ctl = FtpControl::connect(target.clone()).await?;
    let mut data_stream = ctl.open_data_stream().await?;

    let list_cmd = if target.remote_path == "/" {
        "LIST".to_owned()
    } else {
        format!("LIST {}", target.remote_path.trim_end_matches('/'))
    };
    let (list_code, list_msg) = ctl.command(&list_cmd).await?;
    if list_code != 150 && list_code != 125 {
        ctl.quit().await;
        return Err(EngineError::Io(format!(
            "FTP LIST rejected ({list_code}): {list_msg}"
        )));
    }

    let mut raw_listing = Vec::new();
    let read_res = timeout(FTP_IO_TIMEOUT, data_stream.read_to_end(&mut raw_listing)).await;
    drop(data_stream);
    let _ = ctl.read_response().await;
    ctl.quit().await;

    read_res
        .map_err(|_| EngineError::Io("FTP LIST data read timeout".to_owned()))?
        .map_err(|err| EngineError::Io(format!("FTP LIST data read error: {err}")))?;

    let text = String::from_utf8_lossy(&raw_listing);
    Ok(text
        .lines()
        .map(|line| line.trim_end_matches('\r').to_owned())
        .filter(|line| !line.trim().is_empty())
        .collect())
}

/// Downloads a byte range (or full stream when `end_byte` is `None`) from an FTP/FTPS server.
pub async fn download_ftp_range<F>(
    download_id: &str,
    raw_url: &str,
    start_byte: u64,
    end_byte: Option<u64>,
    writer: Arc<PositionalWriter>,
    limiter: Arc<SpeedLimitCoordinator>,
    cancel: CancellationToken,
    mut on_progress: F,
) -> Result<u64, TransferFailure>
where
    F: FnMut(u64) + Send,
{
    if cancel.is_cancelled() {
        return Err(TransferFailure::Cancelled);
    }

    let target = parse_ftp_url(raw_url).map_err(TransferFailure::Fatal)?;
    let mut ctl = FtpControl::connect(target.clone())
        .await
        .map_err(|err| TransferFailure::Retryable {
            retry_after: None,
            message: err.to_string(),
        })?;

    if start_byte > 0 {
        let (rest_code, rest_msg) = ctl
            .command(&format!("REST {start_byte}"))
            .await
            .map_err(|err| TransferFailure::Retryable {
                retry_after: None,
                message: err.to_string(),
            })?;
        if rest_code != 350 {
            ctl.quit().await;
            return Err(TransferFailure::RestartFromZero(format!(
                "FTP server rejected REST {start_byte} ({rest_code}): {rest_msg}"
            )));
        }
    }

    let mut data_stream = ctl
        .open_data_stream()
        .await
        .map_err(|err| TransferFailure::Retryable {
            retry_after: None,
            message: err.to_string(),
        })?;

    let (retr_code, retr_msg) = ctl
        .command(&format!("RETR {}", target.remote_path))
        .await
        .map_err(|err| TransferFailure::Retryable {
            retry_after: None,
            message: err.to_string(),
        })?;
    if retr_code != 150 && retr_code != 125 {
        ctl.quit().await;
        return Err(TransferFailure::Fatal(EngineError::Io(format!(
            "FTP RETR rejected ({retr_code}): {retr_msg}"
        ))));
    }

    let target_len = end_byte.map(|end| end.saturating_sub(start_byte) + 1);
    let mut downloaded = 0_u64;
    let mut buf = vec![0_u8; FTP_CHUNK_SIZE];

    loop {
        if cancel.is_cancelled() {
            drop(data_stream);
            ctl.quit().await;
            return Err(TransferFailure::Cancelled);
        }

        let max_read = match target_len {
            Some(total) => {
                let remaining = total.saturating_sub(downloaded);
                if remaining == 0 {
                    break;
                }
                remaining.min(buf.len() as u64) as usize
            }
            None => buf.len(),
        };

        let read_fut = data_stream.read(&mut buf[..max_read]);
        let n = tokio::select! {
            _ = cancel.cancelled() => {
                drop(data_stream);
                ctl.quit().await;
                return Err(TransferFailure::Cancelled);
            }
            res = timeout(FTP_IO_TIMEOUT, read_fut) => {
                match res {
                    Ok(Ok(n)) => n,
                    Ok(Err(err)) => {
                        ctl.quit().await;
                        return Err(TransferFailure::Retryable {
                            retry_after: None,
                            message: format!("FTP data read error: {err}"),
                        });
                    }
                    Err(_) => {
                        ctl.quit().await;
                        return Err(TransferFailure::Retryable {
                            retry_after: None,
                            message: "FTP data read timeout".to_owned(),
                        });
                    }
                }
            }
        };

        if n == 0 {
            break;
        }

        if !limiter.acquire_for(download_id, n, &cancel).await {
            drop(data_stream);
            ctl.quit().await;
            return Err(TransferFailure::Cancelled);
        }
        writer
            .write_at(start_byte + downloaded, bytes::Bytes::copy_from_slice(&buf[..n]))
            .await
            .map_err(TransferFailure::Fatal)?;
        downloaded += n as u64;
        on_progress(downloaded);
    }

    drop(data_stream);
    if target_len.is_none() {
        let _ = ctl.read_response().await;
    }
    ctl.quit().await;
    Ok(downloaded)
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;
    use tokio::net::TcpListener;

    #[test]
    fn parses_ftp_and_ftps_urls_with_credentials_and_defaults() {
        let anon = parse_ftp_url("ftp://ftp.example.org/pub/archive.tar.gz").expect("valid ftp");
        assert_eq!(anon.host, "ftp.example.org");
        assert_eq!(anon.port, 21);
        assert!(!anon.use_tls);
        assert_eq!(anon.username, "anonymous");
        assert_eq!(anon.remote_path, "/pub/archive.tar.gz");
        assert_eq!(anon.filename, "archive.tar.gz");

        let ftps = parse_ftp_url("ftps://alice:s3cr3t@files.example.org:990/docs/spec.pdf")
            .expect("valid ftps");
        assert!(ftps.use_tls);
        assert!(ftps.implicit_tls);
        assert_eq!(ftps.port, 990);
        assert_eq!(ftps.username, "alice");
        assert_eq!(ftps.password, "s3cr3t");
        assert_eq!(ftps.filename, "spec.pdf");
    }

    #[test]
    fn parses_epsv_and_pasv_ports() {
        assert_eq!(
            parse_epsv_port("229 Entering Extended Passive Mode (|||51234|)").unwrap(),
            51234
        );
        assert_eq!(
            parse_pasv_port("227 Entering Passive Mode (127,0,0,1,200,34)").unwrap(),
            200 * 256 + 34
        );
    }

    #[tokio::test]
    async fn probes_and_downloads_from_mock_ftp_server() {
        let payload = b"DropDock-FTP-Payload-0123456789ABCDEF".to_vec();
        let control_listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let control_addr = control_listener.local_addr().unwrap();

        let server_payload = payload.clone();
        tokio::spawn(async move {
            for _ in 0..2 {
                let (mut ctl, _) = control_listener.accept().await.unwrap();
                let payload_clone = server_payload.clone();
                tokio::spawn(async move {
                    let _ = ctl.write_all(b"220 MockFTP Ready\r\n").await;
                    let mut reader = BufReader::new(ctl);
                    let mut line = String::new();
                    let mut data_listener: Option<TcpListener> = None;
                    let mut rest_offset: usize = 0;

                    while reader.read_line(&mut line).await.unwrap_or(0) > 0 {
                        let cmd = line.trim().to_owned();
                        line.clear();
                        let upper = cmd.to_ascii_uppercase();
                        if upper.starts_with("USER ") {
                            let _ = reader.get_mut().write_all(b"331 Password required\r\n").await;
                        } else if upper.starts_with("PASS ") {
                            let _ = reader.get_mut().write_all(b"230 Logged in\r\n").await;
                        } else if upper == "TYPE I" {
                            let _ = reader.get_mut().write_all(b"200 Type set to I\r\n").await;
                        } else if upper.starts_with("SIZE ") {
                            let resp = format!("213 {}\r\n", payload_clone.len());
                            let _ = reader.get_mut().write_all(resp.as_bytes()).await;
                        } else if upper.starts_with("MDTM ") {
                            let _ = reader.get_mut().write_all(b"213 20261213120000\r\n").await;
                        } else if upper.starts_with("REST ") {
                            rest_offset = cmd[5..].trim().parse().unwrap_or(0);
                            let _ = reader.get_mut().write_all(b"350 Restarting\r\n").await;
                        } else if upper == "EPSV" {
                            let dl = TcpListener::bind("127.0.0.1:0").await.unwrap();
                            let port = dl.local_addr().unwrap().port();
                            data_listener = Some(dl);
                            let resp = format!("229 Entering Extended Passive Mode (|||{port}|)\r\n");
                            let _ = reader.get_mut().write_all(resp.as_bytes()).await;
                        } else if upper.starts_with("RETR ") {
                            let _ = reader.get_mut().write_all(b"150 Opening data connection\r\n").await;
                            if let Some(dl) = data_listener.take() {
                                let (mut ds, _) = dl.accept().await.unwrap();
                                let _ = ds.write_all(&payload_clone[rest_offset..]).await;
                                let _ = ds.shutdown().await;
                            }
                            let _ = reader.get_mut().write_all(b"226 Transfer complete\r\n").await;
                        } else if upper == "QUIT" {
                            let _ = reader.get_mut().write_all(b"221 Goodbye\r\n").await;
                            break;
                        }
                    }
                });
            }
        });

        let url = format!("ftp://127.0.0.1:{}/pub/test.bin", control_addr.port());
        let meta = probe_ftp_url(&url).await.expect("probe should succeed");
        assert_eq!(meta.total_bytes, Some(payload.len() as u64));
        assert!(meta.resumable);
        assert_eq!(meta.filename, "test.bin");

        let dir = tempdir().unwrap();
        let part_path = dir.path().join("test.bin.part");
        let handle = crate::writer::WriterHandle::open(&part_path, Some(payload.len() as u64)).await.unwrap();
        let writer = Arc::new(handle.writer.clone());
        let limiter = Arc::new(SpeedLimitCoordinator::new(None));
        let cancel = CancellationToken::new();

        let written = download_ftp_range(
            "test-ftp-dl",
            &url,
            0,
            Some((payload.len() - 1) as u64),
            Arc::clone(&writer),
            limiter,
            cancel,
            |_| {},
        )
        .await
        .expect("ftp download should succeed");

        assert_eq!(written, payload.len() as u64);
        writer.flush().await.unwrap();
        let bytes = std::fs::read(&part_path).unwrap();
        assert_eq!(bytes, payload);
    }
}
