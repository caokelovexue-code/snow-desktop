use crate::commands::blobs::{referenced_ids_of, remove_unreferenced};
use crate::compress::{pack_json, unpack_json_from_row};
use crate::db::{new_id, now_iso, require_auth};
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

fn normalize_record(item: &Value) -> Value {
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
    obj.insert("updatedAt".into(), json!(now.clone()));
    for k in [
        "agent", "customer", "contact", "platform", "orderNo", "brand", "model", "serial",
        "purchaseDate", "warranty", "diagnosis", "mode", "pressure", "mask", "tags", "issue",
        "detail", "handleMethod", "responsibility", "solution", "cost", "satisfaction",
        "followUpDate", "chatLog", "lesson",
    ] {
        obj.insert(k.into(), json!(str_field(item, k)));
    }
    let date = str_field(item, "date");
    obj.insert(
        "date".into(),
        json!(if date.is_empty() {
            now[..10].to_string()
        } else {
            date
        }),
    );
    let cat = str_field(item, "category");
    obj.insert(
        "category".into(),
        json!(if cat.is_empty() { "其他".into() } else { cat }),
    );
    let urg = str_field(item, "urgency");
    obj.insert(
        "urgency".into(),
        json!(if urg.is_empty() {
            "一般".into()
        } else {
            urg
        }),
    );
    let st = str_field(item, "status");
    obj.insert(
        "status".into(),
        json!(if st.is_empty() {
            "待处理".into()
        } else {
            st
        }),
    );
    obj.insert(
        "needFollowUp".into(),
        json!(item.get("needFollowUp").and_then(|x| x.as_bool()).unwrap_or(false)),
    );
    obj.insert("kbIds".into(), json!(list_field(item, "kbIds")));
    obj.insert("images".into(), json!(list_field(item, "images")));
    obj.insert("files".into(), json!(list_field(item, "files")));
    let logs = item
        .get("logs")
        .and_then(|x| x.as_array())
        .cloned()
        .unwrap_or_default()
        .into_iter()
        .map(|l| {
            json!({
                "time": str_field(&l, "time"),
                "agent": str_field(&l, "agent"),
                "note": str_field(&l, "note"),
            })
        })
        .collect::<Vec<_>>();
    obj.insert("logs".into(), json!(logs));
    out
}

fn is_resolved(status: &str) -> bool {
    status == "已解决" || status == "已关闭"
}

fn resolved_time(prev: Option<&Value>, item: &Value) -> Option<String> {
    let status = str_field(item, "status");
    if !is_resolved(&status) {
        return None;
    }
    if let Some(p) = prev {
        if is_resolved(&str_field(p, "status")) {
            let r = str_field(p, "resolvedAt");
            if !r.is_empty() {
                return Some(r);
            }
        }
    }
    Some(str_field(item, "updatedAt"))
}

fn trunc(s: &str, max: usize) -> String {
    let count = s.chars().count();
    if count <= max {
        s.to_string()
    } else {
        format!("{}…", s.chars().take(max).collect::<String>())
    }
}

/// 列表用瘦身版：去掉聊天记录/长正文，只留摘要所需字段，减轻前端内存
pub fn lean_record(full: &Value) -> Value {
    let detail = str_field(full, "detail");
    let chat = str_field(full, "chatLog");
    let lesson = str_field(full, "lesson");
    let solution = str_field(full, "solution");
    let logs = full
        .get("logs")
        .and_then(|x| x.as_array())
        .map(|a| a.len())
        .unwrap_or(0);
    let mut m = serde_json::Map::new();
    for k in [
        "id", "createdAt", "updatedAt", "date", "agent", "customer", "contact", "platform",
        "orderNo", "brand", "model", "serial", "purchaseDate", "warranty", "diagnosis", "mode",
        "pressure", "mask", "category", "tags", "urgency", "issue", "status", "handleMethod",
        "responsibility", "cost", "satisfaction", "followUpDate",
    ] {
        m.insert(k.into(), json!(str_field(full, k)));
    }
    m.insert(
        "resolvedAt".into(),
        full.get("resolvedAt").cloned().unwrap_or(Value::Null),
    );
    m.insert(
        "needFollowUp".into(),
        json!(full.get("needFollowUp").and_then(|x| x.as_bool()).unwrap_or(false)),
    );
    m.insert("kbIds".into(), json!(list_field(full, "kbIds")));
    m.insert("images".into(), json!(list_field(full, "images")));
    m.insert("files".into(), json!(list_field(full, "files")));
    m.insert("logCount".into(), json!(logs));
    m.insert("hasDetail".into(), json!(!detail.is_empty()));
    m.insert("hasChatLog".into(), json!(!chat.is_empty()));
    m.insert("hasLesson".into(), json!(!lesson.is_empty()));
    m.insert("hasSolution".into(), json!(!solution.is_empty()));
    m.insert("lean".into(), json!(true));
    m.insert("detail".into(), json!(trunc(&detail, 120)));
    m.insert("solution".into(), json!(trunc(&solution, 80)));
    m.insert("chatLog".into(), json!(""));
    m.insert("lesson".into(), json!(""));
    m.insert("logs".into(), json!([]));
    Value::Object(m)
}

fn decode_row(payload: Option<Vec<u8>>, data: Option<String>) -> AppResult<Value> {
    unpack_json_from_row(payload, data)
}

pub fn load_record(conn: &Connection, id: &str) -> AppResult<Option<Value>> {
    conn.query_row(
        "SELECT payload, data FROM records WHERE id = ?1",
        params![id],
        |r| Ok((r.get::<_, Option<Vec<u8>>>(0)?, r.get::<_, Option<String>>(1)?)),
    )
    .optional()?
    .map(|(p, d)| decode_row(p, d))
    .transpose()
}

pub fn load_records(conn: &Connection) -> AppResult<Vec<Value>> {
    let mut stmt =
        conn.prepare("SELECT payload, data FROM records ORDER BY updated_at DESC")?;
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

fn upsert_record(conn: &Connection, item: &Value) -> AppResult<()> {
    let id = str_field(item, "id");
    let updated = str_field(item, "updatedAt");
    let packed = pack_json(item)?;
    conn.execute(
        "INSERT INTO records(id, data, updated_at, payload) VALUES(?1, '', ?2, ?3)
         ON CONFLICT(id) DO UPDATE SET updated_at = excluded.updated_at, payload = excluded.payload, data = ''",
        params![id, updated, packed],
    )?;
    Ok(())
}

fn record_matches_kw(full: &Value, kw: &str) -> bool {
    if kw.is_empty() {
        return true;
    }
    let logs = full
        .get("logs")
        .and_then(|x| x.as_array())
        .map(|arr| {
            arr.iter()
                .filter_map(|l| l.get("note").and_then(|n| n.as_str()))
                .collect::<Vec<_>>()
                .join(" ")
        })
        .unwrap_or_default();
    let text = [
        str_field(full, "customer"),
        str_field(full, "contact"),
        str_field(full, "platform"),
        str_field(full, "orderNo"),
        str_field(full, "brand"),
        str_field(full, "model"),
        str_field(full, "serial"),
        str_field(full, "category"),
        str_field(full, "tags"),
        str_field(full, "issue"),
        str_field(full, "detail"),
        str_field(full, "solution"),
        str_field(full, "chatLog"),
        str_field(full, "agent"),
        str_field(full, "lesson"),
        logs,
    ]
    .join(" ")
    .to_lowercase();
    text.contains(kw)
}

#[tauri::command]
pub fn list_records(
    state: tauri::State<'_, Arc<AppState>>,
    token: String,
    kw: Option<String>,
) -> AppResult<Value> {
    let db = state.db.lock();
    require_auth(&db, &token)?;
    let kw = kw.unwrap_or_default().trim().to_lowercase();
    let mut stmt =
        db.prepare("SELECT payload, data FROM records ORDER BY updated_at DESC")?;
    let rows = stmt.query_map([], |r| {
        Ok((r.get::<_, Option<Vec<u8>>>(0)?, r.get::<_, Option<String>>(1)?))
    })?;
    let mut out = Vec::new();
    for row in rows {
        let (p, d) = row?;
        let full = decode_row(p, d)?;
        if !kw.is_empty() && !record_matches_kw(&full, &kw) {
            continue;
        }
        out.push(lean_record(&full));
        // full 在此离开作用域，大字段不会积压在返回列表里
    }
    Ok(Value::Array(out))
}

#[tauri::command]
pub fn get_record(
    state: tauri::State<'_, Arc<AppState>>,
    token: String,
    id: String,
) -> AppResult<Value> {
    let db = state.db.lock();
    require_auth(&db, &token)?;
    load_record(&db, &id)?.ok_or_else(|| AppError::msg("记录不存在"))
}

#[tauri::command]
pub fn save_record(
    state: tauri::State<'_, Arc<AppState>>,
    token: String,
    item: Value,
) -> AppResult<Value> {
    let db = state.db.lock();
    require_auth(&db, &token)?;
    let mut item = normalize_record(&item);
    if str_field(&item, "customer").is_empty() {
        return Err(AppError::msg("请填写客户名称"));
    }
    let id = str_field(&item, "id");
    if !id.is_empty() {
        if let Some(prev) = load_record(&db, &id)? {
            let created = str_field(&prev, "createdAt");
            item.as_object_mut()
                .unwrap()
                .insert("createdAt".into(), json!(created));
            let resolved = resolved_time(Some(&prev), &item);
            item.as_object_mut()
                .unwrap()
                .insert("resolvedAt".into(), json!(resolved));
        }
    } else {
        let nid = new_id("r");
        item.as_object_mut()
            .unwrap()
            .insert("id".into(), json!(nid));
        let status = str_field(&item, "status");
        let resolved = if is_resolved(&status) {
            Some(str_field(&item, "updatedAt"))
        } else {
            None
        };
        item.as_object_mut()
            .unwrap()
            .insert("resolvedAt".into(), json!(resolved));
    }
    upsert_record(&db, &item)?;
    // 返回瘦身列表，避免把全部聊天记录再灌回前端
    let list = list_records_inner(&db, "")?;
    Ok(json!({ "ok": true, "item": lean_record(&item), "list": list }))
}

fn list_records_inner(conn: &Connection, kw: &str) -> AppResult<Vec<Value>> {
    let mut stmt =
        conn.prepare("SELECT payload, data FROM records ORDER BY updated_at DESC")?;
    let rows = stmt.query_map([], |r| {
        Ok((r.get::<_, Option<Vec<u8>>>(0)?, r.get::<_, Option<String>>(1)?))
    })?;
    let mut out = Vec::new();
    for row in rows {
        let (p, d) = row?;
        let full = decode_row(p, d)?;
        if !kw.is_empty() && !record_matches_kw(&full, kw) {
            continue;
        }
        out.push(lean_record(&full));
    }
    Ok(out)
}

#[tauri::command]
pub fn delete_record(
    state: tauri::State<'_, Arc<AppState>>,
    token: String,
    id: String,
) -> AppResult<Value> {
    delete_records(state, token, vec![id])
}

#[tauri::command]
pub fn delete_records(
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
        if let Some(r) = load_record(&db, &id)? {
            blob_ids.extend(referenced_ids_of(&r));
        }
        let n = db.execute("DELETE FROM records WHERE id = ?1", params![id])?;
        deleted += n;
    }
    remove_unreferenced(&db, &state.paths, &blob_ids)?;
    let list = list_records_inner(&db, "")?;
    Ok(json!({ "ok": true, "deleted": deleted, "list": list }))
}

#[tauri::command]
pub fn export_records_csv(
    state: tauri::State<'_, Arc<AppState>>,
    token: String,
    ids: Option<Vec<String>>,
) -> AppResult<String> {
    let db = state.db.lock();
    require_auth(&db, &token)?;
    let list = load_records(&db)?;
    let filtered: Vec<_> = if let Some(ids) = ids {
        if ids.is_empty() {
            list
        } else {
            list.into_iter()
                .filter(|r| ids.contains(&str_field(r, "id")))
                .collect()
        }
    } else {
        list
    };

    fn cell(v: &str) -> String {
        if v.contains(',') || v.contains('"') || v.contains('\n') || v.contains('\r') {
            format!("\"{}\"", v.replace('"', "\"\""))
        } else {
            v.to_string()
        }
    }

    let head = [
        "登记日期", "客服", "客户名称", "联系方式", "平台", "订单号", "品牌", "型号", "SN",
        "购买日期", "保修", "诊断", "模式", "压力", "面罩", "问题类型", "紧急程度", "状态",
        "处理方式", "责任归属", "问题摘要", "问题详情", "处理方案", "费用", "满意度", "需跟进",
        "跟进日期", "标签", "经验总结", "聊天记录",
    ];
    let mut lines = vec![head.join(",")];
    for r in filtered {
        let row = [
            str_field(&r, "date"),
            str_field(&r, "agent"),
            str_field(&r, "customer"),
            str_field(&r, "contact"),
            str_field(&r, "platform"),
            str_field(&r, "orderNo"),
            str_field(&r, "brand"),
            str_field(&r, "model"),
            str_field(&r, "serial"),
            str_field(&r, "purchaseDate"),
            str_field(&r, "warranty"),
            str_field(&r, "diagnosis"),
            str_field(&r, "mode"),
            str_field(&r, "pressure"),
            str_field(&r, "mask"),
            str_field(&r, "category"),
            str_field(&r, "urgency"),
            str_field(&r, "status"),
            str_field(&r, "handleMethod"),
            str_field(&r, "responsibility"),
            str_field(&r, "issue"),
            str_field(&r, "detail"),
            str_field(&r, "solution"),
            str_field(&r, "cost"),
            str_field(&r, "satisfaction"),
            if r.get("needFollowUp").and_then(|x| x.as_bool()).unwrap_or(false) {
                "是".into()
            } else {
                "".into()
            },
            str_field(&r, "followUpDate"),
            str_field(&r, "tags"),
            str_field(&r, "lesson"),
            str_field(&r, "chatLog"),
        ]
        .iter()
        .map(|s| cell(s))
        .collect::<Vec<_>>()
        .join(",");
        lines.push(row);
    }
    Ok(format!("\u{FEFF}{}", lines.join("\r\n")))
}
