use crate::commands::blobs::list_blob_metas;
use crate::commands::kb::load_kb;
use crate::commands::records::load_records;
use crate::compress::pack_json;
use crate::db::{now_iso, require_auth};
use crate::error::{AppError, AppResult};
use crate::state::AppState;
use base64::{engine::general_purpose::STANDARD, Engine};
use rusqlite::params;
use serde::Deserialize;
use serde_json::{json, Value};
use std::io::{Cursor, Read, Write};
use std::sync::Arc;
use zip::{write::SimpleFileOptions, ZipArchive, ZipWriter};

fn str_field(v: &Value, key: &str) -> String {
    v.get(key)
        .and_then(|x| x.as_str())
        .unwrap_or("")
        .trim()
        .to_string()
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExportOpts {
    pub records: bool,
    pub kb: bool,
    pub blobs: bool,
}

#[tauri::command]
pub fn export_pack(
    state: tauri::State<'_, Arc<AppState>>,
    token: String,
    opts: ExportOpts,
) -> AppResult<Value> {
    let db = state.db.lock();
    require_auth(&db, &token)?;

    let mut buf = Cursor::new(Vec::new());
    {
        let mut zip = ZipWriter::new(&mut buf);
        let options = SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
        let mut counts = json!({ "records": 0, "kb": 0, "blobs": 0 });

        if opts.records {
            let list = load_records(&db)?;
            counts["records"] = json!(list.len());
            zip.start_file("records.json", options)?;
            zip.write_all(serde_json::to_string_pretty(&list)?.as_bytes())?;
        }
        if opts.kb {
            let list = load_kb(&db)?;
            counts["kb"] = json!(list.len());
            zip.start_file("kb.json", options)?;
            zip.write_all(serde_json::to_string_pretty(&list)?.as_bytes())?;
        }
        if opts.blobs {
            let metas = list_blob_metas(&db)?;
            counts["blobs"] = json!(metas.len());
            zip.start_file("blobs_meta.json", options)?;
            zip.write_all(serde_json::to_string_pretty(&metas)?.as_bytes())?;
            for m in &metas {
                let id = str_field(m, "id");
                let path = state.paths.blob_path(&id);
                if path.exists() {
                    let bytes = std::fs::read(&path)?;
                    zip.start_file(format!("blobs/{}", id), options)?;
                    zip.write_all(&bytes)?;
                }
            }
        }

        let manifest = json!({
            "format": "snowpack",
            "version": 1,
            "appVersion": env!("CARGO_PKG_VERSION"),
            "exportedAt": now_iso(),
            "includes": {
                "records": opts.records,
                "kb": opts.kb,
                "blobs": opts.blobs,
            },
            "counts": counts,
        });
        zip.start_file("manifest.json", options)?;
        zip.write_all(serde_json::to_string_pretty(&manifest)?.as_bytes())?;
        zip.finish()?;
    }

    let bytes = buf.into_inner();
    Ok(json!({
        "ok": true,
        "fileName": format!("snow-backup-{}.snowpack.zip", &now_iso()[..10]),
        "dataBase64": STANDARD.encode(bytes),
    }))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportOpts {
    pub mode: String, // merge | replace
    pub records: bool,
    pub kb: bool,
    pub blobs: bool,
    pub data_base64: String,
}

fn read_zip_string(zip: &mut ZipArchive<Cursor<Vec<u8>>>, name: &str) -> AppResult<Option<String>> {
    match zip.by_name(name) {
        Ok(mut f) => {
            let mut s = String::new();
            f.read_to_string(&mut s)?;
            Ok(Some(s))
        }
        Err(_) => Ok(None),
    }
}

#[tauri::command]
pub fn preview_pack(
    state: tauri::State<'_, Arc<AppState>>,
    token: String,
    data_base64: String,
) -> AppResult<Value> {
    let db = state.db.lock();
    require_auth(&db, &token)?;
    let bytes = STANDARD
        .decode(data_base64.trim())
        .map_err(|e| AppError::msg(format!("备份包解码失败：{}", e)))?;
    let mut zip = ZipArchive::new(Cursor::new(bytes))?;
    let manifest = read_zip_string(&mut zip, "manifest.json")?
        .and_then(|s| serde_json::from_str::<Value>(&s).ok())
        .unwrap_or(json!({}));
    let records = read_zip_string(&mut zip, "records.json")?
        .and_then(|s| serde_json::from_str::<Value>(&s).ok())
        .and_then(|v| v.as_array().map(|a| a.len()))
        .unwrap_or(0);
    let kb = read_zip_string(&mut zip, "kb.json")?
        .and_then(|s| serde_json::from_str::<Value>(&s).ok())
        .and_then(|v| v.as_array().map(|a| a.len()))
        .unwrap_or(0);
    let blobs = read_zip_string(&mut zip, "blobs_meta.json")?
        .and_then(|s| serde_json::from_str::<Value>(&s).ok())
        .and_then(|v| v.as_array().map(|a| a.len()))
        .unwrap_or(0);
    Ok(json!({
        "ok": true,
        "manifest": manifest,
        "counts": { "records": records, "kb": kb, "blobs": blobs }
    }))
}

#[tauri::command]
pub fn import_pack(
    state: tauri::State<'_, Arc<AppState>>,
    token: String,
    opts: ImportOpts,
) -> AppResult<Value> {
    let db = state.db.lock();
    require_auth(&db, &token)?;
    let bytes = STANDARD
        .decode(opts.data_base64.trim())
        .map_err(|e| AppError::msg(format!("备份包解码失败：{}", e)))?;
    let mut zip = ZipArchive::new(Cursor::new(bytes))?;
    let replace = opts.mode == "replace";
    let mut imported = json!({ "records": 0, "kb": 0, "blobs": 0 });

    if opts.records {
        if let Some(s) = read_zip_string(&mut zip, "records.json")? {
            let incoming: Vec<Value> = serde_json::from_str(&s)?;
            if replace {
                db.execute("DELETE FROM records", [])?;
            }
            let mut n = 0usize;
            for item in incoming {
                let id = str_field(&item, "id");
                if id.is_empty() {
                    continue;
                }
                let updated = {
                    let u = str_field(&item, "updatedAt");
                    if u.is_empty() {
                        now_iso()
                    } else {
                        u
                    }
                };
                let packed = pack_json(&item)?;
                db.execute(
                    "INSERT INTO records(id, data, updated_at, payload) VALUES(?1, '', ?2, ?3)
                     ON CONFLICT(id) DO UPDATE SET updated_at = excluded.updated_at, payload = excluded.payload, data = ''",
                    params![id, updated, packed],
                )?;
                n += 1;
            }
            imported["records"] = json!(n);
        }
    }

    if opts.kb {
        if let Some(s) = read_zip_string(&mut zip, "kb.json")? {
            let incoming: Vec<Value> = serde_json::from_str(&s)?;
            if replace {
                db.execute("DELETE FROM kb_articles", [])?;
            }
            let mut n = 0usize;
            for item in incoming {
                let id = str_field(&item, "id");
                if id.is_empty() {
                    continue;
                }
                let updated = {
                    let u = str_field(&item, "updatedAt");
                    if u.is_empty() {
                        now_iso()
                    } else {
                        u
                    }
                };
                let packed = pack_json(&item)?;
                db.execute(
                    "INSERT INTO kb_articles(id, data, updated_at, payload) VALUES(?1, '', ?2, ?3)
                     ON CONFLICT(id) DO UPDATE SET updated_at = excluded.updated_at, payload = excluded.payload, data = ''",
                    params![id, updated, packed],
                )?;
                n += 1;
            }
            imported["kb"] = json!(n);
        }
    }

    if opts.blobs {
        if let Some(s) = read_zip_string(&mut zip, "blobs_meta.json")? {
            let metas: Vec<Value> = serde_json::from_str(&s)?;
            if replace {
                let old = list_blob_metas(&db)?;
                for b in old {
                    let id = str_field(&b, "id");
                    db.execute("DELETE FROM blobs WHERE id = ?1", params![id])?;
                    let p = state.paths.blob_path(&id);
                    if p.exists() {
                        let _ = std::fs::remove_file(p);
                    }
                }
            }
            let names: Vec<String> = zip.file_names().map(|s| s.to_string()).collect();
            let mut n = 0;
            for m in metas {
                let id = str_field(&m, "id");
                if id.is_empty() {
                    continue;
                }
                let entry_name = names
                    .iter()
                    .find(|n| n.as_str() == format!("blobs/{}", id) || n.as_str() == format!("blobs\\{}", id))
                    .cloned()
                    .unwrap_or_else(|| format!("blobs/{}", id));
                if let Ok(mut f) = zip.by_name(&entry_name) {
                    let mut bytes = Vec::new();
                    f.read_to_end(&mut bytes)?;
                    drop(f);
                    std::fs::write(state.paths.blob_path(&id), &bytes)?;
                    db.execute("DELETE FROM blobs WHERE id = ?1", params![id])?;
                    db.execute(
                        "INSERT INTO blobs(id, name, type, size, kind, created_at, w, h) VALUES(?1,?2,?3,?4,?5,?6,?7,?8)",
                        params![
                            id,
                            str_field(&m, "name"),
                            str_field(&m, "type"),
                            m.get("size").and_then(|x| x.as_i64()).unwrap_or(bytes.len() as i64),
                            str_field(&m, "kind"),
                            {
                                let c = str_field(&m, "createdAt");
                                if c.is_empty() { now_iso() } else { c }
                            },
                            m.get("w").and_then(|x| x.as_i64()).unwrap_or(0),
                            m.get("h").and_then(|x| x.as_i64()).unwrap_or(0),
                        ],
                    )?;
                    n += 1;
                }
            }
            imported["blobs"] = json!(n);
        }
    }

    Ok(json!({ "ok": true, "imported": imported }))
}
