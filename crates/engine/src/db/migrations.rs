use rusqlite_migration::{M, Migrations};

/// Returns the versioned SQLite migration set for DropDock.
pub fn migrations() -> Migrations<'static> {
    Migrations::new(vec![
        M::up(
            r#"
            CREATE TABLE libraries (
                id TEXT PRIMARY KEY NOT NULL,
                name TEXT NOT NULL,
                root_dir TEXT NOT NULL,
                is_default INTEGER NOT NULL DEFAULT 0,
                created_at INTEGER NOT NULL,
                updated_at INTEGER NOT NULL
            );

            CREATE TABLE downloads (
                id TEXT PRIMARY KEY NOT NULL,
                library_id TEXT NOT NULL REFERENCES libraries(id) ON DELETE RESTRICT,
                url TEXT NOT NULL,
                final_url TEXT,
                filename TEXT NOT NULL,
                save_path TEXT NOT NULL,
                temp_path TEXT,
                category TEXT NOT NULL,
                status TEXT NOT NULL,
                total_bytes INTEGER,
                downloaded_bytes INTEGER NOT NULL DEFAULT 0,
                speed_bytes_per_sec INTEGER NOT NULL DEFAULT 0,
                resumable INTEGER NOT NULL DEFAULT 0,
                etag TEXT,
                last_modified TEXT,
                mime_type TEXT,
                referrer TEXT,
                user_agent TEXT,
                headers_json TEXT NOT NULL DEFAULT '{}',
                expected_sha256 TEXT,
                verified_hash TEXT,
                integrity_status TEXT NOT NULL DEFAULT 'none',
                error_message TEXT,
                priority INTEGER NOT NULL DEFAULT 0,
                max_connections INTEGER NOT NULL DEFAULT 8,
                scheduled_for INTEGER,
                completed_at INTEGER,
                created_at INTEGER NOT NULL,
                updated_at INTEGER NOT NULL
            );

            CREATE INDEX idx_downloads_library_status ON downloads(library_id, status);
            CREATE INDEX idx_downloads_category ON downloads(category);
            CREATE INDEX idx_downloads_created_at ON downloads(created_at DESC);

            CREATE TABLE segments (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                download_id TEXT NOT NULL REFERENCES downloads(id) ON DELETE CASCADE,
                segment_index INTEGER NOT NULL,
                start_byte INTEGER NOT NULL,
                end_byte INTEGER NOT NULL,
                downloaded_bytes INTEGER NOT NULL DEFAULT 0,
                status TEXT NOT NULL,
                speed_bytes_per_sec INTEGER NOT NULL DEFAULT 0,
                error_message TEXT,
                UNIQUE(download_id, segment_index)
            );

            CREATE INDEX idx_segments_download ON segments(download_id, segment_index);

            CREATE TABLE rules (
                id TEXT PRIMARY KEY NOT NULL,
                name TEXT NOT NULL,
                enabled INTEGER NOT NULL DEFAULT 1,
                priority INTEGER NOT NULL,
                condition_type TEXT NOT NULL,
                pattern TEXT NOT NULL,
                min_size_bytes INTEGER,
                max_size_bytes INTEGER,
                target_category TEXT NOT NULL,
                target_dir TEXT NOT NULL,
                created_at INTEGER NOT NULL,
                updated_at INTEGER NOT NULL
            );

            CREATE INDEX idx_rules_priority ON rules(priority ASC);

            CREATE TABLE settings (
                key TEXT PRIMARY KEY NOT NULL,
                value_json TEXT NOT NULL,
                updated_at INTEGER NOT NULL
            );

            CREATE TABLE history (
                id TEXT PRIMARY KEY NOT NULL,
                download_id TEXT,
                library_id TEXT NOT NULL,
                filename TEXT NOT NULL,
                url TEXT NOT NULL,
                save_path TEXT NOT NULL,
                category TEXT NOT NULL,
                total_bytes INTEGER,
                status TEXT NOT NULL,
                integrity_status TEXT NOT NULL,
                completed_at INTEGER NOT NULL
            );

            CREATE INDEX idx_history_library_completed ON history(library_id, completed_at DESC);
            "#,
        )
        .foreign_key_check()
        .comment("Initial v1 schema: libraries, downloads, segments, rules, settings, history"),
        M::up(
            r#"
            ALTER TABLE downloads ADD COLUMN source_kind TEXT NOT NULL DEFAULT 'http';
            ALTER TABLE downloads ADD COLUMN torrent_info_hash TEXT;
            ALTER TABLE downloads ADD COLUMN torrent_files_json TEXT;
            "#,
        )
        .foreign_key_check()
        .comment("v2 schema: torrent source metadata columns on downloads"),
        M::up(
            r#"
            ALTER TABLE downloads ADD COLUMN mirror_urls_json TEXT NOT NULL DEFAULT '[]';
            ALTER TABLE downloads ADD COLUMN proxy_override_json TEXT;
            ALTER TABLE downloads ADD COLUMN browser_mode INTEGER NOT NULL DEFAULT 0;
            "#,
        )
        .foreign_key_check()
        .comment("v3 schema: mirror_urls_json, proxy_override_json, and browser_mode on downloads"),
        M::up(
            r#"
            CREATE TABLE IF NOT EXISTS queues (
                id TEXT PRIMARY KEY NOT NULL,
                name TEXT NOT NULL,
                max_concurrent INTEGER NOT NULL DEFAULT 3,
                speed_limit_kbps INTEGER,
                position INTEGER NOT NULL DEFAULT 0,
                is_builtin INTEGER NOT NULL DEFAULT 0,
                created_at INTEGER NOT NULL,
                updated_at INTEGER NOT NULL
            );
            ALTER TABLE downloads ADD COLUMN queue_id TEXT NOT NULL DEFAULT 'main';
            CREATE INDEX IF NOT EXISTS idx_downloads_queue_id ON downloads(queue_id);
            "#,
        )
        .foreign_key_check()
        .comment("v4 schema: named queues table and queue_id column on downloads"),
    ])
}
