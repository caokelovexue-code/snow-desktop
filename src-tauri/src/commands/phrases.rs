use crate::db::{new_id, now_iso, require_auth};
use crate::error::{AppError, AppResult};
use crate::state::AppState;
use rusqlite::{params, Connection, OptionalExtension};
use serde::Deserialize;
use serde_json::{json, Value};
use std::sync::Arc;

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PhraseInput {
    pub id: Option<String>,
    pub title: String,
    pub category: Option<String>,
    pub shortcut: Option<String>,
    pub content: String,
    pub pinned: Option<bool>,
}

fn row_to_json(r: &rusqlite::Row<'_>) -> rusqlite::Result<Value> {
    Ok(json!({
        "id": r.get::<_, String>(0)?,
        "title": r.get::<_, String>(1)?,
        "category": r.get::<_, String>(2)?,
        "shortcut": r.get::<_, String>(3)?,
        "content": r.get::<_, String>(4)?,
        "pinned": r.get::<_, i64>(5)? != 0,
        "updatedAt": r.get::<_, String>(6)?,
    }))
}

pub fn ensure_phrases_table(conn: &Connection) -> AppResult<()> {
    conn.execute_batch(
        "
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
    Ok(())
}

pub fn load_phrases(conn: &Connection) -> AppResult<Vec<Value>> {
    ensure_phrases_table(conn)?;
    let mut stmt = conn.prepare(
        "SELECT id, title, category, shortcut, content, pinned, updated_at
         FROM phrases
         ORDER BY pinned DESC, updated_at DESC",
    )?;
    let rows = stmt.query_map([], row_to_json)?;
    let mut out = Vec::new();
    for row in rows {
        out.push(row?);
    }
    Ok(out)
}

fn upsert_phrase(conn: &Connection, item: &PhraseInput) -> AppResult<Value> {
    ensure_phrases_table(conn)?;
    let title = item.title.trim().to_string();
    let content = item.content.trim().to_string();
    if title.is_empty() {
        return Err(AppError::msg("请填写话术标题"));
    }
    if content.is_empty() {
        return Err(AppError::msg("请填写话术内容"));
    }
    let category = item
        .category
        .as_deref()
        .unwrap_or("")
        .trim()
        .to_string();
    let category = if category.is_empty() {
        "常用".into()
    } else {
        category
    };
    let shortcut = item
        .shortcut
        .as_deref()
        .unwrap_or("")
        .trim()
        .trim_start_matches('/')
        .to_string();
    let pinned = item.pinned.unwrap_or(false);
    let updated = now_iso();
    let id = item
        .id
        .as_deref()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| new_id("p"));

    conn.execute(
        "INSERT INTO phrases(id, title, category, shortcut, content, pinned, updated_at)
         VALUES(?1,?2,?3,?4,?5,?6,?7)
         ON CONFLICT(id) DO UPDATE SET
           title=excluded.title,
           category=excluded.category,
           shortcut=excluded.shortcut,
           content=excluded.content,
           pinned=excluded.pinned,
           updated_at=excluded.updated_at",
        params![
            id,
            title,
            category,
            shortcut,
            content,
            if pinned { 1 } else { 0 },
            updated
        ],
    )?;

    conn.query_row(
        "SELECT id, title, category, shortcut, content, pinned, updated_at FROM phrases WHERE id=?1",
        params![id],
        row_to_json,
    )
    .map_err(Into::into)
}

fn seed_items() -> Vec<PhraseInput> {
    vec![
        PhraseInput {
            id: Some("p_seed_hello".into()),
            title: "开场问候".into(),
            category: Some("开场收尾".into()),
            shortcut: Some("kf".into()),
            content: "您好，这里是呼吸机售后客服，请问有什么可以帮您？".into(),
            pinned: Some(true),
        },
        PhraseInput {
            id: Some("p_seed_wait".into()),
            title: "请稍等".into(),
            category: Some("开场收尾".into()),
            shortcut: Some("dd".into()),
            content: "好的，请您稍等一下，我帮您核对一下资料～".into(),
            pinned: Some(true),
        },
        PhraseInput {
            id: Some("p_seed_end".into()),
            title: "结束语".into(),
            category: Some("开场收尾".into()),
            shortcut: Some("js".into()),
            content: "好的，那先这样处理。如果后面还有问题随时找我，祝您使用顺利！".into(),
            pinned: Some(false),
        },
        PhraseInput {
            id: Some("p_seed_leak".into()),
            title: "漏气排查引导".into(),
            category: Some("面罩漏气".into()),
            shortcut: Some("lq".into()),
            content: "收到，漏气我们按这个顺序排查：\n1）先确认是面罩排气孔正常出气，还是贴合处漏气\n2）头带松紧调到能塞进1–2根手指\n3）侧睡时是否移位\n4）鼻罩/鼻枕尺码是否合适\n您方便说一下是哪种情况，以及面罩型号吗？".into(),
            pinned: Some(true),
        },
        PhraseInput {
            id: Some("p_seed_dry".into()),
            title: "口干 / 湿化建议".into(),
            category: Some("湿化不适".into()),
            shortcut: Some("kg".into()),
            content: "口干常见和湿化不足或漏气有关。您可以先：\n1）把湿化档位调高一档试试\n2）确认用的是纯净水/蒸馏水\n3）检查面罩是否漏气\n如果管路里水珠很多，也可略降湿化或给管路加保温。您现在湿化大概是几档？".into(),
            pinned: Some(false),
        },
        PhraseInput {
            id: Some("p_seed_first".into()),
            title: "新机首次使用".into(),
            category: Some("使用指导".into()),
            shortcut: Some("xj".into()),
            content: "新机我们按这个顺序来：\n1）清点主机、管路、面罩、湿化罐、电源\n2）湿化罐加水到水位线（纯净水/蒸馏水）\n3）接好管路和面罩\n4）躺好佩戴，再调头带\n5）开机，治疗压力按医嘱，不要自行乱调\n您现在卡在哪一步？我可以一步步带您。".into(),
            pinned: Some(false),
        },
        PhraseInput {
            id: Some("p_seed_sn".into()),
            title: "索要 SN / 订单".into(),
            category: Some("信息收集".into()),
            shortcut: Some("sn".into()),
            content: "麻烦您提供一下：\n1）机器底部的 SN 序列号（照片也行）\n2）购买订单号\n3）品牌型号\n方便我帮您建档和核对保修。".into(),
            pinned: Some(true),
        },
        PhraseInput {
            id: Some("p_seed_pressure".into()),
            title: "压力不舒服（不建议私调）".into(),
            category: Some("参数问题".into()),
            shortcut: Some("yl".into()),
            content: "理解您觉得压力不舒服。治疗压力一般需要按医生处方调整，客服这边不建议自行大幅改动。\n您可以先试试：打开延时升压（Ramp）帮助入睡；检查面罩是否漏气。\n如果持续难受，建议带着近期使用报告咨询医生或我们帮您转厂家/门店评估。".into(),
            pinned: Some(false),
        },
        PhraseInput {
            id: Some("p_seed_warranty".into()),
            title: "保修说明（模板）".into(),
            category: Some("售后政策".into()),
            shortcut: Some("bx".into()),
            content: "关于保修：主机通常按品牌保修政策执行（以说明书/购机凭证为准），面罩、过滤棉、管路等属于耗材，正常磨损需另行购买更换。\n您把 SN 和购机凭证发我，我帮您核对是否在保。".into(),
            pinned: Some(false),
        },
        PhraseInput {
            id: Some("p_seed_angry".into()),
            title: "情绪安抚".into(),
            category: Some("投诉安抚".into()),
            shortcut: Some("af".into()),
            content: "非常理解您现在着急/不满意，这件事我来跟进，尽量帮您快速处理好。您先把现象和照片/视频发我，我马上核对方案，有进度第一时间回复您。".into(),
            pinned: Some(false),
        },
    ]
}

#[tauri::command]
pub fn list_phrases(state: tauri::State<'_, Arc<AppState>>, token: String) -> AppResult<Value> {
    let db = state.db.lock();
    require_auth(&db, &token)?;
    Ok(Value::Array(load_phrases(&db)?))
}

#[tauri::command]
pub fn save_phrase(
    state: tauri::State<'_, Arc<AppState>>,
    token: String,
    item: PhraseInput,
) -> AppResult<Value> {
    let db = state.db.lock();
    require_auth(&db, &token)?;
    let saved = upsert_phrase(&db, &item)?;
    Ok(json!({ "ok": true, "item": saved, "list": load_phrases(&db)? }))
}

#[tauri::command]
pub fn delete_phrase(
    state: tauri::State<'_, Arc<AppState>>,
    token: String,
    id: String,
) -> AppResult<Value> {
    delete_phrases(state, token, vec![id])
}

#[tauri::command]
pub fn delete_phrases(
    state: tauri::State<'_, Arc<AppState>>,
    token: String,
    ids: Vec<String>,
) -> AppResult<Value> {
    let db = state.db.lock();
    require_auth(&db, &token)?;
    ensure_phrases_table(&db)?;
    let mut deleted = 0;
    for id in ids {
        if id.trim().is_empty() {
            continue;
        }
        deleted += db.execute("DELETE FROM phrases WHERE id = ?1", params![id])?;
    }
    Ok(json!({ "ok": true, "deleted": deleted, "list": load_phrases(&db)? }))
}

#[tauri::command]
pub fn seed_phrases(state: tauri::State<'_, Arc<AppState>>, token: String) -> AppResult<Value> {
    let db = state.db.lock();
    require_auth(&db, &token)?;
    ensure_phrases_table(&db)?;
    let existing = load_phrases(&db)?;
    let have_title: std::collections::HashSet<String> = existing
        .iter()
        .filter_map(|p| p.get("title").and_then(|t| t.as_str()).map(|s| s.to_string()))
        .collect();
    let mut added = 0;
    for item in seed_items() {
        let title = item.title.clone();
        let id = item.id.clone().unwrap_or_default();
        let exists_id: bool = db
            .query_row(
                "SELECT COUNT(1) FROM phrases WHERE id = ?1",
                params![id],
                |r| Ok(r.get::<_, i64>(0)? > 0),
            )
            .optional()?
            .unwrap_or(false);
        if exists_id || have_title.contains(&title) {
            continue;
        }
        upsert_phrase(&db, &item)?;
        added += 1;
    }
    Ok(json!({ "ok": true, "added": added, "list": load_phrases(&db)? }))
}
