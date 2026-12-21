use crate::db::{get_setting, hash_password, new_id, require_auth, set_setting, now_iso};
use crate::error::{AppError, AppResult};
use crate::state::AppState;
use rusqlite::params;
use serde_json::{json, Value};
use std::sync::Arc;

#[tauri::command]
pub fn login(state: tauri::State<'_, Arc<AppState>>, username: String, password: String) -> AppResult<Value> {
    let db = state.db.lock();
    let expect_user = get_setting(&db, "username")?.unwrap_or_else(|| "admin".into());
    let expect_hash = get_setting(&db, "pass_hash")?.unwrap_or_default();
    if username != expect_user || hash_password(&password) != expect_hash {
        return Ok(json!({ "ok": false, "msg": "账号或密码错误" }));
    }
    let token = new_id("tok");
    db.execute(
        "INSERT INTO sessions(token, created_at) VALUES(?1, ?2)",
        params![token, now_iso()],
    )?;
    Ok(json!({ "ok": true, "token": token }))
}

#[tauri::command]
pub fn logout(state: tauri::State<'_, Arc<AppState>>, token: String) -> AppResult<Value> {
    let db = state.db.lock();
    db.execute("DELETE FROM sessions WHERE token = ?1", params![token])?;
    Ok(json!({ "ok": true }))
}

#[tauri::command]
pub fn check_session(state: tauri::State<'_, Arc<AppState>>, token: String) -> AppResult<Value> {
    let db = state.db.lock();
    match require_auth(&db, &token) {
        Ok(()) => Ok(json!({ "ok": true })),
        Err(_) => Ok(json!({ "ok": false })),
    }
}

#[tauri::command]
pub fn change_password(
    state: tauri::State<'_, Arc<AppState>>,
    token: String,
    old_password: String,
    new_password: String,
) -> AppResult<Value> {
    let db = state.db.lock();
    require_auth(&db, &token)?;
    let expect_hash = get_setting(&db, "pass_hash")?.unwrap_or_default();
    if hash_password(&old_password) != expect_hash {
        return Err(AppError::msg("原密码不正确"));
    }
    if new_password.trim().len() < 4 {
        return Err(AppError::msg("新密码至少 4 位"));
    }
    set_setting(&db, "pass_hash", &hash_password(&new_password))?;
    Ok(json!({ "ok": true }))
}

#[tauri::command]
pub fn get_settings(state: tauri::State<'_, Arc<AppState>>, token: String) -> AppResult<Value> {
    let db = state.db.lock();
    require_auth(&db, &token)?;
    Ok(json!({
        "agent": get_setting(&db, "agent")?.unwrap_or_default(),
        "alwaysOnTop": get_setting(&db, "always_on_top")?.unwrap_or_else(|| "1".into()) == "1",
        "username": get_setting(&db, "username")?.unwrap_or_else(|| "admin".into()),
    }))
}

#[tauri::command]
pub fn set_agent(state: tauri::State<'_, Arc<AppState>>, token: String, agent: String) -> AppResult<Value> {
    let db = state.db.lock();
    require_auth(&db, &token)?;
    set_setting(&db, "agent", agent.trim())?;
    Ok(json!({ "ok": true }))
}

#[tauri::command]
pub fn set_always_on_top_pref(
    state: tauri::State<'_, Arc<AppState>>,
    token: String,
    enabled: bool,
) -> AppResult<Value> {
    let db = state.db.lock();
    require_auth(&db, &token)?;
    set_setting(&db, "always_on_top", if enabled { "1" } else { "0" })?;
    Ok(json!({ "ok": true }))
}

#[tauri::command]
pub fn app_version() -> String {
    env!("CARGO_PKG_VERSION").to_string()
}
