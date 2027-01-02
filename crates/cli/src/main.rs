use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use engine::{
    DbConfig, DbHandle, DeviceRegistry, DownloadManager, DownloadStatus, EnqueueDownloadInput,
    PairedDevice, RemoteServerConfig, discover_lan_devices, handover_file_to_device,
    mcp::run_mcp_stdio_loop, send_url_to_device, start_remote_server,
};
use reqwest::Client;

#[derive(Debug, PartialEq, Eq)]
enum CliCommand {
    Help,
    Version,
    Download {
        url: String,
        dir: Option<PathBuf>,
        filename: Option<String>,
        connections: Option<u8>,
        sha256: Option<String>,
        rpc_url: Option<String>,
        token: Option<String>,
    },
    Resume {
        id: String,
        rpc_url: Option<String>,
        token: Option<String>,
    },
    Pause {
        id: String,
        rpc_url: Option<String>,
        token: Option<String>,
    },
    List {
        rpc_url: Option<String>,
        token: Option<String>,
    },
    Serve {
        bind: String,
        port: u16,
        ws_port: Option<u16>,
        token: Option<String>,
        https: bool,
        p12_path: Option<PathBuf>,
        p12_pass: Option<String>,
        device_name: String,
    },
    Mcp,
    Discover {
        timeout_ms: u64,
    },
    Pair {
        host_port: String,
        code: String,
        device_name: String,
        https: bool,
    },
    Send {
        host_port: String,
        token: String,
        url: String,
        https: bool,
    },
    Handover {
        host_port: String,
        token: String,
        file: PathBuf,
        https: bool,
    },
}

fn parse_cli_args(args: &[String]) -> Result<CliCommand, String> {
    if args.is_empty() {
        return Ok(CliCommand::Help);
    }
    let cmd = args[0].as_str();
    let rest = &args[1..];

    let take_flag = |flag: &str| -> Option<String> {
        rest.windows(2)
            .find(|w| w[0] == flag)
            .map(|w| w[1].clone())
    };
    let has_flag = |flag: &str| -> bool { rest.iter().any(|a| a == flag) };
    let positional = || -> Vec<String> {
        let mut out = Vec::new();
        let mut skip_next = false;
        for a in rest {
            if skip_next {
                skip_next = false;
                continue;
            }
            if matches!(
                a.as_str(),
                "--dir"
                    | "--filename"
                    | "--connections"
                    | "--sha256"
                    | "--rpc"
                    | "--token"
                    | "--bind"
                    | "--port"
                    | "--ws-port"
                    | "--p12"
                    | "--p12-pass"
                    | "--name"
                    | "--timeout"
            ) {
                skip_next = true;
                continue;
            }
            if a.starts_with("--") {
                continue;
            }
            out.push(a.clone());
        }
        out
    };

    match cmd {
        "-h" | "--help" | "help" => Ok(CliCommand::Help),
        "-V" | "--version" | "version" => Ok(CliCommand::Version),
        "download" => {
            let pos = positional();
            let url = pos
                .into_iter()
                .next()
                .ok_or_else(|| "Usage: dropdock-cli download <url> [--dir <path>] [--filename <name>] [--connections <n>] [--sha256 <hex>]".to_owned())?;
            Ok(CliCommand::Download {
                url,
                dir: take_flag("--dir").map(PathBuf::from),
                filename: take_flag("--filename"),
                connections: take_flag("--connections").and_then(|s| s.parse().ok()),
                sha256: take_flag("--sha256"),
                rpc_url: take_flag("--rpc"),
                token: take_flag("--token"),
            })
        }
        "resume" => {
            let pos = positional();
            let id = pos
                .into_iter()
                .next()
                .ok_or_else(|| "Usage: dropdock-cli resume <download-id> [--rpc <url>] [--token <tok>]".to_owned())?;
            Ok(CliCommand::Resume {
                id,
                rpc_url: take_flag("--rpc"),
                token: take_flag("--token"),
            })
        }
        "pause" => {
            let pos = positional();
            let id = pos
                .into_iter()
                .next()
                .ok_or_else(|| "Usage: dropdock-cli pause <download-id> [--rpc <url>] [--token <tok>]".to_owned())?;
            Ok(CliCommand::Pause {
                id,
                rpc_url: take_flag("--rpc"),
                token: take_flag("--token"),
            })
        }
        "list" => Ok(CliCommand::List {
            rpc_url: take_flag("--rpc"),
            token: take_flag("--token"),
        }),
        "serve" => Ok(CliCommand::Serve {
            bind: take_flag("--bind").unwrap_or_else(|| "0.0.0.0".to_owned()),
            port: take_flag("--port")
                .and_then(|s| s.parse().ok())
                .unwrap_or(6800),
            ws_port: take_flag("--ws-port").and_then(|s| s.parse().ok()),
            token: take_flag("--token"),
            https: has_flag("--https"),
            p12_path: take_flag("--p12").map(PathBuf::from),
            p12_pass: take_flag("--p12-pass"),
            device_name: take_flag("--name").unwrap_or_else(|| "DropDock-CLI".to_owned()),
        }),
        "mcp" => Ok(CliCommand::Mcp),
        "discover" => Ok(CliCommand::Discover {
            timeout_ms: take_flag("--timeout")
                .and_then(|s| s.parse().ok())
                .unwrap_or(800),
        }),
        "pair" => {
            let pos = positional();
            if pos.len() < 2 {
                return Err("Usage: dropdock-cli pair <host:port> <6-digit-code> [--name <name>] [--https]".to_owned());
            }
            Ok(CliCommand::Pair {
                host_port: pos[0].clone(),
                code: pos[1].clone(),
                device_name: take_flag("--name").unwrap_or_else(|| "DropDock-CLI".to_owned()),
                https: has_flag("--https"),
            })
        }
        "send" => {
            let pos = positional();
            if pos.len() < 2 {
                return Err("Usage: dropdock-cli send <host:port> <url> --token <device-token> [--https]".to_owned());
            }
            let token = take_flag("--token")
                .ok_or_else(|| "Missing --token <device-token>".to_owned())?;
            Ok(CliCommand::Send {
                host_port: pos[0].clone(),
                token,
                url: pos[1].clone(),
                https: has_flag("--https"),
            })
        }
        "handover" => {
            let pos = positional();
            if pos.len() < 2 {
                return Err("Usage: dropdock-cli handover <host:port> <file-path> --token <device-token> [--https]".to_owned());
            }
            let token = take_flag("--token")
                .ok_or_else(|| "Missing --token <device-token>".to_owned())?;
            Ok(CliCommand::Handover {
                host_port: pos[0].clone(),
                token,
                file: PathBuf::from(&pos[1]),
                https: has_flag("--https"),
            })
        }
        other => Err(format!("Unknown command: {other}. Run `dropdock-cli --help`")),
    }
}

fn default_data_paths() -> (PathBuf, PathBuf, PathBuf) {
    let base = dirs::data_local_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("DropDock");
    let dl = dirs::download_dir().unwrap_or_else(|| base.join("Downloads"));
    let desktop_db = base.join("dropdock.db");
    let legacy_db = base.join("dropdock.sqlite");
    let db_path = if desktop_db.exists() || !legacy_db.exists() {
        desktop_db
    } else {
        legacy_db
    };
    (db_path, dl, base.join("cache"))
}

fn open_headless_engine() -> Result<(DbHandle, Arc<DownloadManager>, PathBuf), String> {
    let (db_path, default_dl, cache_dir) = default_data_paths();
    if let Some(parent) = db_path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let _ = std::fs::create_dir_all(&default_dl);
    let _ = std::fs::create_dir_all(&cache_dir);
    let (db, _) = DbHandle::open(DbConfig {
        db_path,
        default_downloads_dir: default_dl.clone(),
        default_cache_dir: cache_dir,
    })
    .map_err(|e| format!("failed opening DropDock database: {e}"))?;
    let manager = Arc::new(DownloadManager::new(
        db.clone(),
        tokio::runtime::Handle::current(),
    ));
    Ok((db, manager, default_dl))
}

fn print_help() {
    println!(
        "DropDock Dedicated CLI & Headless Engine v{}\n\n\
         USAGE:\n\
         \tdropdock-cli <COMMAND> [OPTIONS]\n\n\
         COMMANDS:\n\
         \tdownload <url>         Headless download (or push to --rpc server)\n\
         \tresume <id>            Resume a paused/failed download\n\
         \tpause <id>             Pause an active download\n\
         \tlist                   List downloads in local DB or remote --rpc\n\
         \tserve                  Run headless Automation, aria2 JSON-RPC, WS, HTTPS & Phone-to-PC UI\n\
         \tmcp                    Start stdio MCP Server for AI assistant control\n\
         \tdiscover               Discover DropDock devices on LAN\n\
         \tpair <host:port> <code> Pair with another DropDock device\n\
         \tsend <host:port> <url> Send URL to a paired device\n\
         \thandover <host:port> <file> Handover file to a paired device with SHA-256 verification",
        env!("CARGO_PKG_VERSION")
    );
}

#[tokio::main]
async fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let parsed = match parse_cli_args(&args) {
        Ok(c) => c,
        Err(e) => {
            eprintln!("error: {e}");
            std::process::exit(2);
        }
    };

    if let Err(e) = run_command(parsed).await {
        eprintln!("error: {e}");
        std::process::exit(1);
    }
}

async fn run_command(cmd: CliCommand) -> Result<(), String> {
    match cmd {
        CliCommand::Help => {
            print_help();
            Ok(())
        }
        CliCommand::Version => {
            println!("dropdock-cli {}", env!("CARGO_PKG_VERSION"));
            Ok(())
        }
        CliCommand::Download {
            url,
            dir,
            filename,
            connections,
            sha256,
            rpc_url,
            token,
        } => {
            if let Some(rpc) = rpc_url {
                let client = Client::new();
                let mut req = client.post(format!("{}/api/downloads", rpc.trim_end_matches('/')));
                if let Some(tok) = token {
                    req = req.bearer_auth(tok);
                }
                let body = serde_json::json!({
                    "url": url,
                    "saveDir": dir.map(|p| p.to_string_lossy().into_owned()),
                    "filename": filename,
                    "connections": connections,
                    "expectedSha256": sha256,
                });
                let resp = req
                    .header("Content-Type", "application/json")
                    .body(body.to_string())
                    .send()
                    .await
                    .map_err(|e| e.to_string())?;
                println!("{}", resp.text().await.unwrap_or_default());
                return Ok(());
            }

            let (db, manager, default_dl) = open_headless_engine()?;
            let settings = db.get_settings().unwrap_or_default();
            let save_dir = dir
                .unwrap_or(default_dl)
                .to_string_lossy()
                .into_owned();
            let created = manager
                .start_download(EnqueueDownloadInput {
                    library_id: settings.active_library_id,
                    url,
                    filename_override: filename,
                    save_dir,
                    category: None,
                    apply_routing: Some(true),
                    referrer: None,
                    user_agent: None,
                    basic_auth_username: None,
                    basic_auth_password: None,
                    expected_sha256: sha256,
                    max_connections: connections,
                    priority: None,
                    start_paused: false,
                    schedule_for_next_window: None,
                    scheduled_for: None,
                    mirror_urls: None,
                    proxy_override: None,
                    browser_mode: None,
                    media_quality: None,
                })
                .await
                .map_err(|e| e.to_string())?;

            println!("Started headless download {} ({})", created.id, created.filename);
            loop {
                tokio::time::sleep(Duration::from_millis(500)).await;
                let items = db.list_downloads(None, None, None).unwrap_or_default();
                if let Some(item) = items.into_iter().find(|i| i.id == created.id) {
                    match item.status {
                        DownloadStatus::Completed => {
                            println!("Completed: {}", item.filename);
                            return Ok(());
                        }
                        DownloadStatus::Failed => {
                            return Err(format!(
                                "Download ended with {:?}: {}",
                                item.status,
                                item.error_message.unwrap_or_default()
                            ));
                        }
                        _ => {}
                    }
                }
            }
        }
        CliCommand::Resume { id, rpc_url, token } => {
            if let Some(rpc) = rpc_url {
                let client = Client::new();
                let mut req = client.post(format!("{}/api/downloads/{id}/resume", rpc.trim_end_matches('/')));
                if let Some(tok) = token {
                    req = req.bearer_auth(tok);
                }
                let resp = req.send().await.map_err(|e| e.to_string())?;
                println!("{}", resp.text().await.unwrap_or_default());
                return Ok(());
            }
            let (db, manager, _) = open_headless_engine()?;
            manager.resume_download(&id).await.map_err(|e| e.to_string())?;
            println!("Resumed download {id}");
            loop {
                tokio::time::sleep(Duration::from_millis(500)).await;
                let items = db.list_downloads(None, None, None).unwrap_or_default();
                if let Some(item) = items.into_iter().find(|i| i.id == id) {
                    match item.status {
                        DownloadStatus::Completed => {
                            println!("Completed: {}", item.filename);
                            return Ok(());
                        }
                        DownloadStatus::Failed => {
                            return Err(format!("Download ended with {:?}", item.status));
                        }
                        _ => {}
                    }
                } else {
                    return Ok(());
                }
            }
        }
        CliCommand::Pause { id, rpc_url, token } => {
            if let Some(rpc) = rpc_url {
                let client = Client::new();
                let mut req = client.post(format!("{}/api/downloads/{id}/pause", rpc.trim_end_matches('/')));
                if let Some(tok) = token {
                    req = req.bearer_auth(tok);
                }
                let resp = req.send().await.map_err(|e| e.to_string())?;
                println!("{}", resp.text().await.unwrap_or_default());
                return Ok(());
            }
            let (_, manager, _) = open_headless_engine()?;
            manager.pause_download(&id).await.map_err(|e| e.to_string())?;
            println!("Paused download {id}");
            Ok(())
        }
        CliCommand::List { rpc_url, token } => {
            if let Some(rpc) = rpc_url {
                let client = Client::new();
                let mut req = client.get(format!("{}/api/downloads", rpc.trim_end_matches('/')));
                if let Some(tok) = token {
                    req = req.bearer_auth(tok);
                }
                let resp = req.send().await.map_err(|e| e.to_string())?;
                println!("{}", resp.text().await.unwrap_or_default());
                return Ok(());
            }
            let (db, _, _) = open_headless_engine()?;
            let items = db.list_downloads(None, None, None).map_err(|e| e.to_string())?;
            println!("{}", serde_json::to_string_pretty(&items).unwrap_or_default());
            Ok(())
        }
        CliCommand::Serve {
            bind,
            port,
            ws_port,
            token,
            https,
            p12_path,
            p12_pass,
            device_name,
        } => {
            let (db, manager, default_dl) = open_headless_engine()?;
            let devices = Arc::new(DeviceRegistry::new());
            let status = start_remote_server(
                manager,
                db,
                devices,
                RemoteServerConfig {
                    bind_addr: bind,
                    port,
                    ws_port,
                    auth_token: token,
                    use_https: https,
                    pkcs12_path: p12_path,
                    pkcs12_password: p12_pass,
                    device_name,
                    handover_dir: default_dl.join("Handovers"),
                },
            )
            .await?;
            println!("{}", serde_json::to_string_pretty(&status).unwrap_or_default());
            tokio::signal::ctrl_c()
                .await
                .map_err(|e| e.to_string())?;
            Ok(())
        }
        CliCommand::Mcp => {
            let (db, manager, _) = open_headless_engine()?;
            let devices = Arc::new(DeviceRegistry::new());
            run_mcp_stdio_loop(manager, db, devices)
                .await
                .map_err(|e| e.to_string())
        }
        CliCommand::Discover { timeout_ms } => {
            let found = discover_lan_devices(timeout_ms).await;
            println!("{}", serde_json::to_string_pretty(&found).unwrap_or_default());
            Ok(())
        }
        CliCommand::Pair {
            host_port,
            code,
            device_name,
            https,
        } => {
            let scheme = if https { "https" } else { "http" };
            let (host, port) = split_host_port(&host_port, 6800)?;
            let client = Client::new();
            let resp = client
                .post(format!("{scheme}://{host}:{port}/api/devices/pair"))
                .header("Content-Type", "application/json")
                .body(
                    serde_json::json!({
                        "code": code,
                        "deviceName": device_name,
                        "host": host,
                        "port": port,
                        "useHttps": https,
                        "platform": std::env::consts::OS,
                    })
                    .to_string(),
                )
                .send()
                .await
                .map_err(|e| e.to_string())?;
            println!("{}", resp.text().await.unwrap_or_default());
            Ok(())
        }
        CliCommand::Send {
            host_port,
            token,
            url,
            https,
        } => {
            let (host, port) = split_host_port(&host_port, 6800)?;
            let dev = PairedDevice {
                id: "cli".to_owned(),
                name: host.clone(),
                host,
                port,
                use_https: https,
                token,
                last_seen_at: 0,
                platform: "remote".to_owned(),
            };
            let client = Client::new();
            send_url_to_device(&client, &dev, &url, None)
                .await
                .map_err(|e| e.to_string())?;
            println!("Sent {url} to {}:{}", dev.host, dev.port);
            Ok(())
        }
        CliCommand::Handover {
            host_port,
            token,
            file,
            https,
        } => {
            let (host, port) = split_host_port(&host_port, 6800)?;
            let dev = PairedDevice {
                id: "cli".to_owned(),
                name: host.clone(),
                host,
                port,
                use_https: https,
                token,
                last_seen_at: 0,
                platform: "remote".to_owned(),
            };
            let client = Client::new();
            let rec = handover_file_to_device(&client, &dev, &file)
                .await
                .map_err(|e| e.to_string())?;
            println!("{}", serde_json::to_string_pretty(&rec).unwrap_or_default());
            Ok(())
        }
    }
}

fn split_host_port(raw: &str, default_port: u16) -> Result<(String, u16), String> {
    if let Some((h, p)) = raw.rsplit_once(':') {
        let port = p
            .parse::<u16>()
            .map_err(|_| format!("invalid port in {raw}"))?;
        Ok((h.to_owned(), port))
    } else {
        Ok((raw.to_owned(), default_port))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_download_resume_serve_mcp_and_handover_cli_commands() {
        let dl = parse_cli_args(&[
            "download".to_owned(),
            "https://example.org/file.zip".to_owned(),
            "--dir".to_owned(),
            "C:\\Downloads".to_owned(),
            "--connections".to_owned(),
            "8".to_owned(),
        ])
        .expect("parse download");
        assert!(matches!(
            dl,
            CliCommand::Download {
                connections: Some(8),
                ..
            }
        ));

        let res = parse_cli_args(&["resume".to_owned(), "dl-123".to_owned()]).expect("parse resume");
        assert_eq!(
            res,
            CliCommand::Resume {
                id: "dl-123".to_owned(),
                rpc_url: None,
                token: None
            }
        );

        assert_eq!(parse_cli_args(&["mcp".to_owned()]).unwrap(), CliCommand::Mcp);
    }
}
