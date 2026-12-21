use crate::commands::blobs::{referenced_ids_of, remove_unreferenced};
use crate::compress::{pack_json, unpack_json_from_row};
use crate::db::{get_setting, new_id, now_iso, require_auth, set_setting};
use crate::error::{AppError, AppResult};
use crate::state::AppState;
use rusqlite::{params, Connection, OptionalExtension};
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

fn normalize_article(item: &Value) -> Value {
    let now = now_iso();
    let mut out = item.clone();
    let obj = out.as_object_mut().unwrap();
    let created = str_field(item, "createdAt");
    obj.insert(
        "createdAt".into(),
        json!(if created.is_empty() {
            now.clone()
        } else {
            created
        }),
    );
    obj.insert("updatedAt".into(), json!(now));
    obj.insert("author".into(), json!(str_field(item, "author")));
    obj.insert("title".into(), json!(str_field(item, "title")));
    let cat = str_field(item, "category");
    obj.insert(
        "category".into(),
        json!(if cat.is_empty() {
            "未分类".into()
        } else {
            cat
        }),
    );
    let tags = item
        .get("tags")
        .and_then(|x| x.as_array())
        .map(|arr| {
            arr.iter()
                .filter_map(|t| t.as_str().map(|s| s.trim().to_string()))
                .filter(|s| !s.is_empty())
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();
    obj.insert("tags".into(), json!(tags));
    obj.insert("summary".into(), json!(str_field(item, "summary")));
    obj.insert(
        "content".into(),
        json!(item
            .get("content")
            .and_then(|x| x.as_str())
            .unwrap_or("")
            .to_string()),
    );
    obj.insert("images".into(), json!(list_field(item, "images")));
    obj.insert("files".into(), json!(list_field(item, "files")));
    let links = item
        .get("links")
        .and_then(|x| x.as_array())
        .cloned()
        .unwrap_or_default()
        .into_iter()
        .map(|l| {
            json!({
                "name": str_field(&l, "name"),
                "url": str_field(&l, "url"),
            })
        })
        .collect::<Vec<_>>();
    obj.insert("links".into(), json!(links));
    obj.insert(
        "relatedCategories".into(),
        json!(list_field(item, "relatedCategories")),
    );
    obj.insert("models".into(), json!(str_field(item, "models")));
    obj.insert(
        "pinned".into(),
        json!(item.get("pinned").and_then(|x| x.as_bool()).unwrap_or(false)),
    );
    out
}

pub fn lean_article(full: &Value) -> Value {
    let content = full
        .get("content")
        .and_then(|x| x.as_str())
        .unwrap_or("")
        .to_string();
    json!({
        "id": str_field(full, "id"),
        "createdAt": str_field(full, "createdAt"),
        "updatedAt": str_field(full, "updatedAt"),
        "author": str_field(full, "author"),
        "title": str_field(full, "title"),
        "category": str_field(full, "category"),
        "tags": full.get("tags").cloned().unwrap_or_else(|| json!([])),
        "summary": str_field(full, "summary"),
        "models": str_field(full, "models"),
        "pinned": full.get("pinned").and_then(|x| x.as_bool()).unwrap_or(false),
        "images": list_field(full, "images"),
        "files": list_field(full, "files"),
        "links": full.get("links").cloned().unwrap_or_else(|| json!([])),
        "relatedCategories": list_field(full, "relatedCategories"),
        "content": "",
        "contentLen": content.chars().count(),
        "lean": true,
    })
}

fn decode_row(payload: Option<Vec<u8>>, data: Option<String>) -> AppResult<Value> {
    unpack_json_from_row(payload, data)
}

pub fn load_kb_item(conn: &Connection, id: &str) -> AppResult<Option<Value>> {
    conn.query_row(
        "SELECT payload, data FROM kb_articles WHERE id = ?1",
        params![id],
        |r| Ok((r.get::<_, Option<Vec<u8>>>(0)?, r.get::<_, Option<String>>(1)?)),
    )
    .optional()?
    .map(|(p, d)| decode_row(p, d))
    .transpose()
}

pub fn load_kb(conn: &Connection) -> AppResult<Vec<Value>> {
    let mut stmt =
        conn.prepare("SELECT payload, data FROM kb_articles ORDER BY updated_at DESC")?;
    let rows = stmt.query_map([], |r| {
        Ok((r.get::<_, Option<Vec<u8>>>(0)?, r.get::<_, Option<String>>(1)?))
    })?;
    let mut out = Vec::new();
    for row in rows {
        let (p, d) = row?;
        out.push(decode_row(p, d)?);
    }
    Ok(out)
}

fn upsert_kb(conn: &Connection, item: &Value) -> AppResult<()> {
    let id = str_field(item, "id");
    let updated = str_field(item, "updatedAt");
    let packed = pack_json(item)?;
    conn.execute(
        "INSERT INTO kb_articles(id, data, updated_at, payload) VALUES(?1, '', ?2, ?3)
         ON CONFLICT(id) DO UPDATE SET updated_at = excluded.updated_at, payload = excluded.payload, data = ''",
        params![id, updated, packed],
    )?;
    Ok(())
}

fn list_kb_lean(conn: &Connection) -> AppResult<Vec<Value>> {
    let mut stmt =
        conn.prepare("SELECT payload, data FROM kb_articles ORDER BY updated_at DESC")?;
    let rows = stmt.query_map([], |r| {
        Ok((r.get::<_, Option<Vec<u8>>>(0)?, r.get::<_, Option<String>>(1)?))
    })?;
    let mut out = Vec::new();
    for row in rows {
        let (p, d) = row?;
        out.push(lean_article(&decode_row(p, d)?));
    }
    out.sort_by(|a, b| {
        let pa = a.get("pinned").and_then(|x| x.as_bool()).unwrap_or(false);
        let pb = b.get("pinned").and_then(|x| x.as_bool()).unwrap_or(false);
        pb.cmp(&pa).then(
            str_field(b, "updatedAt")
                .cmp(&str_field(a, "updatedAt")),
        )
    });
    Ok(out)
}

#[tauri::command]
pub fn list_kb(state: tauri::State<'_, Arc<AppState>>, token: String) -> AppResult<Value> {
    let db = state.db.lock();
    require_auth(&db, &token)?;
    let list = list_kb_lean(&db)?;
    let seeded = get_setting(&db, "kb_seeded")?.unwrap_or_else(|| "0".into());
    if list.is_empty() && seeded == "0" {
        set_setting(&db, "kb_seeded", "1")?;
    }
    Ok(Value::Array(list))
}

#[tauri::command]
pub fn get_kb(
    state: tauri::State<'_, Arc<AppState>>,
    token: String,
    id: String,
) -> AppResult<Value> {
    let db = state.db.lock();
    require_auth(&db, &token)?;
    load_kb_item(&db, &id)?.ok_or_else(|| AppError::msg("知识不存在"))
}

#[tauri::command]
pub fn save_kb(
    state: tauri::State<'_, Arc<AppState>>,
    token: String,
    item: Value,
) -> AppResult<Value> {
    let db = state.db.lock();
    require_auth(&db, &token)?;
    let mut item = normalize_article(&item);
    if str_field(&item, "title").is_empty() {
        return Err(AppError::msg("请填写知识标题"));
    }
    let id = str_field(&item, "id");
    if !id.is_empty() {
        if let Some(prev) = load_kb_item(&db, &id)? {
            let created = str_field(&prev, "createdAt");
            item.as_object_mut()
                .unwrap()
                .insert("createdAt".into(), json!(created));
        }
    } else {
        let nid = new_id("k");
        let updated = str_field(&item, "updatedAt");
        item.as_object_mut()
            .unwrap()
            .insert("id".into(), json!(nid));
        item.as_object_mut()
            .unwrap()
            .insert("createdAt".into(), json!(updated));
    }
    upsert_kb(&db, &item)?;
    Ok(json!({ "ok": true, "item": lean_article(&item), "list": list_kb_lean(&db)? }))
}

#[tauri::command]
pub fn delete_kb(
    state: tauri::State<'_, Arc<AppState>>,
    token: String,
    id: String,
) -> AppResult<Value> {
    delete_kb_many(state, token, vec![id])
}

#[tauri::command]
pub fn delete_kb_many(
    state: tauri::State<'_, Arc<AppState>>,
    token: String,
    ids: Vec<String>,
) -> AppResult<Value> {
    let db = state.db.lock();
    require_auth(&db, &token)?;
    let mut blob_ids = HashSet::new();
    let mut deleted = 0;
    for id in ids {
        if id.trim().is_empty() {
            continue;
        }
        if let Some(a) = load_kb_item(&db, &id)? {
            blob_ids.extend(referenced_ids_of(&a));
        }
        deleted += db.execute("DELETE FROM kb_articles WHERE id = ?1", params![id])?;
    }
    remove_unreferenced(&db, &state.paths, &blob_ids)?;
    Ok(json!({ "ok": true, "deleted": deleted, "list": list_kb_lean(&db)? }))
}

#[tauri::command]
pub fn seed_kb(
    state: tauri::State<'_, Arc<AppState>>,
    token: String,
    articles: Vec<Value>,
) -> AppResult<Value> {
    let db = state.db.lock();
    require_auth(&db, &token)?;
    let existing = load_kb(&db)?;
    let have: HashSet<String> = existing.iter().map(|a| str_field(a, "title")).collect();
    let mut added = 0;
    for raw in articles {
        let mut item = normalize_article(&raw);
        let title = str_field(&item, "title");
        if title.is_empty() || have.contains(&title) {
            continue;
        }
        if str_field(&item, "id").is_empty() {
            item.as_object_mut()
                .unwrap()
                .insert("id".into(), json!(new_id("k")));
        }
        upsert_kb(&db, &item)?;
        added += 1;
    }
    set_setting(&db, "kb_seeded", "1")?;
    Ok(json!({ "ok": true, "list": list_kb_lean(&db)?, "added": added }))
}
