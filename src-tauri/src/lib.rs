mod adapters;
mod compact;
mod live;
mod model_config;
mod models;
mod pricing;
mod skins;
mod store;

use models::{AppSettings, CompactResult, MonitorPayload, SkinPack};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tauri::{Emitter, Manager, PhysicalPosition, State};

struct AppState {
    settings: Arc<Mutex<AppSettings>>,
    latest: Arc<Mutex<MonitorPayload>>,
}

#[tauri::command]
fn get_monitor_state(state: State<'_, AppState>) -> MonitorPayload {
    state.latest.lock().unwrap().clone()
}

#[tauri::command]
fn get_settings(state: State<'_, AppState>) -> AppSettings {
    state.settings.lock().unwrap().clone()
}

#[tauri::command]
fn update_settings(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    new_settings: AppSettings,
) -> Result<AppSettings, String> {
    store::save_settings(&new_settings)?;
    {
        let mut s = state.settings.lock().unwrap();
        *s = new_settings.clone();
    }
    let payload = adapters::collect_all_sessions(&new_settings);
    {
        let mut latest = state.latest.lock().unwrap();
        *latest = payload.clone();
    }
    let _ = app.emit("monitor:update", &payload);
    let _ = app.emit("settings:update", &new_settings);
    Ok(new_settings)
}

#[tauri::command]
fn list_skins() -> Vec<SkinPack> {
    skins::list_skins()
}

#[tauri::command]
fn import_skin(folder_path: String) -> Result<SkinPack, String> {
    skins::import_skin_folder(&folder_path)
}

#[tauri::command]
fn trigger_compact(
    state: State<'_, AppState>,
    host_cli: String,
    project_name: String,
    host_app_pid: Option<u32>,
    host_app_name: Option<String>,
) -> CompactResult {
    let cmd = {
        let s = state.settings.lock().unwrap();
        s.compact_commands
            .get(&host_cli)
            .cloned()
            .unwrap_or_else(|| "/compact".into())
    };
    compact::trigger_auto_compact(
        &host_cli,
        &project_name,
        &cmd,
        host_app_pid,
        host_app_name.as_deref(),
    )
}

#[tauri::command]
fn toggle_popover(app: tauri::AppHandle) -> Result<bool, String> {
    let orb = app
        .get_webview_window("orb")
        .ok_or_else(|| "orb window not found".to_string())?;
    let pop = app
        .get_webview_window("popover")
        .ok_or_else(|| "popover window not found".to_string())?;

    if pop.is_visible().unwrap_or(false) {
        pop.hide().map_err(|e| e.to_string())?;
        let _ = app.emit("popover:visibility", false);
        return Ok(false);
    }

    if let Ok(pos) = orb.outer_position() {
        let scale = orb.scale_factor().unwrap_or(1.0);
        let pop_w_logical = 368.0_f64;
        let pop_h_logical = 340.0_f64;
        let orb_size = orb.outer_size().ok();
        let orb_w_physical = orb_size
            .map(|s| s.width as f64)
            .unwrap_or(114.0 * scale);
        let orb_h_physical = orb_size
            .map(|s| s.height as f64)
            .unwrap_or(112.0 * scale);
        // Anchor popover to the actual orb dock height (bottom 112 logical px) even if orb had a banner above
        let dock_h_physical = (112.0 * scale).min(orb_h_physical);
        let dock_top_y = pos.y as f64 + (orb_h_physical - dock_h_physical);
        let pop_w_physical = pop_w_logical * scale;
        let pop_h_physical = pop_h_logical * scale;
        let gap_physical = 6.0 * scale;
        let margin = 12.0 * scale;

        // Query current monitor bounds so popover never gets clipped at any screen edge
        let (mon_x, mon_y, mon_w, mon_h) = orb
            .current_monitor()
            .ok()
            .flatten()
            .or_else(|| orb.primary_monitor().ok().flatten())
            .map(|m| {
                (
                    m.position().x as f64,
                    m.position().y as f64,
                    m.size().width as f64,
                    m.size().height as f64,
                )
            })
            .unwrap_or((0.0, 0.0, 1440.0 * scale, 900.0 * scale));

        let min_x = mon_x + margin;
        let max_x = (mon_x + mon_w - pop_w_physical - margin).max(min_x);
        // Align popover horizontally near the orb center, clamped within screen bounds
        let desired_x = pos.x as f64 + (orb_w_physical - pop_w_physical) * 0.25;
        let x = desired_x.clamp(min_x, max_x) as i32;

        let min_y = mon_y + 28.0 * scale;
        let max_y = (mon_y + mon_h - pop_h_physical - margin).max(min_y);
        let above_y = dock_top_y - pop_h_physical - gap_physical;
        let below_y = dock_top_y + dock_h_physical + gap_physical;
        let y = if above_y >= min_y {
            above_y.clamp(min_y, max_y) as i32
        } else {
            below_y.clamp(min_y, max_y) as i32
        };

        let _ = pop.set_size(tauri::LogicalSize::new(pop_w_logical, pop_h_logical));
        let _ = pop.set_position(PhysicalPosition::new(x, y));
    }
    pop.show().map_err(|e| e.to_string())?;
    let _ = pop.set_focus();
    let _ = app.emit("popover:visibility", true);
    Ok(true)
}

#[tauri::command]
fn hide_popover(app: tauri::AppHandle) {
    if let Some(pop) = app.get_webview_window("popover") {
        let _ = pop.hide();
        let _ = app.emit("popover:visibility", false);
    }
}

fn resize_window_anchored_bottom(win: &tauri::WebviewWindow, width: f64, height: f64) {
    let scale = win.scale_factor().unwrap_or(1.0);
    let new_h_phys = (height * scale).round();
    if let (Ok(pos), Ok(cur_size)) = (win.outer_position(), win.outer_size()) {
        let delta_y = cur_size.height as f64 - new_h_phys;
        if delta_y.abs() >= 1.0 {
            let min_y = win
                .current_monitor()
                .ok()
                .flatten()
                .or_else(|| win.primary_monitor().ok().flatten())
                .map(|m| m.position().y as f64 + 28.0 * scale)
                .unwrap_or(28.0 * scale);
            let next_y = (pos.y as f64 + delta_y).max(min_y).round() as i32;
            let _ = win.set_position(PhysicalPosition::new(pos.x, next_y));
        }
    }
    let _ = win.set_size(tauri::LogicalSize::new(width, height));
}

#[tauri::command]
fn resize_orb_window(app: tauri::AppHandle, width: f64, height: f64) {
    if let Some(orb) = app.get_webview_window("orb") {
        resize_window_anchored_bottom(&orb, width, height);
    }
}

#[tauri::command]
fn resize_popover_window(app: tauri::AppHandle, width: f64, height: f64) {
    if let Some(pop) = app.get_webview_window("popover") {
        if pop.is_visible().unwrap_or(false) {
            resize_window_anchored_bottom(&pop, width, height);
        }
    }
}

#[tauri::command]
fn open_accessibility_settings() -> Result<(), String> {
    #[cfg(target_os = "macos")]
    {
        std::process::Command::new("open")
            .arg("x-apple.systempreferences:com.apple.preference.security?Privacy_Accessibility")
            .spawn()
            .map_err(|e| format!("无法打开系统设置: {e}"))?;
        Ok(())
    }
    #[cfg(not(target_os = "macos"))]
    {
        Ok(())
    }
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let initial_settings = store::load_settings();
    let initial_payload = adapters::collect_all_sessions(&initial_settings);
    let settings_arc = Arc::new(Mutex::new(initial_settings));
    let latest_arc = Arc::new(Mutex::new(initial_payload));

    let bg_settings = Arc::clone(&settings_arc);
    let bg_latest = Arc::clone(&latest_arc);

    tauri::Builder::default()
        .plugin(tauri_plugin_clipboard_manager::init())
        .plugin(tauri_plugin_dialog::init())
        .manage(AppState {
            settings: settings_arc,
            latest: latest_arc,
        })
        .setup(move |app| {
            #[cfg(target_os = "macos")]
            if let Some(pop) = app.get_webview_window("popover") {
                use window_vibrancy::{
                    apply_vibrancy, NSVisualEffectMaterial, NSVisualEffectState,
                };
                let _ = apply_vibrancy(
                    &pop,
                    NSVisualEffectMaterial::HudWindow,
                    Some(NSVisualEffectState::Active),
                    Some(18.0),
                );
            }
            let handle = app.handle().clone();
            std::thread::spawn(move || loop {
                std::thread::sleep(Duration::from_secs(2));
                let s = bg_settings.lock().unwrap().clone();
                let payload = adapters::collect_all_sessions(&s);
                {
                    let mut latest = bg_latest.lock().unwrap();
                    *latest = payload.clone();
                }
                let _ = handle.emit("monitor:update", &payload);
            });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            get_monitor_state,
            get_settings,
            update_settings,
            list_skins,
            import_skin,
            trigger_compact,
            toggle_popover,
            hide_popover,
            resize_orb_window,
            resize_popover_window,
            open_accessibility_settings,
        ])
        .run(tauri::generate_context!())
        .expect("error while running elk-monitor");
}
