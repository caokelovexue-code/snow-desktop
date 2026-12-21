use crate::error::AppResult;
use serde::Serialize;
use tauri::{AppHandle, Manager, PhysicalPosition, PhysicalSize, WebviewWindow};

const EXPANDED_W: u32 = 480;
const COLLAPSED_W: u32 = 28;
const EDGE_SNAP_PX: i32 = 48;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DockState {
    pub collapsed: bool,
    pub side: String,
    pub always_on_top: bool,
}

fn main_window(app: &AppHandle) -> AppResult<WebviewWindow> {
    app.get_webview_window("main")
        .ok_or_else(|| crate::error::AppError::msg("主窗口不存在"))
}

#[tauri::command]
pub fn enable_work_mode(app: AppHandle, always_on_top: bool) -> AppResult<DockState> {
    let win = main_window(&app)?;
    let _ = win.set_decorations(false);
    let _ = win.set_always_on_top(always_on_top);
    let _ = win.set_skip_taskbar(false);
    dock_to_side(app.clone(), "right".into())?;
    Ok(DockState {
        collapsed: false,
        side: "right".into(),
        always_on_top,
    })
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

#[tauri::command]
pub fn dock_to_side(app: AppHandle, side: String) -> AppResult<DockState> {
    let win = main_window(&app)?;
    let monitor = win
        .current_monitor()
        .ok()
        .flatten()
        .or_else(|| win.primary_monitor().ok().flatten())
        .ok_or_else(|| crate::error::AppError::msg("无法获取显示器信息"))?;
    let area = monitor.work_area();
    let height = area.size.height;
    let width = EXPANDED_W.min(area.size.width);
    let x = if side == "left" {
        area.position.x
    } else {
        area.position.x + area.size.width as i32 - width as i32
    };
    let y = area.position.y;
    let _ = win.set_size(PhysicalSize::new(width, height));
    let _ = win.set_position(PhysicalPosition::new(x, y));
    Ok(DockState {
        collapsed: false,
        side,
        always_on_top: win.is_always_on_top().unwrap_or(false),
    })
}

#[tauri::command]
pub fn collapse_dock(app: AppHandle, side: String) -> AppResult<DockState> {
    let win = main_window(&app)?;
    let monitor = win
        .current_monitor()
        .ok()
        .flatten()
        .or_else(|| win.primary_monitor().ok().flatten())
        .ok_or_else(|| crate::error::AppError::msg("无法获取显示器信息"))?;
    let area = monitor.work_area();
    let height = area.size.height;
    let width = COLLAPSED_W;
    let x = if side == "left" {
        area.position.x
    } else {
        area.position.x + area.size.width as i32 - width as i32
    };
    let _ = win.set_size(PhysicalSize::new(width, height));
    let _ = win.set_position(PhysicalPosition::new(x, area.position.y));
    Ok(DockState {
        collapsed: true,
        side,
        always_on_top: win.is_always_on_top().unwrap_or(false),
    })
}

#[tauri::command]
pub fn expand_dock(app: AppHandle, side: String) -> AppResult<DockState> {
    dock_to_side(app, side)
}

#[tauri::command]
pub fn snap_if_near_edge(app: AppHandle) -> AppResult<Option<DockState>> {
    let win = main_window(&app)?;
    let pos = win.outer_position().map_err(|e| crate::error::AppError::msg(e.to_string()))?;
    let size = win.outer_size().map_err(|e| crate::error::AppError::msg(e.to_string()))?;
    let monitor = win
        .current_monitor()
        .ok()
        .flatten()
        .or_else(|| win.primary_monitor().ok().flatten())
        .ok_or_else(|| crate::error::AppError::msg("无法获取显示器信息"))?;
    let area = monitor.work_area();
    let left_dist = (pos.x - area.position.x).abs();
    let right_dist = ((pos.x + size.width as i32) - (area.position.x + area.size.width as i32)).abs();
    if left_dist <= EDGE_SNAP_PX {
        return Ok(Some(dock_to_side(app, "left".into())?));
    }
    if right_dist <= EDGE_SNAP_PX {
        return Ok(Some(dock_to_side(app, "right".into())?));
    }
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
