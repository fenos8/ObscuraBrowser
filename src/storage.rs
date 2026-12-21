use anyhow::{Context, Result};
use rusqlite::{backup::Backup, params, Connection, OptionalExtension};
use sha2::{Digest, Sha256};
use std::fs::{self, File, OpenOptions};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use crate::downloads::DownloadRecord;
use crate::engine::secure_data_directory;

const SCHEMA_VERSION: i64 = 1;
const MAX_BACKUPS: usize = 10;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BackupVerification {
    Verified,
    MissingChecksum,
    ChecksumMismatch,
    InvalidDatabase,
    Unreadable,
}

#[derive(Debug, Clone)]
pub struct BackupInfo {
    pub path: PathBuf,
    pub created_at: Option<SystemTime>,
    pub size_bytes: u64,
    pub checksum: Option<String>,
    pub verification: BackupVerification,
}

pub struct Storage {
    connection: Connection,
    database_path: Option<PathBuf>,
}

impl Storage {
    pub fn open() -> Result<Self> {
        let local_data =
            dirs::data_local_dir().context("Windows Local AppData path is unavailable")?;
        let app_dir = local_data.join("ObscuraBrowser");
        fs::create_dir_all(&app_dir).context("Failed to create browser data directory")?;
        secure_data_directory(&app_dir).map_err(anyhow::Error::msg)?;
        let database_path = app_dir.join("browser.sqlite3");
        let database_existed = database_path.is_file();

        // Probe the exact file with Win32 file APIs first. SQLite reports many
        // Windows path/ACL failures as the generic SQLITE_CANTOPEN (14), which
        // hides the actionable operating-system error from the recovery screen.
        drop(
            OpenOptions::new()
                .read(true)
                .write(true)
                .create(true)
                .truncate(false)
                .open(&database_path)
                .with_context(|| {
                    format!(
                        "Cannot access browser database file {}. Check the folder and file permissions; the existing file was not deleted",
                        database_path.display()
                    )
                })?,
        );
        let connection = Connection::open(&database_path).with_context(|| {
            format!(
                "SQLite could not open browser database {} after the Windows file-access check succeeded",
                database_path.display()
            )
        })?;

        // Never run migrations against a damaged profile. If an existing legacy
        // database needs migration, create and verify a local backup first.
        validate_integrity(&connection).context(
            "Browser database integrity check failed; the original file was not replaced",
        )?;
        let schema_version: i64 =
            connection.pragma_query_value(None, "user_version", |row| row.get(0))?;
        if database_existed && schema_version < SCHEMA_VERSION {
            let backup_dir = app_dir.join("Backups");
            fs::create_dir_all(&backup_dir)
                .context("Failed to create local database backup directory")?;
            secure_data_directory(&backup_dir).map_err(anyhow::Error::msg)?;
            create_backup_file(&connection, &backup_dir)
                .context("Failed to create a verified backup before database migration")?;
        }

        let storage = Self::from_connection_with_path(connection, Some(database_path.clone()))?;

        // Existing schema-v1 profiles may predate the backup feature. Create
        // their first backup once, after migration has completed successfully.
        // A pre-migration backup already present for legacy profiles is retained.
        // Every successfully opened profile, including a brand-new one,
        // receives a first verified backup. This avoids an empty recovery
        // screen after the very first clean launch.
        let backup_dir = app_dir.join("Backups");
        fs::create_dir_all(&backup_dir)
            .context("Failed to create local database backup directory")?;
        secure_data_directory(&backup_dir).map_err(anyhow::Error::msg)?;
        ensure_initial_backup(&storage.connection, &backup_dir)?;
        prune_backup_files(&backup_dir, MAX_BACKUPS)?;

        Ok(storage)
    }

    #[cfg(test)]
    fn from_connection(connection: Connection) -> Result<Self> {
        Self::from_connection_with_path(connection, None)
    }

    fn from_connection_with_path(
        connection: Connection,
        database_path: Option<PathBuf>,
    ) -> Result<Self> {
        validate_integrity(&connection).context("Browser database integrity check failed")?;
        connection.execute_batch(
            "
            PRAGMA foreign_keys = ON;
            PRAGMA journal_mode = WAL;
            PRAGMA synchronous = NORMAL;
            PRAGMA secure_delete = ON;
            PRAGMA temp_store = MEMORY;
            PRAGMA busy_timeout = 5000;
            ",
        )?;

        let schema_version: i64 =
            connection.pragma_query_value(None, "user_version", |row| row.get(0))?;
        if schema_version > SCHEMA_VERSION {
            anyhow::bail!(
                "Browser database schema version {schema_version} is newer than supported version {SCHEMA_VERSION}."
            );
        }

        // Version 0 is the legacy schema used by existing installations. All
        // CREATE statements are idempotent, so existing user data is preserved.
        if schema_version < 1 {
            let transaction = connection.unchecked_transaction()?;
            transaction.execute_batch(
                "
                CREATE TABLE IF NOT EXISTS bookmarks (
                    id INTEGER PRIMARY KEY,
                    url TEXT NOT NULL UNIQUE,
                    created_at TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP
                );
                CREATE TABLE IF NOT EXISTS history (
                    id INTEGER PRIMARY KEY,
                    url TEXT NOT NULL,
                    title TEXT NOT NULL,
                    visited_at TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP
                );
                CREATE INDEX IF NOT EXISTS idx_history_visited_at ON history(visited_at DESC);
                CREATE TABLE IF NOT EXISTS settings (
                    key TEXT PRIMARY KEY NOT NULL,
                    value TEXT NOT NULL
                );
                CREATE TABLE IF NOT EXISTS session_tabs (
                    position INTEGER PRIMARY KEY NOT NULL,
                    title TEXT NOT NULL,
                    url TEXT NOT NULL
                );
                CREATE TABLE IF NOT EXISTS downloads (
                    id INTEGER PRIMARY KEY,
                    filename TEXT NOT NULL,
                    path TEXT NOT NULL,
                    size INTEGER NOT NULL,
                    created_at TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP
                );
                CREATE INDEX IF NOT EXISTS idx_downloads_created_at ON downloads(created_at DESC, id DESC);
                ",
            )?;
            transaction.pragma_update(None, "user_version", SCHEMA_VERSION)?;
            transaction.commit()?;
        }

        Ok(Self {
            connection,
            database_path,
        })
    }

    pub fn load_bookmarks(&self) -> Result<Vec<String>> {
        let mut statement = self
            .connection
            .prepare("SELECT url FROM bookmarks ORDER BY created_at DESC, id DESC")?;
        let rows = statement.query_map([], |row| row.get(0))?;
        Ok(rows.collect::<rusqlite::Result<Vec<String>>>()?)
    }

    pub fn add_bookmark(&self, url: &str) -> Result<()> {
        self.connection.execute(
            "INSERT OR IGNORE INTO bookmarks (url) VALUES (?1)",
            params![url],
        )?;
        Ok(())
    }

    pub fn remove_bookmark(&self, url: &str) -> Result<()> {
        self.connection
            .execute("DELETE FROM bookmarks WHERE url = ?1", params![url])?;
        Ok(())
    }

    pub fn load_history(&self) -> Result<Vec<String>> {
        let mut statement = self
            .connection
            .prepare("SELECT url FROM history ORDER BY id DESC LIMIT 200")?;
        let rows = statement.query_map([], |row| row.get(0))?;
        Ok(rows.collect::<rusqlite::Result<Vec<String>>>()?)
    }

    pub fn add_history(&self, url: &str, title: &str) -> Result<()> {
        self.connection.execute(
            "INSERT INTO history (url, title) VALUES (?1, ?2)",
            params![url, title],
        )?;
        if self.connection.last_insert_rowid() % 100 == 0 {
            let count: i64 =
                self.connection
                    .query_row("SELECT COUNT(*) FROM history", [], |row| row.get(0))?;
            if count > 5000 {
                self.connection.execute(
                    "DELETE FROM history WHERE id NOT IN (
                        SELECT id FROM history ORDER BY id DESC LIMIT 5000
                    )",
                    [],
                )?;
            }
        }
        Ok(())
    }

    pub fn update_latest_history_title(&self, url: &str, title: &str) -> Result<()> {
        self.connection.execute(
            "UPDATE history SET title = ?1 WHERE id = (
                SELECT id FROM history WHERE url = ?2 ORDER BY id DESC LIMIT 1
            )",
            params![title, url],
        )?;
        Ok(())
    }

    pub fn clear_history(&self) -> Result<()> {
        self.connection.execute("DELETE FROM history", [])?;
        Ok(())
    }

    pub fn save_session(&self, tabs: &[(String, String)], active_tab: usize) -> Result<()> {
        let transaction = self.connection.unchecked_transaction()?;
        transaction.execute("DELETE FROM session_tabs", [])?;
        for (position, (title, url)) in tabs.iter().enumerate() {
            transaction.execute(
                "INSERT INTO session_tabs (position, title, url) VALUES (?1, ?2, ?3)",
                params![position, title, url],
            )?;
        }
        transaction.execute(
            "INSERT INTO settings (key, value) VALUES ('active_tab', ?1)
             ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            params![active_tab.to_string()],
        )?;
        transaction.commit()?;
        Ok(())
    }

    pub fn load_session(&self) -> Result<(Vec<(String, String)>, usize)> {
        let mut statement = self
            .connection
            .prepare("SELECT title, url FROM session_tabs ORDER BY position ASC")?;
        let rows = statement.query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?;
        let tabs = rows.collect::<rusqlite::Result<Vec<(String, String)>>>()?;
        let active_tab = self
            .setting("active_tab")?
            .and_then(|value| value.parse::<usize>().ok())
            .unwrap_or(0);
        Ok((tabs, active_tab))
    }

    pub fn add_download(&self, download: &DownloadRecord) -> Result<()> {
        let transaction = self.connection.unchecked_transaction()?;
        transaction.execute(
            "INSERT INTO downloads (filename, path, size) VALUES (?1, ?2, ?3)",
            params![download.filename, download.path, download.size as i64],
        )?;
        transaction.execute(
            "DELETE FROM downloads WHERE id NOT IN (
                SELECT id FROM downloads ORDER BY id DESC LIMIT 500
            )",
            [],
        )?;
        transaction.commit()?;
        Ok(())
    }

    pub fn load_downloads(&self) -> Result<Vec<DownloadRecord>> {
        let mut statement = self
            .connection
            .prepare("SELECT filename, path, size FROM downloads ORDER BY id DESC LIMIT 100")?;
        let rows = statement.query_map([], |row| {
            Ok(DownloadRecord {
                filename: row.get(0)?,
                path: row.get(1)?,
                size: row.get::<_, i64>(2)?.max(0) as u64,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<Vec<DownloadRecord>>>()?)
    }

    /// Lists local SQLite backups, including files that fail verification.
    /// Invalid backups remain visible and are never removed by listing.
    pub fn list_backups(&self) -> Result<Vec<BackupInfo>> {
        let backup_dir = Self::backup_directory()?;
        list_backup_files(&backup_dir)
    }

    /// Lists backups even when the main database cannot be opened.
    pub fn recovery_backups() -> Result<Vec<BackupInfo>> {
        let backup_dir = Self::backup_directory()?;
        list_backup_files(&backup_dir)
    }

    /// Rebuilds an unavailable on-disk database from a verified local backup.
    pub fn recover_unopened_database(backup_path: &Path) -> Result<Self> {
        let local_data =
            dirs::data_local_dir().context("Windows Local AppData path is unavailable")?;
        let app_dir = local_data.join("ObscuraBrowser");
        fs::create_dir_all(&app_dir).context("Failed to create browser data directory")?;
        secure_data_directory(&app_dir).map_err(anyhow::Error::msg)?;
        let database_path = app_dir.join("browser.sqlite3");
        restore_database_file(&database_path, backup_path)?;
        Self::open()
    }

    /// Creates and verifies a local SQLite backup, then applies safe retention.
    /// Only checksum-verified backups are eligible for rotation.
    pub fn create_backup(&self) -> Result<PathBuf> {
        let backup_dir = Self::backup_directory()?;
        fs::create_dir_all(&backup_dir)
            .context("Failed to create local database backup directory")?;
        secure_data_directory(&backup_dir).map_err(anyhow::Error::msg)?;
        let path = create_backup_file(&self.connection, &backup_dir)?;
        prune_backup_files(&backup_dir, MAX_BACKUPS)?;
        Ok(path)
    }

    /// Restores a verified backup after preserving the current database.
    /// The original database is retained as a recovery copy on success.
    pub fn restore_backup(self, backup_path: &Path) -> Result<Self> {
        let database_path = self
            .database_path
            .clone()
            .context("Cannot restore an in-memory browser database")?;
        let (busy, log_frames, checkpointed_frames): (i64, i64, i64) = self
            .connection
            .query_row("PRAGMA wal_checkpoint(TRUNCATE)", [], |row| {
                Ok((row.get(0)?, row.get(1)?, row.get(2)?))
            })
            .context("Failed to checkpoint the browser database before restore")?;
        if busy != 0 || (log_frames >= 0 && checkpointed_frames < log_frames) {
            anyhow::bail!(
                "Browser database is busy; checkpoint completed {checkpointed_frames} of {log_frames} WAL frames"
            );
        }
        drop(self);
        restore_database_file(&database_path, backup_path)?;
        Self::open()
    }

    fn backup_directory() -> Result<PathBuf> {
        let local_data =
            dirs::data_local_dir().context("Windows Local AppData path is unavailable")?;
        Ok(local_data.join("ObscuraBrowser").join("Backups"))
    }

    pub fn setting(&self, key: &str) -> Result<Option<String>> {
        let value = self
            .connection
            .query_row(
                "SELECT value FROM settings WHERE key = ?1",
                params![key],
                |row| row.get(0),
            )
            .optional()?;
        Ok(value)
    }

    pub fn set_setting(&self, key: &str, value: &str) -> Result<()> {
        self.connection.execute(
            "INSERT INTO settings (key, value) VALUES (?1, ?2)
             ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            params![key, value],
        )?;
        Ok(())
    }
}

fn restore_database_file(database_path: &Path, backup_path: &Path) -> Result<PathBuf> {
    let database_dir = database_path
        .parent()
        .context("Browser database has no parent directory")?;
    let backup_dir = database_dir.join("Backups");
    let canonical_backup_dir = backup_dir
        .canonicalize()
        .context("Local backup directory is unavailable")?;
    let canonical_backup = backup_path
        .canonicalize()
        .context("Selected backup file does not exist")?;
    if canonical_backup.parent() != Some(canonical_backup_dir.as_path())
        || backup_timestamp(&canonical_backup).is_none()
    {
        anyhow::bail!("Selected file is not a browser-generated local backup");
    }
    let (verification, expected_checksum) = verify_backup(&canonical_backup);
    if verification != BackupVerification::Verified {
        anyhow::bail!("Selected backup failed verification: {verification:?}");
    }
    let expected_checksum =
        expected_checksum.context("Verified backup did not provide a SHA-256 checksum")?;

    let timestamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .context("System clock is before UNIX epoch")?
        .as_nanos();
    let suffix = format!("{}-{timestamp}", std::process::id());
    let staged_path = database_dir.join(format!(".browser-restore-{suffix}.sqlite3"));
    let rollback_path = database_dir.join(format!("browser-pre-restore-{suffix}.sqlite3"));
    let displaced_path = database_dir.join(format!(".browser-displaced-{suffix}.sqlite3"));
    let failed_path = database_dir.join(format!("browser-failed-restore-{suffix}.sqlite3"));

    fs::copy(&canonical_backup, &staged_path)
        .context("Failed to stage the verified backup beside the browser database")?;
    let stage_result = (|| -> Result<()> {
        OpenOptions::new()
            .read(true)
            .write(true)
            .open(&staged_path)?
            .sync_all()?;
        let staged_checksum = sha256_file(&staged_path)?;
        if staged_checksum != expected_checksum {
            anyhow::bail!("Staged backup SHA-256 does not match the verified source");
        }
        let staged_connection =
            Connection::open_with_flags(&staged_path, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)
                .context("Staged backup cannot be opened as SQLite")?;
        validate_integrity(&staged_connection)
            .context("Staged backup failed SQLite integrity validation")?;
        let schema_version: i64 =
            staged_connection.pragma_query_value(None, "user_version", |row| row.get(0))?;
        if schema_version > SCHEMA_VERSION {
            anyhow::bail!(
                "Backup schema version {schema_version} is newer than supported version {SCHEMA_VERSION}"
            );
        }
        drop(staged_connection);
        Ok(())
    })();
    if let Err(error) = stage_result {
        let _ = fs::remove_file(&staged_path);
        return Err(error);
    }

    let mut wal_name = database_path.as_os_str().to_os_string();
    wal_name.push("-wal");
    let wal_path = PathBuf::from(wal_name);
    let mut shm_name = database_path.as_os_str().to_os_string();
    shm_name.push("-shm");
    let shm_path = PathBuf::from(shm_name);
    for sidecar in [&wal_path, &shm_path] {
        if sidecar.exists() {
            if let Err(error) = fs::remove_file(sidecar) {
                let _ = fs::remove_file(&staged_path);
                return Err(error).with_context(|| {
                    format!(
                        "Could not safely remove SQLite sidecar {}; another database handle may still be open",
                        sidecar.display()
                    )
                });
            }
        }
    }

    let had_database = database_path.is_file();
    if had_database {
        if let Err(error) = fs::copy(database_path, &rollback_path) {
            let _ = fs::remove_file(&staged_path);
            return Err(error).context("Failed to preserve the current database before restore");
        }
        if let Err(error) = OpenOptions::new()
            .read(true)
            .write(true)
            .open(&rollback_path)
            .and_then(|file| file.sync_all())
        {
            let _ = fs::remove_file(&staged_path);
            let _ = fs::remove_file(&rollback_path);
            return Err(error).context("Failed to flush the pre-restore recovery copy");
        }
        if let Err(error) = fs::rename(database_path, &displaced_path) {
            let _ = fs::remove_file(&staged_path);
            return Err(error).context("Could not move the current database out of the way");
        }
    }
    if let Err(error) = fs::rename(&staged_path, database_path) {
        let rollback_error = if had_database {
            fs::rename(&displaced_path, database_path).err()
        } else {
            None
        };
        let _ = fs::remove_file(&staged_path);
        return match rollback_error {
            Some(rollback_error) => Err(anyhow::anyhow!(
                "Restore installation failed: {error}; restoring the original database also failed: {rollback_error}. Original copy preserved at {}",
                rollback_path.display()
            )),
            None => Err(error).context("Restore installation failed; original database was put back"),
        };
    }

    let validation = (|| -> Result<()> {
        let restored =
            Connection::open_with_flags(database_path, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)
                .context("Restored database cannot be reopened")?;
        validate_integrity(&restored).context("Restored database failed integrity validation")?;
        let schema_version: i64 =
            restored.pragma_query_value(None, "user_version", |row| row.get(0))?;
        if schema_version > SCHEMA_VERSION {
            anyhow::bail!(
                "Restored database schema version {schema_version} is newer than supported version {SCHEMA_VERSION}"
            );
        }
        Ok(())
    })();

    if let Err(error) = validation {
        let _ = fs::rename(database_path, &failed_path);
        let rollback_result = if had_database {
            fs::rename(&displaced_path, database_path)
        } else {
            Err(std::io::Error::new(
                std::io::ErrorKind::NotFound,
                "there was no previous database to restore",
            ))
        };
        return match rollback_result {
            Ok(()) => Err(error).context(format!(
                "Restored database failed validation; previous database was restored. Recovery copy: {}. Failed file: {}",
                rollback_path.display(),
                failed_path.display()
            )),
            Err(rollback_error) => Err(anyhow::anyhow!(
                "Restored database failed validation: {error}; rollback was unavailable: {rollback_error}. Previous database copy: {}. Failed restore: {}",
                rollback_path.display(),
                failed_path.display()
            )),
        };
    }

    // The verified raw recovery copy is intentionally retained. If the temporary
    // displaced file cannot be cleaned up, keeping it is safer than reporting a
    // failed restore after the new database has already passed validation.
    if had_database {
        let _ = fs::remove_file(&displaced_path);
        Ok(rollback_path)
    } else {
        Ok(database_path.to_path_buf())
    }
}

fn validate_integrity(connection: &Connection) -> Result<()> {
    let mut statement = connection.prepare("PRAGMA quick_check")?;
    let messages = statement
        .query_map([], |row| row.get::<_, String>(0))?
        .collect::<rusqlite::Result<Vec<_>>>()?;

    if messages.len() == 1 && messages[0] == "ok" {
        Ok(())
    } else {
        anyhow::bail!("SQLite quick_check reported: {}", messages.join("; "));
    }
}

fn backup_timestamp(path: &Path) -> Option<u128> {
    let name = path.file_name()?.to_str()?;
    let stem = name.strip_prefix("browser-")?.strip_suffix(".sqlite3")?;
    let (timestamp, process_id) = stem.split_once('-')?;
    timestamp.parse::<u128>().ok()?;
    process_id.parse::<u32>().ok()?;
    timestamp.parse().ok()
}

fn backup_sidecar_path(path: &Path) -> PathBuf {
    path.with_extension("sqlite3.sha256")
}

fn sha256_file(path: &Path) -> Result<String> {
    let mut file = File::open(path).context("Failed to open backup for SHA-256 verification")?;
    let mut hasher = Sha256::new();
    let mut buffer = [0_u8; 64 * 1024];
    loop {
        let read = file
            .read(&mut buffer)
            .context("Failed to read backup for SHA-256")?;
        if read == 0 {
            break;
        }
        hasher.update(&buffer[..read]);
    }
    Ok(format!("{:x}", hasher.finalize()))
}

fn write_checksum_for(path: &Path) -> Result<String> {
    let checksum = sha256_file(path)?;
    let sidecar = backup_sidecar_path(path);
    let temporary = sidecar.with_file_name(format!(
        ".{}.{}.tmp",
        sidecar
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or("backup.sha256"),
        std::process::id()
    ));
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&temporary)
        .context("Failed to reserve temporary checksum manifest")?;
    let result = (|| -> Result<()> {
        writeln!(file, "{checksum}").context("Failed to write checksum manifest")?;
        file.sync_all()
            .context("Failed to flush checksum manifest")?;
        drop(file);
        fs::rename(&temporary, &sidecar)
            .context("Failed to atomically publish checksum manifest")?;
        Ok(())
    })();
    if result.is_err() {
        let _ = fs::remove_file(&temporary);
    }
    result?;
    Ok(checksum)
}

fn verify_backup(path: &Path) -> (BackupVerification, Option<String>) {
    let database = match Connection::open_with_flags(
        path,
        rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY | rusqlite::OpenFlags::SQLITE_OPEN_NO_MUTEX,
    ) {
        Ok(connection) => connection,
        Err(_) => return (BackupVerification::InvalidDatabase, None),
    };
    if validate_integrity(&database).is_err() {
        return (BackupVerification::InvalidDatabase, None);
    }
    drop(database);

    let sidecar = backup_sidecar_path(path);
    let expected = match fs::read_to_string(&sidecar) {
        Ok(value) => value.trim().to_ascii_lowercase(),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            return (BackupVerification::MissingChecksum, None);
        }
        Err(_) => return (BackupVerification::Unreadable, None),
    };
    if expected.len() != 64 || !expected.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return (BackupVerification::ChecksumMismatch, Some(expected));
    }
    match sha256_file(path) {
        Ok(actual) if actual == expected => (BackupVerification::Verified, Some(actual)),
        Ok(_) => (BackupVerification::ChecksumMismatch, Some(expected)),
        Err(_) => (BackupVerification::Unreadable, Some(expected)),
    }
}

fn list_backup_files(backup_dir: &Path) -> Result<Vec<BackupInfo>> {
    if !backup_dir.exists() {
        return Ok(Vec::new());
    }
    let entries = fs::read_dir(backup_dir).context("Failed to inspect backup directory")?;
    let mut backups = Vec::new();
    for entry in entries {
        let entry = entry.context("Failed to read backup directory entry")?;
        if !entry.file_type()?.is_file() || backup_timestamp(&entry.path()).is_none() {
            continue;
        }
        let path = entry.path();
        let metadata = entry.metadata()?;
        let (verification, checksum) = verify_backup(&path);
        let created_at = backup_timestamp(&path).map(|nanos| {
            UNIX_EPOCH
                + Duration::from_secs((nanos / 1_000_000_000) as u64)
                + Duration::from_nanos((nanos % 1_000_000_000) as u64)
        });
        backups.push(BackupInfo {
            path,
            created_at,
            size_bytes: metadata.len(),
            checksum,
            verification,
        });
    }
    backups.sort_by(|left, right| left.path.cmp(&right.path));
    Ok(backups)
}

fn create_backup_file(connection: &Connection, backup_dir: &Path) -> Result<PathBuf> {
    fs::create_dir_all(backup_dir).context("Failed to create backup directory")?;

    let timestamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .context("System clock is earlier than the Unix epoch")?
        .as_nanos();
    let filename = format!("browser-{timestamp}-{}.sqlite3", std::process::id());
    let final_path = backup_dir.join(&filename);
    let temporary_path = backup_dir.join(format!(".{filename}.tmp"));

    let placeholder = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&temporary_path)
        .context("Failed to reserve a unique temporary backup file")?;
    drop(placeholder);

    let result = (|| -> Result<()> {
        let mut destination = Connection::open(&temporary_path)
            .context("Failed to open temporary backup database")?;
        {
            let backup = Backup::new(connection, &mut destination)
                .context("Failed to initialize SQLite online backup")?;
            backup
                .run_to_completion(128, Duration::from_millis(25), None)
                .context("SQLite online backup did not complete")?;
        }

        validate_integrity(&destination).context("Created backup failed SQLite integrity check")?;
        destination
            .close()
            .map_err(|(_, error)| error)
            .context("Failed to close completed backup database")?;

        let backup_file = OpenOptions::new()
            .write(true)
            .open(&temporary_path)
            .context("Failed to reopen completed backup for flushing")?;
        backup_file
            .sync_all()
            .context("Failed to flush completed backup to disk")?;
        fs::rename(&temporary_path, &final_path)
            .context("Failed to atomically publish completed backup")?;

        // The SQLite file is retained if manifest publication fails. It is
        // never silently deleted; listing will report its missing checksum.
        write_checksum_for(&final_path)?;
        Ok(())
    })();

    if result.is_err() {
        let _ = fs::remove_file(&temporary_path);
    }
    result?;
    Ok(final_path)
}

fn ensure_initial_backup(connection: &Connection, backup_dir: &Path) -> Result<Option<PathBuf>> {
    fs::create_dir_all(backup_dir).context("Failed to create backup directory")?;
    for backup in list_backup_files(backup_dir)? {
        match backup.verification {
            BackupVerification::Verified => return Ok(None),
            BackupVerification::MissingChecksum => {
                // Upgrade older valid SQLite backups in place by adding a
                // checksum manifest. Corrupt files are never modified.
                write_checksum_for(&backup.path)?;
                return Ok(None);
            }
            _ => {}
        }
    }
    create_backup_file(connection, backup_dir).map(Some)
}

fn prune_backup_files(backup_dir: &Path, keep: usize) -> Result<()> {
    let mut verified = list_backup_files(backup_dir)?
        .into_iter()
        .filter(|backup| backup.verification == BackupVerification::Verified)
        .collect::<Vec<_>>();
    verified.sort_by(|left, right| left.path.cmp(&right.path));
    let remove_count = verified.len().saturating_sub(keep);
    for backup in verified.into_iter().take(remove_count) {
        fs::remove_file(&backup.path)
            .context("Failed to remove an expired verified browser backup")?;
        let sidecar = backup_sidecar_path(&backup.path);
        if sidecar.exists() {
            fs::remove_file(sidecar)
                .context("Failed to remove checksum for an expired verified backup")?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{
        backup_sidecar_path, create_backup_file, ensure_initial_backup, list_backup_files,
        prune_backup_files, restore_database_file, validate_integrity, verify_backup,
        BackupVerification, DownloadRecord, Storage,
    };
    use rusqlite::{params, Connection};
    use std::fs;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn memory_storage() -> Storage {
        Storage::from_connection(Connection::open_in_memory().unwrap()).unwrap()
    }

    #[test]
    fn schema_version_is_recorded_after_initialization() {
        let storage = memory_storage();
        let version: i64 = storage
            .connection
            .pragma_query_value(None, "user_version", |row| row.get(0))
            .unwrap();
        assert_eq!(version, 1);
    }

    #[test]
    fn legacy_database_is_migrated_without_losing_bookmarks() {
        let connection = Connection::open_in_memory().unwrap();
        connection
            .execute_batch(
                "CREATE TABLE bookmarks (
                    id INTEGER PRIMARY KEY,
                    url TEXT NOT NULL UNIQUE,
                    created_at TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP
                );
                INSERT INTO bookmarks (url) VALUES ('https://saved.example');",
            )
            .unwrap();

        let storage = Storage::from_connection(connection).unwrap();
        assert_eq!(
            storage.load_bookmarks().unwrap(),
            vec!["https://saved.example".to_owned()]
        );
        let version: i64 = storage
            .connection
            .pragma_query_value(None, "user_version", |row| row.get(0))
            .unwrap();
        assert_eq!(version, 1);
    }

    #[test]
    fn refuses_to_open_a_database_from_a_newer_schema() {
        let connection = Connection::open_in_memory().unwrap();
        connection.pragma_update(None, "user_version", 99).unwrap();
        let error = Storage::from_connection(connection).err().unwrap();
        assert!(error.to_string().contains("newer than supported"));
    }

    #[test]
    fn integrity_check_accepts_a_valid_database() {
        let storage = memory_storage();
        storage.add_bookmark("https://valid.example").unwrap();
        validate_integrity(&storage.connection).unwrap();
    }

    #[test]
    fn existing_profile_gets_one_initial_backup() {
        let storage = memory_storage();
        storage
            .add_bookmark("https://initial-backup.example")
            .unwrap();
        let backup_dir = std::env::temp_dir().join(format!(
            "obscura-initial-backup-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));

        let first = ensure_initial_backup(&storage.connection, &backup_dir)
            .unwrap()
            .expect("first backup should be created");
        let second = ensure_initial_backup(&storage.connection, &backup_dir).unwrap();

        assert!(first.is_file());
        assert!(second.is_none());
        let backup = Connection::open(&first).unwrap();
        let bookmark: String = backup
            .query_row("SELECT url FROM bookmarks LIMIT 1", [], |row| row.get(0))
            .unwrap();
        assert_eq!(bookmark, "https://initial-backup.example");

        drop(backup);
        fs::remove_dir_all(backup_dir).unwrap();
    }

    #[test]
    fn backup_rotation_only_removes_verified_backups_and_keeps_corrupt_files() {
        let backup_dir = std::env::temp_dir().join(format!(
            "obscura-backup-rotation-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let storage = memory_storage();
        let mut paths = Vec::new();
        for _ in 0..12 {
            paths.push(create_backup_file(&storage.connection, &backup_dir).unwrap());
        }
        let corrupt = backup_dir.join("browser-9999999999999999999-1234.sqlite3");
        fs::write(&corrupt, b"not a database").unwrap();
        fs::write(backup_dir.join("unrelated.txt"), b"keep").unwrap();

        prune_backup_files(&backup_dir, 10).unwrap();

        assert!(!paths[0].exists());
        assert!(!paths[1].exists());
        assert!(paths[2..].iter().all(|path| path.exists()));
        assert!(corrupt.exists(), "corrupt backups must never be pruned");
        assert!(backup_dir.join("unrelated.txt").exists());
        fs::remove_dir_all(backup_dir).unwrap();
    }

    #[test]
    fn corrupt_named_backup_does_not_suppress_initial_backup() {
        let storage = memory_storage();
        let backup_dir = std::env::temp_dir().join(format!(
            "obscura-corrupt-initial-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir_all(&backup_dir).unwrap();
        fs::write(backup_dir.join("browser-1000-1234.sqlite3"), b"corrupt").unwrap();

        let created = ensure_initial_backup(&storage.connection, &backup_dir)
            .unwrap()
            .expect("a new valid backup must be created");
        assert_eq!(verify_backup(&created).0, BackupVerification::Verified);
        assert_eq!(
            fs::read(backup_dir.join("browser-1000-1234.sqlite3")).unwrap(),
            b"corrupt"
        );
        fs::remove_dir_all(backup_dir).unwrap();
    }

    #[test]
    fn checksum_mismatch_is_reported_without_deleting_backup() {
        let storage = memory_storage();
        let backup_dir = std::env::temp_dir().join(format!(
            "obscura-checksum-mismatch-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let path = create_backup_file(&storage.connection, &backup_dir).unwrap();
        fs::write(
            super::backup_sidecar_path(&path),
            format!("{}\\n", "0".repeat(64)),
        )
        .unwrap();

        assert_eq!(verify_backup(&path).0, BackupVerification::ChecksumMismatch);
        assert!(path.exists());
        fs::remove_dir_all(backup_dir).unwrap();
    }

    #[test]
    fn backup_listing_reports_size_date_and_verification() {
        let storage = memory_storage();
        let backup_dir = std::env::temp_dir().join(format!(
            "obscura-backup-list-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let path = create_backup_file(&storage.connection, &backup_dir).unwrap();
        let backups = list_backup_files(&backup_dir).unwrap();
        assert_eq!(backups.len(), 1);
        assert_eq!(backups[0].path, path);
        assert!(backups[0].created_at.is_some());
        assert!(backups[0].size_bytes > 0);
        assert_eq!(backups[0].verification, BackupVerification::Verified);
        fs::remove_dir_all(backup_dir).unwrap();
    }

    #[test]
    fn restore_replaces_database_and_keeps_a_recovery_copy() {
        let root = std::env::temp_dir().join(format!(
            "obscura-restore-success-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let backup_dir = root.join("Backups");
        fs::create_dir_all(&backup_dir).unwrap();
        let database_path = root.join("browser.sqlite3");

        let original = Storage::from_connection_with_path(
            Connection::open(&database_path).unwrap(),
            Some(database_path.clone()),
        )
        .unwrap();
        original.add_bookmark("https://current.example").unwrap();
        let backup = create_backup_file(&original.connection, &backup_dir).unwrap();
        original.add_bookmark("https://later.example").unwrap();
        drop(original);

        let recovery = restore_database_file(&database_path, &backup).unwrap();
        assert!(recovery.is_file());
        let restored = Connection::open(&database_path).unwrap();
        let bookmarks: Vec<String> = restored
            .prepare("SELECT url FROM bookmarks ORDER BY url")
            .unwrap()
            .query_map([], |row| row.get(0))
            .unwrap()
            .collect::<rusqlite::Result<Vec<_>>>()
            .unwrap();
        assert_eq!(bookmarks, vec!["https://current.example"]);
        let previous = Connection::open(&recovery).unwrap();
        let previous_count: i64 = previous
            .query_row("SELECT COUNT(*) FROM bookmarks", [], |row| row.get(0))
            .unwrap();
        assert_eq!(previous_count, 2);
        drop(previous);
        drop(restored);
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn restore_recovers_a_corrupt_database_and_preserves_the_original_file() {
        let root = std::env::temp_dir().join(format!(
            "obscura-restore-corrupt-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let backup_dir = root.join("Backups");
        fs::create_dir_all(&backup_dir).unwrap();
        let database_path = root.join("browser.sqlite3");
        fs::write(&database_path, b"not a valid sqlite database").unwrap();
        let source = memory_storage();
        source.add_bookmark("https://recovered.example").unwrap();
        let backup = create_backup_file(&source.connection, &backup_dir).unwrap();

        let recovery = restore_database_file(&database_path, &backup).unwrap();
        assert!(recovery.is_file());
        assert_eq!(fs::read(&recovery).unwrap(), b"not a valid sqlite database");
        let restored = Connection::open(&database_path).unwrap();
        let bookmark: String = restored
            .query_row("SELECT url FROM bookmarks LIMIT 1", [], |row| row.get(0))
            .unwrap();
        assert_eq!(bookmark, "https://recovered.example");
        drop(restored);
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn restore_can_recreate_a_missing_database_from_a_verified_backup() {
        let root = std::env::temp_dir().join(format!(
            "obscura-restore-missing-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let backup_dir = root.join("Backups");
        fs::create_dir_all(&backup_dir).unwrap();
        let database_path = root.join("browser.sqlite3");
        let source = memory_storage();
        source.add_bookmark("https://restored.example").unwrap();
        let backup = create_backup_file(&source.connection, &backup_dir).unwrap();

        let recovery = restore_database_file(&database_path, &backup).unwrap();
        assert_eq!(recovery, database_path);
        let restored = Connection::open(&database_path).unwrap();
        let bookmark: String = restored
            .query_row("SELECT url FROM bookmarks LIMIT 1", [], |row| row.get(0))
            .unwrap();
        assert_eq!(bookmark, "https://restored.example");
        drop(restored);
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn restore_rejects_checksum_mismatch_without_touching_current_database() {
        let root = std::env::temp_dir().join(format!(
            "obscura-restore-invalid-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let backup_dir = root.join("Backups");
        fs::create_dir_all(&backup_dir).unwrap();
        let database_path = root.join("browser.sqlite3");
        let current = Storage::from_connection_with_path(
            Connection::open(&database_path).unwrap(),
            Some(database_path.clone()),
        )
        .unwrap();
        current.add_bookmark("https://keep.example").unwrap();
        let backup = create_backup_file(&current.connection, &backup_dir).unwrap();
        drop(current);
        fs::write(
            backup_sidecar_path(&backup),
            format!("{}\n", "0".repeat(64)),
        )
        .unwrap();

        assert!(restore_database_file(&database_path, &backup).is_err());
        let reopened = Connection::open(&database_path).unwrap();
        let bookmark: String = reopened
            .query_row("SELECT url FROM bookmarks LIMIT 1", [], |row| row.get(0))
            .unwrap();
        assert_eq!(bookmark, "https://keep.example");
        drop(reopened);
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn backup_is_a_consistent_readable_database() {
        let storage = memory_storage();
        storage.add_bookmark("https://backup.example").unwrap();
        storage
            .add_history("https://visited.example", "Visited")
            .unwrap();
        storage.set_setting("home", "https://home.example").unwrap();

        let backup_dir = std::env::temp_dir().join(format!(
            "obscura-storage-backup-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let backup_path = create_backup_file(&storage.connection, &backup_dir).unwrap();

        let backup = Connection::open(&backup_path).unwrap();
        let bookmark: String = backup
            .query_row("SELECT url FROM bookmarks LIMIT 1", [], |row| row.get(0))
            .unwrap();
        let history: String = backup
            .query_row("SELECT url FROM history LIMIT 1", [], |row| row.get(0))
            .unwrap();
        let home: String = backup
            .query_row("SELECT value FROM settings WHERE key = 'home'", [], |row| {
                row.get(0)
            })
            .unwrap();
        let integrity: String = backup
            .query_row("PRAGMA integrity_check", [], |row| row.get(0))
            .unwrap();

        assert_eq!(bookmark, "https://backup.example");
        assert_eq!(history, "https://visited.example");
        assert_eq!(home, "https://home.example");
        assert_eq!(integrity, "ok");

        drop(backup);
        fs::remove_dir_all(backup_dir).unwrap();
    }

    #[test]
    fn integrity_check_rejects_non_sqlite_file_without_modifying_it() {
        let path = std::env::temp_dir().join(format!(
            "obscura-corrupt-db-{}-{}.sqlite3",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let original = b"this is not a sqlite database";
        fs::write(&path, original).unwrap();

        let connection = Connection::open(&path).unwrap();
        assert!(validate_integrity(&connection).is_err());
        drop(connection);
        assert_eq!(fs::read(&path).unwrap(), original);
        fs::remove_file(path).unwrap();
    }

    #[test]
    fn bookmarks_are_unique_and_removable() {
        let storage = memory_storage();
        storage.add_bookmark("https://example.com").unwrap();
        storage.add_bookmark("https://example.com").unwrap();
        assert_eq!(
            storage.load_bookmarks().unwrap(),
            vec!["https://example.com".to_owned()]
        );
        storage.remove_bookmark("https://example.com").unwrap();
        assert!(storage.load_bookmarks().unwrap().is_empty());
    }

    #[test]
    fn history_is_saved_newest_first() {
        let storage = memory_storage();
        storage
            .add_history("https://first.example", "First")
            .unwrap();
        storage
            .add_history("https://second.example", "Second")
            .unwrap();
        assert_eq!(
            storage.load_history().unwrap(),
            vec![
                "https://second.example".to_owned(),
                "https://first.example".to_owned()
            ]
        );
    }

    #[test]
    fn history_storage_is_bounded_to_5000_entries() {
        let storage = memory_storage();
        for index in 0..5105 {
            let url = format!("https://example-{index}.com");
            storage.add_history(&url, &url).unwrap();
        }
        let count: i64 = storage
            .connection
            .query_row("SELECT COUNT(*) FROM history", [], |row| row.get(0))
            .unwrap();
        let oldest: String = storage
            .connection
            .query_row(
                "SELECT url FROM history ORDER BY id ASC LIMIT 1",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert!((5000..=5099).contains(&count));
        assert_eq!(oldest, "https://example-100.com");
    }

    #[test]
    fn history_can_be_cleared() {
        let storage = memory_storage();
        storage
            .add_history("https://example.com", "Example")
            .unwrap();
        storage.clear_history().unwrap();
        assert!(storage.load_history().unwrap().is_empty());
    }

    #[test]
    fn latest_history_title_can_be_updated_after_page_load() {
        let storage = memory_storage();
        storage
            .add_history("https://example.com", "https://example.com")
            .unwrap();
        storage
            .update_latest_history_title("https://example.com", "Example Domain")
            .unwrap();
        let title: String = storage
            .connection
            .query_row(
                "SELECT title FROM history WHERE url = ?1 ORDER BY id DESC LIMIT 1",
                params!["https://example.com"],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(title, "Example Domain");
    }

    #[test]
    fn session_tabs_and_active_tab_are_restored() {
        let storage = memory_storage();
        let tabs = vec![
            ("Example".to_owned(), "https://example.com".to_owned()),
            ("Docs".to_owned(), "https://docs.rs".to_owned()),
        ];
        storage.save_session(&tabs, 1).unwrap();
        let (restored, active) = storage.load_session().unwrap();
        assert_eq!(restored, tabs);
        assert_eq!(active, 1);
    }

    #[test]
    fn downloads_are_persisted_newest_first() {
        let storage = memory_storage();
        let first = DownloadRecord {
            filename: "first.txt".to_owned(),
            path: "C:\\Downloads\\first.txt".to_owned(),
            size: 12,
        };
        let second = DownloadRecord {
            filename: "second.pdf".to_owned(),
            path: "C:\\Downloads\\second.pdf".to_owned(),
            size: 2048,
        };
        storage.add_download(&first).unwrap();
        storage.add_download(&second).unwrap();
        let downloads = storage.load_downloads().unwrap();
        assert_eq!(downloads.len(), 2);
        assert_eq!(downloads[0].filename, "second.pdf");
        assert_eq!(downloads[1].filename, "first.txt");
    }

    #[test]
    fn download_history_is_bounded_to_500_records() {
        let storage = memory_storage();
        for index in 0..505 {
            let download = DownloadRecord {
                filename: format!("file-{index}.txt"),
                path: format!("C:\\Downloads\\file-{index}.txt"),
                size: index,
            };
            storage.add_download(&download).unwrap();
        }

        let count: i64 = storage
            .connection
            .query_row("SELECT COUNT(*) FROM downloads", [], |row| row.get(0))
            .unwrap();
        let downloads = storage.load_downloads().unwrap();

        assert_eq!(count, 500);
        assert_eq!(downloads.len(), 100);
        assert_eq!(downloads[0].filename, "file-504.txt");
        assert_eq!(downloads[99].filename, "file-405.txt");
    }

    #[test]
    fn settings_can_be_updated() {
        let storage = memory_storage();
        storage.set_setting("home", "about:blank").unwrap();
        storage.set_setting("home", "https://example.com").unwrap();
        assert_eq!(
            storage.setting("home").unwrap(),
            Some("https://example.com".to_owned())
        );
    }
}
