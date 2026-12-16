use anyhow::{Context, Result};
use rusqlite::{params, Connection, OptionalExtension};
use std::fs;

use crate::engine::secure_data_directory;

pub struct Storage {
    connection: Connection,
}

impl Storage {
    pub fn open() -> Result<Self> {
        let local_data =
            dirs::data_local_dir().context("Windows Local AppData path is unavailable")?;
        let app_dir = local_data.join("ObscuraBrowser");
        fs::create_dir_all(&app_dir).context("Failed to create browser data directory")?;
        secure_data_directory(&app_dir).map_err(anyhow::Error::msg)?;
        let database_path = app_dir.join("browser.sqlite3");
        let connection =
            Connection::open(database_path).context("Failed to open browser database")?;
        Self::from_connection(connection)
    }

    fn from_connection(connection: Connection) -> Result<Self> {
        connection.execute_batch(
            "
            PRAGMA foreign_keys = ON;
            PRAGMA journal_mode = WAL;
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
            ",
        )?;
        Ok(Self { connection })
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
        Ok(())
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

#[cfg(test)]
mod tests {
    use super::Storage;
    use rusqlite::Connection;

    fn memory_storage() -> Storage {
        Storage::from_connection(Connection::open_in_memory().unwrap()).unwrap()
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
