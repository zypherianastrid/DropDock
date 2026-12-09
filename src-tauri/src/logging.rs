use std::fs;
use std::path::{Path, PathBuf};
use tracing_appender::non_blocking::WorkerGuard;
use tracing_subscriber::EnvFilter;
use tracing_subscriber::layer::SubscriberExt;
use tracing_subscriber::util::SubscriberInitExt;

const MAX_LOG_TOTAL_BYTES: u64 = 10 * 1024 * 1024;

/// Prunes oldest `.log` files in `log_dir` when total size exceeds `max_bytes`, keeping at least the newest file.
pub fn prune_logs_to_budget(log_dir: &Path, max_bytes: u64) -> std::io::Result<usize> {
    let entries = match fs::read_dir(log_dir) {
        Ok(dir) => dir,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Ok(0),
        Err(err) => return Err(err),
    };

    let mut files: Vec<(PathBuf, u64, std::time::SystemTime)> = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        let Ok(meta) = entry.metadata() else {
            continue;
        };
        if !meta.is_file() {
            continue;
        }
        let modified = meta.modified().unwrap_or(std::time::SystemTime::UNIX_EPOCH);
        files.push((path, meta.len(), modified));
    }

    // Oldest first so we prune from index 0 while leaving at least 1 newest log file.
    files.sort_by_key(|(_, _, modified)| *modified);

    let mut total: u64 = files.iter().map(|(_, size, _)| *size).sum();
    let mut removed = 0usize;

    let limit = files.len().saturating_sub(1);
    for (path, size, _) in files.into_iter().take(limit) {
        if total <= max_bytes {
            break;
        }
        if fs::remove_file(&path).is_ok() {
            total = total.saturating_sub(size);
            removed += 1;
        }
    }

    Ok(removed)
}

/// Initializes bounded rolling file logging and installs a panic hook.
pub fn init_logging_and_panic_hook(log_dir: &Path) -> anyhow::Result<WorkerGuard> {
    fs::create_dir_all(log_dir)?;
    let _ = prune_logs_to_budget(log_dir, MAX_LOG_TOTAL_BYTES);

    let file_appender = tracing_appender::rolling::daily(log_dir, "dropdock.log");
    let (non_blocking, guard) = tracing_appender::non_blocking(file_appender);

    let filter = EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info"));

    let _ = tracing_subscriber::registry()
        .with(filter)
        .with(
            tracing_subscriber::fmt::layer()
                .with_ansi(false)
                .with_writer(non_blocking),
        )
        .try_init();

    let default_hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |panic_info| {
        let thread = std::thread::current();
        let thread_name = thread.name().unwrap_or("unnamed");
        let location = panic_info
            .location()
            .map(|loc| format!("{}:{}:{}", loc.file(), loc.line(), loc.column()))
            .unwrap_or_else(|| "unknown".to_owned());

        let payload = if let Some(msg) = panic_info.payload().downcast_ref::<&str>() {
            (*msg).to_owned()
        } else if let Some(msg) = panic_info.payload().downcast_ref::<String>() {
            msg.clone()
        } else {
            "non-string panic payload".to_owned()
        };

        tracing::error!(thread = thread_name, location = %location, payload = %payload, "DropDock panicked");
        default_hook(panic_info);
    }));

    Ok(guard)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    use std::thread::sleep;
    use std::time::Duration;

    #[test]
    fn prune_logs_respects_budget_and_keeps_newest_file() {
        let tmp = std::env::temp_dir().join(format!(
            "dropdock_log_prune_{}",
            std::time::SystemTime::now()
                .duration_since(std::time::SystemTime::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        fs::create_dir_all(&tmp).expect("create log dir");

        for idx in 0..3 {
            let file_path = tmp.join(format!("dropdock.log.2026-12-0{}", idx + 1));
            let mut file = fs::File::create(&file_path).expect("create log file");
            file.write_all(&vec![b'a'; 1024]).expect("write 1 KiB");
            sleep(Duration::from_millis(20));
        }

        let removed = prune_logs_to_budget(&tmp, 1500).expect("prune succeeds");
        assert_eq!(removed, 2);

        let remaining: Vec<_> = fs::read_dir(&tmp)
            .expect("read dir")
            .filter_map(Result::ok)
            .collect();
        assert_eq!(remaining.len(), 1);
        assert_eq!(
            remaining[0].file_name().to_string_lossy(),
            "dropdock.log.2026-12-03"
        );

        let _ = fs::remove_dir_all(&tmp);
    }
}
