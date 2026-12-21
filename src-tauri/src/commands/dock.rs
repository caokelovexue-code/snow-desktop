use crate::error::AppResult;
use serde::Serialize;
use tauri::{AppHandle, Manager, PhysicalSize, WebviewWindow};

/// 置顶工作窗：偏竖屏，方便记与查
const PANEL_W: u32 = 720;
const PANEL_H: u32 = 900;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DockState {
    pub collapsed: bool,
    pub side: String,
    pub always_on_top: bool,
    pub width: u32,
    pub height: u32,
}

fn main_window(app: &AppHandle) -> AppResult<WebviewWindow> {
    app.get_webview_window("main")
        .ok_or_else(|| crate::error::AppError::msg("主窗口不存在"))
}

fn state_of(win: &WebviewWindow) -> DockState {
    let size = win.outer_size().ok();
    DockState {
        collapsed: false,
        side: "none".into(),
        always_on_top: win.is_always_on_top().unwrap_or(false),
        width: size.as_ref().map(|s| s.width).unwrap_or(PANEL_W),
        height: size.as_ref().map(|s| s.height).unwrap_or(PANEL_H),
    }
}

/// 登录后进入工作窗：置顶 + 合适尺寸，可自由拖动，不再贴边吸附
#[tauri::command]
pub fn enable_work_mode(app: AppHandle, always_on_top: bool) -> AppResult<DockState> {
    let win = main_window(&app)?;
    let _ = win.set_decorations(true);
    let _ = win.set_always_on_top(always_on_top);
    let _ = win.set_skip_taskbar(false);
    let _ = win.set_resizable(true);

    if let Some(monitor) = win
        .current_monitor()
        .ok()
        .flatten()
        .or_else(|| win.primary_monitor().ok().flatten())
    {
        let area = monitor.work_area();
        let width = PANEL_W.min(area.size.width.saturating_sub(40).max(360));
        let height = PANEL_H
            .min(area.size.height.saturating_sub(40).max(520))
            .max(520);
        let _ = win.set_size(PhysicalSize::new(width, height));
        let _ = win.center();
    }

    let _ = win.show();
    let _ = win.set_focus();
    Ok(state_of(&win))
}

#[tauri::command]
pub fn disable_work_mode(app: AppHandle) -> AppResult<()> {
    let win = main_window(&app)?;
    let _ = win.set_decorations(true);
    let _ = win.set_always_on_top(false);
    if let Some(monitor) = win.current_monitor().ok().flatten() {
        let size = monitor.size();
        let _ = win.set_size(PhysicalSize::new(
            (size.width as f64 * 0.72) as u32,
            (size.height as f64 * 0.8) as u32,
        ));
        let _ = win.center();
    }
    Ok(())
}

/// 保留命令签名，避免前端旧调用报错；已改为空操作
#[tauri::command]
pub fn dock_to_side(app: AppHandle, _side: String) -> AppResult<DockState> {
    Ok(state_of(&main_window(&app)?))
}

#[tauri::command]
pub fn collapse_dock(app: AppHandle, _side: String) -> AppResult<DockState> {
    Ok(state_of(&main_window(&app)?))
}

#[tauri::command]
pub fn expand_dock(app: AppHandle, _side: String) -> AppResult<DockState> {
    let win = main_window(&app)?;
    let _ = win.set_focus();
    Ok(state_of(&win))
}

#[tauri::command]
pub fn snap_if_near_edge(_app: AppHandle) -> AppResult<Option<DockState>> {
    Ok(None)
}

#[tauri::command]
pub fn set_window_always_on_top(app: AppHandle, enabled: bool) -> AppResult<()> {
    let win = main_window(&app)?;
    let _ = win.set_always_on_top(enabled);
    Ok(())
}

#[tauri::command]
pub fn hide_to_tray(app: AppHandle) -> AppResult<()> {
    let win = main_window(&app)?;
    let _ = win.hide();
    Ok(())
}

#[tauri::command]
pub fn show_from_tray(app: AppHandle) -> AppResult<()> {
    let win = main_window(&app)?;
    let _ = win.show();
    let _ = win.set_focus();
    Ok(())
}
