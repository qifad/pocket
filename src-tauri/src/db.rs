//! SQLite storage. One file at `%APPDATA%\com.local.pocket\pocket.db`.
//! Schema changes are append-only entries in `MIGRATIONS`; `PRAGMA user_version`
//! records how many have been applied.

use rusqlite::{params, Connection, OptionalExtension};
use serde::{de::DeserializeOwned, Serialize};
use std::{path::Path, sync::Mutex};

const MIGRATIONS: &[&str] = &[
    // v1 — generic key/value store (settings, small app state)
    "CREATE TABLE kv (key TEXT PRIMARY KEY, value TEXT NOT NULL);",
    // v2 — clipboard history and text snippets (M2)
    "CREATE TABLE clips (
        id INTEGER PRIMARY KEY,
        kind TEXT NOT NULL CHECK (kind IN ('text', 'image', 'files')),
        text TEXT,
        hash TEXT NOT NULL UNIQUE,
        image TEXT,
        thumb TEXT,
        width INTEGER,
        height INTEGER,
        size INTEGER NOT NULL DEFAULT 0,
        source TEXT,
        pinned INTEGER NOT NULL DEFAULT 0,
        copy_count INTEGER NOT NULL DEFAULT 1,
        created_at INTEGER NOT NULL
     );
     CREATE INDEX clips_created ON clips (created_at DESC);
     CREATE TABLE snippets (
        id INTEGER PRIMARY KEY,
        keyword TEXT NOT NULL UNIQUE,
        name TEXT NOT NULL,
        body TEXT NOT NULL,
        use_count INTEGER NOT NULL DEFAULT 0,
        updated_at INTEGER NOT NULL
     );
     INSERT INTO snippets (keyword, name, body, updated_at) VALUES
        ('date', '今天的日期', '{date}', 0),
        ('now', '当前日期和时间', '{datetime}', 0),
        ('todo', 'TODO 注释', '// TODO: {cursor}', 0);",
    // v3 — files opened from search, for ranking (M3)
    "CREATE TABLE file_opens (path TEXT PRIMARY KEY, count INTEGER NOT NULL, last_at INTEGER NOT NULL);",
    // v4 — screenshot OCR / translation history (M4)
    "CREATE TABLE ocr_history (
        id INTEGER PRIMARY KEY,
        image TEXT,
        width INTEGER NOT NULL DEFAULT 0,
        height INTEGER NOT NULL DEFAULT 0,
        text TEXT NOT NULL,
        translation TEXT,
        from_lang TEXT,
        to_lang TEXT,
        created_at INTEGER NOT NULL
     );
     CREATE INDEX ocr_history_created ON ocr_history (created_at DESC);",
    // v5 — screenshots (copy / save / pin) history
    "CREATE TABLE screenshots (
        id INTEGER PRIMARY KEY,
        path TEXT NOT NULL,
        width INTEGER NOT NULL,
        height INTEGER NOT NULL,
        saved_path TEXT,
        created_at INTEGER NOT NULL
     );
     CREATE INDEX screenshots_created ON screenshots (created_at DESC);",
    // v6 — notes, todos and focus sessions (M5)
    "CREATE TABLE notes (
        id INTEGER PRIMARY KEY,
        title TEXT NOT NULL DEFAULT '',
        body TEXT NOT NULL DEFAULT '',
        color TEXT NOT NULL DEFAULT 'plain',
        pinned INTEGER NOT NULL DEFAULT 0,
        created_at INTEGER NOT NULL,
        updated_at INTEGER NOT NULL
     );
     CREATE TABLE todos (
        id INTEGER PRIMARY KEY,
        text TEXT NOT NULL,
        done INTEGER NOT NULL DEFAULT 0,
        sort REAL NOT NULL,
        due_at INTEGER,
        remind INTEGER NOT NULL DEFAULT 0,
        reminded INTEGER NOT NULL DEFAULT 0,
        created_at INTEGER NOT NULL,
        done_at INTEGER
     );
     CREATE INDEX todos_order ON todos (done, sort);
     CREATE TABLE focus_sessions (
        id INTEGER PRIMARY KEY,
        started_at INTEGER NOT NULL,
        ended_at INTEGER NOT NULL,
        minutes INTEGER NOT NULL
     );
     CREATE INDEX focus_ended ON focus_sessions (ended_at);
     INSERT INTO notes (title, body, created_at, updated_at) VALUES
        ('欢迎使用便签', '随手记点东西，停止输入后自动保存。' || char(10) || '悬浮窗用 Alt+Shift+N 呼出，可以折叠成胶囊。', 0, 0);",
];

pub struct Db(Mutex<Connection>);

impl Db {
    pub fn open(dir: &Path) -> Result<Self, Box<dyn std::error::Error>> {
        std::fs::create_dir_all(dir)?;
        let conn = Connection::open(dir.join("pocket.db"))?;
        conn.pragma_update(None, "journal_mode", "WAL")?;
        conn.pragma_update(None, "foreign_keys", "ON")?;
        migrate(&conn)?;
        Ok(Self(Mutex::new(conn)))
    }

    #[cfg(test)]
    pub fn open_in_memory() -> Self {
        let conn = Connection::open_in_memory().unwrap();
        migrate(&conn).unwrap();
        Self(Mutex::new(conn))
    }

    fn conn(&self) -> std::sync::MutexGuard<'_, Connection> {
        self.0.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Run `f` with the connection locked; SQL errors become user-facing strings.
    pub fn with<T>(&self, f: impl FnOnce(&Connection) -> rusqlite::Result<T>) -> Result<T, String> {
        f(&self.conn()).map_err(|e| format!("数据库错误：{e}"))
    }

    /// Write a consistent copy of the whole database (WAL included) to `dest`.
    pub fn backup_to(&self, dest: &Path) -> Result<(), String> {
        let c = self.conn();
        // Fold the WAL into the main file first so nothing lives only in pocket.db-wal.
        let _ = c.query_row("PRAGMA wal_checkpoint(TRUNCATE)", [], |_| Ok(()));
        let _ = std::fs::remove_file(dest);
        c.execute("VACUUM INTO ?1", params![dest.to_string_lossy()])
            .map(|_| ())
            .map_err(|e| format!("备份数据库失败：{e}"))
    }

    pub fn get_json<T: DeserializeOwned>(&self, key: &str) -> Option<T> {
        let raw: String = self
            .conn()
            .query_row("SELECT value FROM kv WHERE key = ?1", params![key], |r| r.get(0))
            .optional()
            .ok()
            .flatten()?;
        serde_json::from_str(&raw).ok()
    }

    pub fn set_json<T: Serialize>(&self, key: &str, value: &T) -> Result<(), String> {
        let raw = serde_json::to_string(value).map_err(|e| e.to_string())?;
        self.conn()
            .execute(
                "INSERT INTO kv (key, value) VALUES (?1, ?2)
                 ON CONFLICT(key) DO UPDATE SET value = excluded.value",
                params![key, raw],
            )
            .map(|_| ())
            .map_err(|e| format!("保存失败：{e}"))
    }
}

fn migrate(conn: &Connection) -> rusqlite::Result<()> {
    let applied: i64 = conn.pragma_query_value(None, "user_version", |r| r.get(0))?;
    for (i, sql) in MIGRATIONS.iter().enumerate().skip(applied as usize) {
        let tx = conn.unchecked_transaction()?;
        tx.execute_batch(sql)?;
        tx.pragma_update(None, "user_version", (i + 1) as i64)?;
        tx.commit()?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn backup_copies_data() {
        let dir = std::env::temp_dir().join(format!("pocket-backup-test-{}", std::process::id()));
        let db = Db::open(&dir).unwrap();
        db.set_json("k", &42).unwrap();
        let dest = dir.join("copy.db");
        db.backup_to(&dest).unwrap();
        let copy = Connection::open(&dest).unwrap();
        let v: String = copy.query_row("SELECT value FROM kv WHERE key='k'", [], |r| r.get(0)).unwrap();
        assert_eq!(v, "42");
        drop(copy);
        drop(db);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn json_roundtrip_and_overwrite() {
        let db = Db::open_in_memory();
        assert_eq!(db.get_json::<Vec<u32>>("k"), None);
        db.set_json("k", &vec![1, 2]).unwrap();
        db.set_json("k", &vec![3]).unwrap();
        assert_eq!(db.get_json::<Vec<u32>>("k"), Some(vec![3]));
    }

    #[test]
    fn migrations_are_idempotent() {
        let conn = Connection::open_in_memory().unwrap();
        migrate(&conn).unwrap();
        migrate(&conn).unwrap();
        let v: i64 = conn.pragma_query_value(None, "user_version", |r| r.get(0)).unwrap();
        assert_eq!(v as usize, MIGRATIONS.len());
    }
}
