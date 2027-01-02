use crate::EngineError;
use crate::filename::to_windows_long_path;
use serde::Serialize;
use specta::Type;
use std::collections::HashSet;
use std::path::{Path, PathBuf};

/// Summary of files and sizes inside the temporary segment cache folder.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct CacheStats {
    pub path: String,
    pub total_bytes: u64,
    pub clearable_bytes: u64,
    pub file_count: u32,
}

/// Available and total disk capacity in bytes for a filesystem path.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StorageStats {
    pub path: String,
    pub available_bytes: u64,
    pub total_bytes: u64,
}

/// Resolves the nearest existing ancestor directory and reads real disk space via `fs4`.
pub fn storage_stats(path: &Path) -> Result<StorageStats, EngineError> {
    let probe_path = nearest_existing_path(path).ok_or_else(|| {
        EngineError::NotFound(format!("no existing ancestor for path: {}", path.display()))
    })?;

    let stats = fs4::statvfs(&probe_path).map_err(|err| {
        EngineError::InvalidInput(format!(
            "failed to query disk space for {}: {err}",
            probe_path.display()
        ))
    })?;

    Ok(StorageStats {
        path: probe_path.to_string_lossy().into_owned(),
        available_bytes: stats.available_space(),
        total_bytes: stats.total_space(),
    })
}

fn nearest_existing_path(path: &Path) -> Option<PathBuf> {
    let mut current = Some(path);
    while let Some(candidate) = current {
        if candidate.exists() {
            return Some(candidate.to_path_buf());
        }
        current = candidate.parent();
    }
    None
}

/// Safely removes a file either via the OS Recycle Bin (`trash`) or permanent deletion.
/// Missing files are treated as already deleted and succeed silently.
pub fn trash_or_delete_file(path: &Path, move_to_recycle_bin: bool) -> Result<(), EngineError> {
    let long_path = to_windows_long_path(path);
    if !long_path.exists() {
        return Ok(());
    }
    if move_to_recycle_bin {
        let normal_path = strip_windows_verbatim_prefix(path);
        trash::delete(&normal_path).map_err(|err| {
            EngineError::Io(format!(
                "failed to move '{}' to Recycle Bin: {err}",
                normal_path.display()
            ))
        })?;
    } else if let Err(err) = std::fs::remove_file(&long_path)
        && err.kind() != std::io::ErrorKind::NotFound
    {
        return Err(EngineError::Io(format!(
            "failed to remove '{}': {err}",
            path.display()
        )));
    }
    Ok(())
}

fn strip_windows_verbatim_prefix(path: &Path) -> PathBuf {
    let text = path.to_string_lossy();
    if let Some(stripped) = text.strip_prefix(r"\\?\") {
        PathBuf::from(stripped)
    } else {
        path.to_path_buf()
    }
}

fn normalized_cache_key(path: &Path) -> String {
    #[cfg(windows)]
    {
        strip_windows_verbatim_prefix(path)
            .to_string_lossy()
            .replace('/', "\\")
            .to_ascii_lowercase()
    }
    #[cfg(not(windows))]
    {
        strip_windows_verbatim_prefix(path)
            .to_string_lossy()
            .into_owned()
    }
}

/// Computes total and safely clearable cache bytes inside `cache_dir`, excluding protected `.part` paths.
pub fn get_cache_stats(
    cache_dir: &Path,
    protected_temp_paths: &[String],
) -> Result<CacheStats, EngineError> {
    let normalized_protected: HashSet<String> = protected_temp_paths
        .iter()
        .map(|p| normalized_cache_key(Path::new(p)))
        .collect();
    let dir_str = cache_dir.to_string_lossy().into_owned();
    let long_dir = to_windows_long_path(cache_dir);
    if !long_dir.exists() {
        return Ok(CacheStats {
            path: dir_str,
            total_bytes: 0,
            clearable_bytes: 0,
            file_count: 0,
        });
    }

    let entries = std::fs::read_dir(&long_dir).map_err(|err| {
        EngineError::Io(format!(
            "failed reading cache directory '{}': {err}",
            cache_dir.display()
        ))
    })?;

    let mut total_bytes = 0u64;
    let mut clearable_bytes = 0u64;
    let mut file_count = 0u32;

    for entry in entries.flatten() {
        let Ok(meta) = entry.metadata() else {
            continue;
        };
        if !meta.is_file() {
            continue;
        }
        let len = meta.len();
        total_bytes = total_bytes.saturating_add(len);
        file_count = file_count.saturating_add(1);
        let key = normalized_cache_key(&entry.path());
        if !normalized_protected.contains(&key) {
            clearable_bytes = clearable_bytes.saturating_add(len);
        }
    }

    Ok(CacheStats {
        path: dir_str,
        total_bytes,
        clearable_bytes,
        file_count,
    })
}

/// Removes unreferenced files in `cache_dir`, preserving active/paused `.part` files in `protected_temp_paths`.
pub fn clear_temp_cache(
    cache_dir: &Path,
    protected_temp_paths: &[String],
) -> Result<CacheStats, EngineError> {
    let normalized_protected: HashSet<String> = protected_temp_paths
        .iter()
        .map(|p| normalized_cache_key(Path::new(p)))
        .collect();
    let long_dir = to_windows_long_path(cache_dir);
    if long_dir.exists()
        && let Ok(entries) = std::fs::read_dir(&long_dir)
    {
        for entry in entries.flatten() {
            let Ok(meta) = entry.metadata() else {
                continue;
            };
            if !meta.is_file() {
                continue;
            }
            let key = normalized_cache_key(&entry.path());
            if !normalized_protected.contains(&key) {
                let _ = std::fs::remove_file(entry.path());
            }
        }
    }
    get_cache_stats(cache_dir, protected_temp_paths)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn storage_stats_reads_existing_directory() {
        let dir = std::env::temp_dir();
        let stats = storage_stats(&dir).expect("temp dir disk space should succeed");
        assert!(stats.total_bytes > 0);
        assert!(stats.available_bytes <= stats.total_bytes);
    }

    #[test]
    fn storage_stats_falls_back_to_existing_ancestor() {
        let missing = std::env::temp_dir()
            .join("dropdock-nonexistent-subdir-1")
            .join("nested");
        let stats = storage_stats(&missing).expect("ancestor fallback should succeed");
        assert!(stats.total_bytes > 0);
    }

    #[test]
    fn trash_or_delete_file_handles_permanent_delete_and_missing_paths() {
        let unique = format!("dropdock-storage-test-{}.tmp", uuid::Uuid::new_v4());
        let file_path = std::env::temp_dir().join(unique);
        std::fs::write(&file_path, b"dropdock-test").expect("write temp file");
        assert!(file_path.exists());

        trash_or_delete_file(&file_path, false).expect("delete file permanently");
        assert!(!file_path.exists());

        // Deleting an already-missing file should succeed as a clean no-op
        trash_or_delete_file(&file_path, false).expect("missing file no-op");
        trash_or_delete_file(&file_path, true).expect("missing file recycle no-op");
    }

    #[test]
    fn cache_stats_and_clear_protect_active_part_files() {
        let dir = tempfile::TempDir::new().expect("tempdir");
        let orphan = dir.path().join("orphan.part");
        let active = dir.path().join("active-transfer.part");
        std::fs::write(&orphan, vec![1u8; 4096]).expect("write orphan");
        std::fs::write(&active, vec![2u8; 8192]).expect("write active");

        let protected = vec![active.to_string_lossy().into_owned()];
        let before = get_cache_stats(dir.path(), &protected).expect("cache stats");
        assert_eq!(before.file_count, 2);
        assert_eq!(before.total_bytes, 12288);
        assert_eq!(before.clearable_bytes, 4096);

        let after = clear_temp_cache(dir.path(), &protected).expect("clear cache");
        assert!(!orphan.exists());
        assert!(active.exists());
        assert_eq!(after.file_count, 1);
        assert_eq!(after.total_bytes, 8192);
        assert_eq!(after.clearable_bytes, 0);
    }
}
