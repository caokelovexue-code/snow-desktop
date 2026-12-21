use crate::error::{AppError, AppResult};
use rusqlite::{params, Connection};
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};

pub const DEFAULT_USER: &str = "admin";
pub const DEFAULT_PASS: &str = "snow123456";
pub const MAX_FILE_SIZE: usize = 20 * 1024 * 1024;

pub struct AppPaths {
    pub root: PathBuf,
    pub db: PathBuf,
    pub blobs: PathBuf,
}

impl AppPaths {
    pub fn resolve(app_data: &Path) -> AppResult<Self> {
        let root = app_data.join("snow-workbench");
        let blobs = root.join("blobs");
        std::fs::create_dir_all(&blobs)?;
        Ok(Self {
            db: root.join("snow.db"),
            root,
            blobs,
        })
    }

    pub fn blob_path(&self, id: &str) -> PathBuf {
        self.blobs.join(id)
    }
}

pub fn hash_password(pass: &str) -> String {
    let mut h = Sha256::new();
    h.update(pass.as_bytes());
    hex::encode(h.finalize())
}

pub fn open_db(path: &Path) -> AppResult<Connection> {
    let conn = Connection::open(path)?;
    conn.execute_batch(
        "
        PRAGMA journal_mode=WAL;
        PRAGMA foreign_keys=ON;
        CREATE TABLE IF NOT EXISTS settings (
          key TEXT PRIMARY KEY,
          value TEXT NOT NULL
        );
        CREATE TABLE IF NOT EXISTS records (
          id TEXT PRIMARY KEY,
          data TEXT NOT NULL,
          updated_at TEXT NOT NULL
        );
        CREATE TABLE IF NOT EXISTS kb_articles (
          id TEXT PRIMARY KEY,
          data TEXT NOT NULL,
          updated_at TEXT NOT NULL
        );
        CREATE TABLE IF NOT EXISTS blobs (
          id TEXT PRIMARY KEY,
          name TEXT NOT NULL,
          type TEXT NOT NULL,
          size INTEGER NOT NULL,
          kind TEXT NOT NULL,
          created_at TEXT NOT NULL,
          w INTEGER NOT NULL DEFAULT 0,
          h INTEGER NOT NULL DEFAULT 0
        );
        CREATE TABLE IF NOT EXISTS sessions (
          token TEXT PRIMARY KEY,
          created_at TEXT NOT NULL
        );
        CREATE TABLE IF NOT EXISTS phrases (
          id TEXT PRIMARY KEY,
          title TEXT NOT NULL,
          category TEXT NOT NULL DEFAULT '常用',
          shortcut TEXT NOT NULL DEFAULT '',
          content TEXT NOT NULL,
          pinned INTEGER NOT NULL DEFAULT 0,
          updated_at TEXT NOT NULL
        );
        ",
    )?;
    migrate_payload(&conn)?;
    ensure_default_auth(&conn)?;
    Ok(conn)
}

fn column_exists(conn: &Connection, table: &str, column: &str) -> AppResult<bool> {
    let mut stmt = conn.prepare(&format!("PRAGMA table_info({table})"))?;
    let rows = stmt.query_map([], |r| r.get::<_, String>(1))?;
    for row in rows {
        if row? == column {
            return Ok(true);
        }
    }
    Ok(false)
}

/// 把 records / kb 的 JSON 迁到压缩 BLOB 列 payload，旧 data 文本仍可读
fn migrate_payload(conn: &Connection) -> AppResult<()> {
    for table in ["records", "kb_articles"] {
        if !column_exists(conn, table, "payload")? {
            conn.execute(
                &format!("ALTER TABLE {table} ADD COLUMN payload BLOB"),
                [],
            )?;
        }
        // 把还只有 data、没有 payload 的行压进去
        let sql = format!(
            "SELECT id, data FROM {table} WHERE (payload IS NULL OR length(payload) = 0) AND data IS NOT NULL AND length(data) > 0"
        );
        let mut stmt = conn.prepare(&sql)?;
        let rows: Vec<(String, String)> = stmt
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
            .collect::<Result<Vec<_>, _>>()?;
        drop(stmt);
        for (id, data) in rows {
            if let Ok(v) = serde_json::from_str::<serde_json::Value>(&data) {
                let packed = crate::compress::pack_json(&v)?;
                conn.execute(
                    &format!("UPDATE {table} SET payload = ?1 WHERE id = ?2"),
                    params![packed, id],
                )?;
            }
        }
    }
    // 适度压缩数据库文件
    let _ = conn.execute_batch("PRAGMA auto_vacuum=INCREMENTAL; PRAGMA incremental_vacuum(64);");
    Ok(())
}

fn ensure_default_auth(conn: &Connection) -> AppResult<()> {
    let exists: bool = conn.query_row(
        "SELECT COUNT(1) FROM settings WHERE key = 'pass_hash'",
        [],
        |r| Ok(r.get::<_, i64>(0)? > 0),
    )?;
    if !exists {
        set_setting(conn, "username", DEFAULT_USER)?;
        set_setting(conn, "pass_hash", &hash_password(DEFAULT_PASS))?;
        set_setting(conn, "agent", "")?;
        set_setting(conn, "always_on_top", "1")?;
        set_setting(conn, "kb_seeded", "0")?;
    }
    Ok(())
}

pub fn get_setting(conn: &Connection, key: &str) -> AppResult<Option<String>> {
    let mut stmt = conn.prepare("SELECT value FROM settings WHERE key = ?1")?;
    let mut rows = stmt.query(params![key])?;
    if let Some(row) = rows.next()? {
        Ok(Some(row.get(0)?))
    } else {
        Ok(None)
    }
}

pub fn set_setting(conn: &Connection, key: &str, value: &str) -> AppResult<()> {
    conn.execute(
        "INSERT INTO settings(key, value) VALUES(?1, ?2)
         ON CONFLICT(key) DO UPDATE SET value = excluded.value",
        params![key, value],
    )?;
    Ok(())
}

pub fn now_iso() -> String {
    chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Millis, true)
}

pub fn new_id(prefix: &str) -> String {
    let n = uuid::Uuid::new_v4().simple().to_string();
    format!("{}_{}", prefix, &n[..10])
}

pub fn require_auth(conn: &Connection, token: &str) -> AppResult<()> {
    if token.is_empty() {
        return Err(AppError::msg("未登录或登录已失效，请重新登录"));
    }
    let ok: bool = conn.query_row(
        "SELECT COUNT(1) FROM sessions WHERE token = ?1",
        params![token],
        |r| Ok(r.get::<_, i64>(0)? > 0),
    )?;
    if !ok {
        return Err(AppError::msg("未登录或登录已失效，请重新登录"));
    }
    Ok(())
}
