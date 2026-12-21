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
use std::path::{Path, PathBuf};
use std::sync::Arc;

fn guess_mime(path: &Path) -> String {
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_lowercase();
    match ext.as_str() {
        "jpg" | "jpeg" => "image/jpeg",
        "png" => "image/png",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "bmp" => "image/bmp",
        "pdf" => "application/pdf",
        "doc" => "application/msword",
        "docx" => "application/vnd.openxmlformats-officedocument.wordprocessingml.document",
        "xls" => "application/vnd.ms-excel",
        "xlsx" => "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
        "csv" => "text/csv",
        "txt" | "md" => "text/plain",
        "zip" => "application/zip",
        "rar" => "application/vnd.rar",
        "7z" => "application/x-7z-compressed",
        "mp4" => "video/mp4",
        "mov" => "video/quicktime",
        "avi" => "video/x-msvideo",
        "webm" => "video/webm",
        "mp3" => "audio/mpeg",
        "wav" => "audio/wav",
        _ => "application/octet-stream",
    }
    .into()
}

fn insert_blob_bytes(
    db: &Connection,
    paths: &AppPaths,
    name: &str,
    mime: &str,
    bytes: &[u8],
) -> AppResult<Value> {
    if bytes.len() > MAX_FILE_SIZE {
        return Err(AppError::msg(format!("文件超过 20MB：{}", name)));
    }
    let lower = mime.to_lowercase();
    if lower.starts_with("text/html")
        || lower.starts_with("image/svg")
        || lower.starts_with("application/xhtml")
    {
        return Err(AppError::msg(format!("不支持上传网页类文件：{}", name)));
    }
    let kind = if lower.starts_with("image/") {
        "image"
    } else {
        "file"
    };
    let id = new_id("b");
    let created = now_iso();
    let name = {
        let n = name.trim();
        let n = if n.is_empty() { "未命名" } else { n };
        n.chars().take(120).collect::<String>()
    };
    std::fs::write(paths.blob_path(&id), bytes)?;
    db.execute(
        "INSERT INTO blobs(id, name, type, size, kind, created_at, w, h) VALUES(?1,?2,?3,?4,?5,?6,?7,?8)",
        params![id, name, mime, bytes.len() as i64, kind, created, 0_i64, 0_i64],
    )?;
    Ok(json!({
        "id": id,
        "name": name,
        "type": mime,
        "size": bytes.len(),
        "kind": kind,
        "createdAt": created,
        "w": 0,
        "h": 0,
    }))
}

fn collect_folder_files(root: &Path, out: &mut Vec<PathBuf>, depth: u32) -> AppResult<()> {
    if depth > 2 {
        return Ok(());
    }
    let entries = std::fs::read_dir(root)
        .map_err(|e| AppError::msg(format!("无法读取文件夹：{}", e)))?;
    for ent in entries.flatten() {
        let p = ent.path();
        if p.is_dir() {
            collect_folder_files(&p, out, depth + 1)?;
        } else if p.is_file() {
            out.push(p);
        }
        if out.len() >= 200 {
            break;
        }
    }
    Ok(())
}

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
        let mut item = insert_blob_bytes(&db, &state.paths, &f.name, &mime, &bytes)?;
        if let Some(obj) = item.as_object_mut() {
            obj.insert("w".into(), json!(f.w.unwrap_or(0)));
            obj.insert("h".into(), json!(f.h.unwrap_or(0)));
        }
        if f.w.unwrap_or(0) != 0 || f.h.unwrap_or(0) != 0 {
            let id = str_field(&item, "id");
            let _ = db.execute(
                "UPDATE blobs SET w=?1, h=?2 WHERE id=?3",
                params![f.w.unwrap_or(0), f.h.unwrap_or(0), id],
            );
        }
        out.push(item);
    }
    Ok(json!({ "ok": true, "list": out }))
}

/// 从本机路径导入（文件选择器 / 文件夹扫描）
#[tauri::command]
pub fn import_local_paths(
    state: tauri::State<'_, Arc<AppState>>,
    token: String,
    paths: Vec<String>,
) -> AppResult<Value> {
    let db = state.db.lock();
    require_auth(&db, &token)?;
    let mut out = Vec::new();
    let mut skipped = 0;
    for raw in paths {
        let path = PathBuf::from(raw.trim());
        if !path.is_file() {
            skipped += 1;
            continue;
        }
        let meta = std::fs::metadata(&path)
            .map_err(|e| AppError::msg(format!("读取失败：{}", e)))?;
        if meta.len() as usize > MAX_FILE_SIZE {
            skipped += 1;
            continue;
        }
        let bytes = std::fs::read(&path)
            .map_err(|e| AppError::msg(format!("读取失败 {}：{}", path.display(), e)))?;
        let name = path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("未命名")
            .to_string();
        let mime = guess_mime(&path);
        match insert_blob_bytes(&db, &state.paths, &name, &mime, &bytes) {
            Ok(item) => out.push(item),
            Err(_) => skipped += 1,
        }
        if out.len() >= 100 {
            break;
        }
    }
    Ok(json!({ "ok": true, "list": out, "imported": out.len(), "skipped": skipped }))
}

#[tauri::command]
pub fn import_local_folder(
    state: tauri::State<'_, Arc<AppState>>,
    token: String,
    folder: String,
) -> AppResult<Value> {
    let root = PathBuf::from(folder.trim());
    if !root.is_dir() {
        return Err(AppError::msg("请选择有效的文件夹"));
    }
    let mut files = Vec::new();
    collect_folder_files(&root, &mut files, 0)?;
    let paths: Vec<String> = files
        .into_iter()
        .map(|p| p.to_string_lossy().to_string())
        .collect();
    import_local_paths(state, token, paths)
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

fn blob_meta_name(db: &Connection, id: &str) -> AppResult<(bool, String)> {
    let meta = list_blob_metas(db)?
        .into_iter()
        .find(|b| str_field(b, "id") == id)
        .ok_or_else(|| AppError::msg("文件不存在"))?;
    Ok((true, str_field(&meta, "name")))
}

fn safe_file_name(name: &str) -> String {
    let n = name.trim();
    let n = if n.is_empty() { "导出文件" } else { n };
    n.chars()
        .map(|c| match c {
            '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*' => '_',
            _ => c,
        })
        .take(100)
        .collect()
}

/// 导出到用户选定的本机路径（可再拖进微信）
#[tauri::command]
pub fn export_blob(
    state: tauri::State<'_, Arc<AppState>>,
    token: String,
    id: String,
    path: String,
) -> AppResult<Value> {
    let db = state.db.lock();
    require_auth(&db, &token)?;
    let (_, _) = blob_meta_name(&db, &id)?;
    let src = state.paths.blob_path(&id);
    if !src.exists() {
        return Err(AppError::msg("文件内容丢失，请重新上传"));
    }
    let dest = PathBuf::from(path.trim());
    if let Some(parent) = dest.parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent)?;
        }
    }
    std::fs::copy(&src, &dest)
        .map_err(|e| AppError::msg(format!("导出失败：{}", e)))?;
    Ok(json!({ "ok": true, "path": dest.to_string_lossy() }))
}

/// 落到应用导出目录（原文件名），供打开 / 拖到微信
#[tauri::command]
pub fn materialize_blob(
    state: tauri::State<'_, Arc<AppState>>,
    token: String,
    id: String,
) -> AppResult<Value> {
    let db = state.db.lock();
    require_auth(&db, &token)?;
    let (_, name) = blob_meta_name(&db, &id)?;
    let src = state.paths.blob_path(&id);
    if !src.exists() {
        return Err(AppError::msg("文件内容丢失，请重新上传"));
    }
    let export_dir = state.paths.root.join("exports");
    std::fs::create_dir_all(&export_dir)?;
    let dest = export_dir.join(safe_file_name(&name));
    std::fs::copy(&src, &dest)
        .map_err(|e| AppError::msg(format!("准备文件失败：{}", e)))?;
    Ok(json!({
        "ok": true,
        "path": dest.to_string_lossy(),
        "name": name,
    }))
}

/// 用系统默认程序打开（PDF / Excel / Word 等）
#[tauri::command]
pub fn open_blob(
    app: tauri::AppHandle,
    state: tauri::State<'_, Arc<AppState>>,
    token: String,
    id: String,
) -> AppResult<Value> {
    let data = materialize_blob(state, token, id)?;
    let path = data
        .get("path")
        .and_then(|v| v.as_str())
        .ok_or_else(|| AppError::msg("无法准备文件"))?
        .to_string();
    tauri_plugin_opener::OpenerExt::opener(&app)
        .open_path(path.clone(), None::<&str>)
        .map_err(|e| AppError::msg(format!("打开失败：{}", e)))?;
    Ok(json!({ "ok": true, "path": path }))
}

/// 在资源管理器中显示，方便拖到微信
#[tauri::command]
pub fn reveal_blob(
    app: tauri::AppHandle,
    state: tauri::State<'_, Arc<AppState>>,
    token: String,
    id: String,
) -> AppResult<Value> {
    let data = materialize_blob(state, token, id)?;
    let path = data
        .get("path")
        .and_then(|v| v.as_str())
        .ok_or_else(|| AppError::msg("无法准备文件"))?
        .to_string();
    let revealed = tauri_plugin_opener::OpenerExt::opener(&app)
        .reveal_item_in_dir(&path)
        .is_ok();
    if !revealed {
        #[cfg(windows)]
        {
            std::process::Command::new("explorer")
                .args(["/select,", &path])
                .spawn()
                .map_err(|e| AppError::msg(format!("打开文件夹失败：{}", e)))?;
        }
        #[cfg(not(windows))]
        {
            let parent = PathBuf::from(&path)
                .parent()
                .map(|p| p.to_path_buf())
                .unwrap_or_else(|| PathBuf::from("."));
            tauri_plugin_opener::OpenerExt::opener(&app)
                .open_path(parent.to_string_lossy().to_string(), None::<&str>)
                .map_err(|e| AppError::msg(format!("打开文件夹失败：{}", e)))?;
        }
    }
    Ok(json!({ "ok": true, "path": path }))
}
