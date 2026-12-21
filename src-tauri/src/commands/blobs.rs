use crate::commands::kb::load_kb;
use crate::commands::records::load_records;
use crate::db::{new_id, now_iso, require_auth, AppPaths, MAX_FILE_SIZE};
use crate::error::{AppError, AppResult};
use crate::state::AppState;
use base64::{engine::general_purpose::STANDARD, Engine};
use rusqlite::{params, Connection};
use serde::Deserialize;
use serde_json::{json, Value};
use std::collections::HashSet;
use std::sync::Arc;

fn str_field(v: &Value, key: &str) -> String {
    v.get(key)
        .and_then(|x| x.as_str())
        .unwrap_or("")
        .trim()
        .to_string()
}

fn list_field(v: &Value, key: &str) -> Vec<String> {
    v.get(key)
        .and_then(|x| x.as_array())
        .map(|arr| {
            arr.iter()
                .filter_map(|i| i.as_str().map(|s| s.to_string()))
                .collect()
        })
        .unwrap_or_default()
}

pub fn referenced_ids_of(item: &Value) -> HashSet<String> {
    let mut ids = HashSet::new();
    for key in ["images", "files"] {
        for v in list_field(item, key) {
            if !v.starts_with("data:") {
                ids.insert(v);
            }
        }
    }
    let hay = serde_json::to_string(item).unwrap_or_default();
    let marker = "/api/blob/";
    let mut start = 0;
    while let Some(pos) = hay[start..].find(marker) {
        let i = start + pos + marker.len();
        let rest = &hay[i..];
        let id: String = rest
            .chars()
            .take_while(|c| c.is_ascii_alphanumeric() || *c == '_')
            .collect();
        if id.starts_with("b_") {
            ids.insert(id);
        }
        start = i;
    }
    ids
}

pub fn used_blob_ids(conn: &Connection) -> AppResult<HashSet<String>> {
    let mut ids = HashSet::new();
    for r in load_records(conn)? {
        ids.extend(referenced_ids_of(&r));
    }
    for a in load_kb(conn)? {
        ids.extend(referenced_ids_of(&a));
    }
    Ok(ids)
}

pub fn remove_unreferenced(
    conn: &Connection,
    paths: &AppPaths,
    candidate: &HashSet<String>,
) -> AppResult<usize> {
    let safe = used_blob_ids(conn)?;
    let mut n = 0;
    for id in candidate {
        if safe.contains(id) {
            continue;
        }
        conn.execute("DELETE FROM blobs WHERE id = ?1", params![id])?;
        let p = paths.blob_path(id);
        if p.exists() {
            let _ = std::fs::remove_file(p);
        }
        n += 1;
    }
    Ok(n)
}

pub fn list_blob_metas(conn: &Connection) -> AppResult<Vec<Value>> {
    let mut stmt = conn.prepare(
        "SELECT id, name, type, size, kind, created_at, w, h FROM blobs ORDER BY created_at DESC",
    )?;
    let rows = stmt.query_map([], |r| {
        Ok(json!({
            "id": r.get::<_, String>(0)?,
            "name": r.get::<_, String>(1)?,
            "type": r.get::<_, String>(2)?,
            "size": r.get::<_, i64>(3)?,
            "kind": r.get::<_, String>(4)?,
            "createdAt": r.get::<_, String>(5)?,
            "w": r.get::<_, i64>(6)?,
            "h": r.get::<_, i64>(7)?,
        }))
    })?;
    let mut out = Vec::new();
    for row in rows {
        out.push(row?);
    }
    Ok(out)
}

#[tauri::command]
pub fn list_blobs(state: tauri::State<'_, Arc<AppState>>, token: String) -> AppResult<Value> {
    let db = state.db.lock();
    require_auth(&db, &token)?;
    Ok(Value::Array(list_blob_metas(&db)?))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UploadItem {
    pub name: String,
    pub mime: String,
    pub data_base64: String,
    pub w: Option<i64>,
    pub h: Option<i64>,
}

#[tauri::command]
pub fn upload_blobs(
    state: tauri::State<'_, Arc<AppState>>,
    token: String,
    files: Vec<UploadItem>,
) -> AppResult<Value> {
    let db = state.db.lock();
    require_auth(&db, &token)?;
    let mut out = Vec::new();
    for f in files {
        let bytes = STANDARD
            .decode(f.data_base64.trim())
            .map_err(|e| AppError::msg(format!("文件解码失败：{}", e)))?;
        if bytes.len() > MAX_FILE_SIZE {
            return Err(AppError::msg(format!("文件超过 20MB：{}", f.name)));
        }
        let mime = if f.mime.is_empty() {
            "application/octet-stream".into()
        } else {
            f.mime.clone()
        };
        let lower = mime.to_lowercase();
        if lower.starts_with("text/html")
            || lower.starts_with("image/svg")
            || lower.starts_with("application/xhtml")
        {
            return Err(AppError::msg(format!("不支持上传网页类文件：{}", f.name)));
        }
        let kind = if lower.starts_with("image/") {
            "image"
        } else {
            "file"
        };
        let id = new_id("b");
        let created = now_iso();
        let name = {
            let n = f.name.trim();
            let n = if n.is_empty() { "未命名" } else { n };
            n.chars().take(120).collect::<String>()
        };
        let path = state.paths.blob_path(&id);
        std::fs::write(&path, &bytes)?;
        db.execute(
            "INSERT INTO blobs(id, name, type, size, kind, created_at, w, h) VALUES(?1,?2,?3,?4,?5,?6,?7,?8)",
            params![
                id,
                name,
                mime,
                bytes.len() as i64,
                kind,
                created,
                f.w.unwrap_or(0),
                f.h.unwrap_or(0)
            ],
        )?;
        out.push(json!({
            "id": id,
            "name": name,
            "type": mime,
            "size": bytes.len(),
            "kind": kind,
            "createdAt": created,
            "w": f.w.unwrap_or(0),
            "h": f.h.unwrap_or(0),
        }));
    }
    Ok(json!({ "ok": true, "list": out }))
}

#[tauri::command]
pub fn delete_blobs(
    state: tauri::State<'_, Arc<AppState>>,
    token: String,
    ids: Vec<String>,
) -> AppResult<Value> {
    let db = state.db.lock();
    require_auth(&db, &token)?;
    for id in ids {
        db.execute("DELETE FROM blobs WHERE id = ?1", params![id])?;
        let p = state.paths.blob_path(&id);
        if p.exists() {
            let _ = std::fs::remove_file(p);
        }
    }
    Ok(json!({ "ok": true }))
}

#[tauri::command]
pub fn rename_blob(
    state: tauri::State<'_, Arc<AppState>>,
    token: String,
    id: String,
    name: String,
) -> AppResult<Value> {
    let db = state.db.lock();
    require_auth(&db, &token)?;
    let name = {
        let n = name.trim();
        let n = if n.is_empty() { "未命名" } else { n };
        n.chars().take(120).collect::<String>()
    };
    let n = db.execute(
        "UPDATE blobs SET name = ?1 WHERE id = ?2",
        params![name, id],
    )?;
    if n == 0 {
        return Err(AppError::msg("文件不存在"));
    }
    let meta = list_blob_metas(&db)?
        .into_iter()
        .find(|b| str_field(b, "id") == id)
        .ok_or_else(|| AppError::msg("文件不存在"))?;
    Ok(json!({ "ok": true, "item": meta }))
}

#[tauri::command]
pub fn cleanup_blobs(state: tauri::State<'_, Arc<AppState>>, token: String) -> AppResult<Value> {
    let db = state.db.lock();
    require_auth(&db, &token)?;
    let safe = used_blob_ids(&db)?;
    let all = list_blob_metas(&db)?;
    let mut deleted = 0;
    for b in all {
        let id = str_field(&b, "id");
        if safe.contains(&id) {
            continue;
        }
        db.execute("DELETE FROM blobs WHERE id = ?1", params![id])?;
        let p = state.paths.blob_path(&id);
        if p.exists() {
            let _ = std::fs::remove_file(p);
        }
        deleted += 1;
    }
    Ok(json!({ "ok": true, "deleted": deleted }))
}

#[tauri::command]
pub fn blob_path(state: tauri::State<'_, Arc<AppState>>, token: String, id: String) -> AppResult<String> {
    let db = state.db.lock();
    require_auth(&db, &token)?;
    let exists: bool = db.query_row(
        "SELECT COUNT(1) FROM blobs WHERE id = ?1",
        params![id],
        |r| Ok(r.get::<_, i64>(0)? > 0),
    )?;
    if !exists {
        return Err(AppError::msg("文件不存在"));
    }
    let p = state.paths.blob_path(&id);
    if !p.exists() {
        return Err(AppError::msg("文件不存在"));
    }
    Ok(p.to_string_lossy().to_string())
}

#[tauri::command]
pub fn read_blob_base64(
    state: tauri::State<'_, Arc<AppState>>,
    token: String,
    id: String,
) -> AppResult<Value> {
    let db = state.db.lock();
    require_auth(&db, &token)?;
    let meta = list_blob_metas(&db)?
        .into_iter()
        .find(|b| str_field(b, "id") == id)
        .ok_or_else(|| AppError::msg("文件不存在"))?;
    let bytes = std::fs::read(state.paths.blob_path(&id))?;
    Ok(json!({
        "ok": true,
        "meta": meta,
        "dataBase64": STANDARD.encode(bytes),
    }))
}
