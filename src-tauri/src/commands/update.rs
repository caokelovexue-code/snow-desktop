use crate::error::{AppError, AppResult};
use serde_json::{json, Value};
use tauri::AppHandle;
use tauri_plugin_updater::UpdaterExt;

#[tauri::command]
pub async fn check_for_update(app: AppHandle) -> AppResult<Value> {
    let updater = app
        .updater()
        .map_err(|e| AppError::msg(e.to_string()))?;
    match updater.check().await {
        Ok(Some(update)) => Ok(json!({
            "available": true,
            "currentVersion": update.current_version,
            "version": update.version,
            "body": update.body,
            "date": update.date.map(|d| d.to_string()),
        })),
        Ok(None) => Ok(json!({
            "available": false,
            "currentVersion": env!("CARGO_PKG_VERSION"),
        })),
        Err(e) => Err(AppError::msg(format!(
            "检查更新失败：{}（请确认 GitHub Releases 与 latest.json 已配置）",
            e
        ))),
    }
}

#[tauri::command]
pub async fn install_update(app: AppHandle) -> AppResult<Value> {
    let updater = app
        .updater()
        .map_err(|e| AppError::msg(e.to_string()))?;
    let update = updater
        .check()
        .await
        .map_err(|e| AppError::msg(e.to_string()))?
        .ok_or_else(|| AppError::msg("没有可用更新"))?;
    update
        .download_and_install(|_, _| {}, || {})
        .await
        .map_err(|e| AppError::msg(format!("安装更新失败：{}", e)))?;
    Ok(json!({ "ok": true }))
}

#[tauri::command]
pub fn relaunch_app(app: AppHandle) -> AppResult<()> {
    app.restart();
}
