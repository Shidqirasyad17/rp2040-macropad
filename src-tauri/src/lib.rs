use chrono::Local;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::io::{BufRead, BufReader, Write};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};
use sysinfo::System;
use tauri::menu::{Menu, MenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Emitter, Manager};

static IS_CONNECTED: AtomicBool = AtomicBool::new(false);
static SERIAL_PORT_WRITER: Mutex<Option<Box<dyn serialport::SerialPort>>> = Mutex::new(None);

#[cfg(windows)]
extern "system" {
    fn keybd_event(b_vk: u8, b_scan: u8, dw_flags: u32, dw_extra_info: usize);
    fn VkKeyScanA(ch: u8) -> i16;
}

const KEYEVENTF_EXTENDEDKEY: u32 = 0x0001;
const KEYEVENTF_KEYUP: u32 = 0x0002;
const KEYEVENTF_UNICODE: u32 = 0x0004;

#[derive(Debug, Serialize, Deserialize, Clone)]
struct ActionMapping {
    r#type: String,
    value: String,
}

fn get_db_path() -> std::path::PathBuf {
    if let Ok(appdata) = std::env::var("APPDATA") {
        let base = std::path::PathBuf::from(appdata);
        let new_dir = base.join("AxonMacropad");
        let _ = std::fs::create_dir_all(&new_dir);
        let new_db = new_dir.join("macropad.db");

        // Migrasi otomatis dari database lama jika file baru belum ada (file lama tidak dihapus)
        let legacy_db = base.join("AxonMacrodeck").join("macrodeck.db");
        if !new_db.exists() && legacy_db.exists() {
            let _ = std::fs::copy(&legacy_db, &new_db);
        }

        new_db
    } else {
        std::path::PathBuf::from("macropad.db")
    }
}

fn get_db() -> Result<rusqlite::Connection, String> {
    let path = get_db_path();
    let conn = rusqlite::Connection::open(path).map_err(|e| e.to_string())?;
    conn.execute(
        "CREATE TABLE IF NOT EXISTS button_mappings (
            button_index INTEGER PRIMARY KEY,
            action_type TEXT NOT NULL,
            action_value TEXT NOT NULL
        )",
        [],
    )
    .map_err(|e| e.to_string())?;

    conn.execute(
        "CREATE TABLE IF NOT EXISTS encoder_mappings (
            encoder_key TEXT PRIMARY KEY,
            action_type TEXT NOT NULL,
            action_value TEXT NOT NULL
        )",
        [],
    )
    .map_err(|e| e.to_string())?;

    Ok(conn)
}

unsafe fn press_key(vk: u8, extended: bool) {
    let flag = if extended { KEYEVENTF_EXTENDEDKEY } else { 0 };
    keybd_event(vk, 0, flag, 0);
}

unsafe fn release_key(vk: u8, extended: bool) {
    let flag = if extended { KEYEVENTF_EXTENDEDKEY | KEYEVENTF_KEYUP } else { KEYEVENTF_KEYUP };
    keybd_event(vk, 0, flag, 0);
}

fn parse_single_key(name: &str) -> Option<(u8, bool)> {
    match name.trim().to_lowercase().as_str() {
        "volume up" | "volume_up" | "volup" => Some((0xAF, true)),
        "volume down" | "volume_down" | "voldown" => Some((0xAE, true)),
        "volume mute" | "volume_mute" | "mute" => Some((0xAD, true)),
        "next track" | "next_track" => Some((0xB0, true)),
        "prev track" | "prev_track" => Some((0xB1, true)),
        "play/pause" | "play_pause" | "play" => Some((0xB3, true)),
        "left" => Some((0x25, true)),
        "up" => Some((0x26, true)),
        "right" => Some((0x27, true)),
        "down" => Some((0x28, true)),
        "space" => Some((0x20, false)),
        "enter" | "return" => Some((0x0D, false)),
        "esc" | "escape" => Some((0x1B, false)),
        "tab" => Some((0x09, false)),
        "backspace" => Some((0x08, false)),
        "delete" | "del" => Some((0x2E, true)),
        "ctrl" | "control" => Some((0x11, false)),
        "alt" => Some((0x12, false)),
        "shift" => Some((0x10, false)),
        "win" | "cmd" | "super" => Some((0x5B, true)),
        "f1" => Some((0x70, false)), "f2" => Some((0x71, false)), "f3" => Some((0x72, false)),
        "f4" => Some((0x73, false)), "f5" => Some((0x74, false)), "f6" => Some((0x75, false)),
        "f7" => Some((0x76, false)), "f8" => Some((0x77, false)), "f9" => Some((0x78, false)),
        "f10" => Some((0x79, false)), "f11" => Some((0x7A, false)), "f12" => Some((0x7B, false)),
        s if s.len() == 1 => {
            let ch = s.as_bytes()[0];
            let vk = unsafe { VkKeyScanA(ch) };
            if vk != -1 {
                Some(((vk & 0xFF) as u8, false))
            } else {
                Some((ch.to_ascii_uppercase(), false))
            }
        }
        _ => None,
    }
}

fn execute_hotkey(hotkey_str: &str) {
    let parts: Vec<&str> = hotkey_str.split('+').collect();
    let mut parsed_keys = Vec::new();

    for part in parts {
        if let Some(key_info) = parse_single_key(part) {
            parsed_keys.push(key_info);
        }
    }

    if parsed_keys.is_empty() {
        if let Some(key_info) = parse_single_key(hotkey_str) {
            parsed_keys.push(key_info);
        }
    }

    if parsed_keys.is_empty() {
        return;
    }

    unsafe {
        for (vk, ext) in &parsed_keys {
            press_key(*vk, *ext);
            thread::sleep(Duration::from_millis(5));
        }
        thread::sleep(Duration::from_millis(15));
        for (vk, ext) in parsed_keys.iter().rev() {
            release_key(*vk, *ext);
            thread::sleep(Duration::from_millis(5));
        }
    }
}

fn run_action(action_type: &str, action_value: &str) {
    match action_type {
        "hotkey" => {
            execute_hotkey(action_value);
        }
        "open_app" | "run_cmd" => {
            let _ = std::process::Command::new("cmd")
                .args(["/C", action_value])
                .spawn();
        }
        "open_url" => {
            let _ = std::process::Command::new("cmd")
                .args(["/C", "start", "", action_value])
                .spawn();
        }
        "type_text" => {
            unsafe {
                for ch in action_value.chars() {
                    let utf16 = ch as u16;
                    keybd_event(0, (utf16 & 0xFF) as u8, KEYEVENTF_UNICODE, 0);
                    keybd_event(0, (utf16 & 0xFF) as u8, KEYEVENTF_UNICODE | KEYEVENTF_KEYUP, 0);
                }
            }
        }
        _ => {}
    }
}

fn start_serial_service(app_handle: AppHandle) {
    thread::spawn(move || {
        let mut sys = System::new_all();
        let mut was_connected = false;

        loop {
            let ports = serialport::available_ports().unwrap_or_default();
            let target_port = ports.into_iter().find(|p| {
                let name = p.port_name.to_lowercase();
                name.contains("com") || name.contains("tty") || name.contains("usb")
            });

            if let Some(port_info) = target_port {
                let port_name = port_info.port_name;

                if let Ok(port) = serialport::new(&port_name, 115_200)
                    .timeout(Duration::from_millis(500))
                    .open()
                {
                    IS_CONNECTED.store(true, Ordering::SeqCst);
                    was_connected = true;
                    let _ = app_handle.emit("serial_status", true);

                    if let Ok(cloned_for_restart) = port.try_clone() {
                        if let Ok(mut w) = SERIAL_PORT_WRITER.lock() {
                            *w = Some(cloned_for_restart);
                        }
                    }

                    let port_arc = Arc::new(Mutex::new(port));
                    let reader_port = Arc::clone(&port_arc);

                    let reader_handle = thread::spawn(move || {
                        let mut last_btn_press: HashMap<u32, Instant> = HashMap::new();
                        let mut last_enc_rotate: HashMap<String, Instant> = HashMap::new();

                        if let Ok(guard) = reader_port.lock() {
                            if let Ok(cloned_stream) = guard.try_clone() {
                                drop(guard);
                                let mut reader = BufReader::new(cloned_stream);
                                let mut line = String::new();

                                loop {
                                    match reader.read_line(&mut line) {
                                        Ok(0) => break,
                                        Ok(_) => {
                                            let clean = line.trim();
                                            if clean.starts_with('{') && clean.ends_with('}') {
                                                let json_str = clean
                                                    .replace('\'', "\"")
                                                    .replace("True", "true")
                                                    .replace("False", "false");

                                                if let Ok(v) = serde_json::from_str::<serde_json::Value>(&json_str) {
                                                    let now = Instant::now();

                                                    if let (Some(btn), Some(t)) = (v.get("button"), v.get("type")) {
                                                        if t.as_str() == Some("press") {
                                                            let btn_idx = btn.as_u64().unwrap_or(0) as u32;
                                                            let is_debounced = last_btn_press
                                                                .get(&btn_idx)
                                                                .map(|last_time| now.duration_since(*last_time) < Duration::from_millis(250))
                                                                .unwrap_or(false);

                                                            if !is_debounced {
                                                                last_btn_press.insert(btn_idx, now);
                                                                if let Ok(conn) = get_db() {
                                                                    if let Ok(mut stmt) = conn.prepare("SELECT action_type, action_value FROM button_mappings WHERE button_index = ?1") {
                                                                        if let Ok(mut rows) = stmt.query(rusqlite::params![btn_idx]) {
                                                                            if let Ok(Some(row)) = rows.next() {
                                                                                let a_type: String = row.get(0).unwrap_or_default();
                                                                                let a_val: String = row.get(1).unwrap_or_default();
                                                                                run_action(&a_type, &a_val);
                                                                            }
                                                                        }
                                                                    }
                                                                }
                                                            }
                                                        }
                                                    }

                                                    if let (Some(enc), Some(t)) = (v.get("encoder"), v.get("type")) {
                                                        let enc_key = format!("encoder_{}_{}", enc, t.as_str().unwrap_or(""));
                                                        let is_debounced = last_enc_rotate
                                                            .get(&enc_key)
                                                            .map(|last_time| now.duration_since(*last_time) < Duration::from_millis(30))
                                                            .unwrap_or(false);

                                                        if !is_debounced {
                                                            last_enc_rotate.insert(enc_key.clone(), now);
                                                            if let Ok(conn) = get_db() {
                                                                if let Ok(mut stmt) = conn.prepare("SELECT action_type, action_value FROM encoder_mappings WHERE encoder_key = ?1") {
                                                                    if let Ok(mut rows) = stmt.query(rusqlite::params![enc_key]) {
                                                                        if let Ok(Some(row)) = rows.next() {
                                                                            let a_type: String = row.get(0).unwrap_or_default();
                                                                            let a_val: String = row.get(1).unwrap_or_default();
                                                                            run_action(&a_type, &a_val);
                                                                        }
                                                                    }
                                                                }
                                                            }
                                                        }
                                                    }
                                                }
                                            }
                                            line.clear();
                                        }
                                        Err(e) => {
                                            if e.kind() == std::io::ErrorKind::TimedOut {
                                                continue;
                                            } else {
                                                break;
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    });

                    loop {
                        thread::sleep(Duration::from_secs(3));
                        sys.refresh_cpu_usage();
                        sys.refresh_memory();

                        let now = Local::now();
                        let time_str = now.format("%H:%M").to_string();
                        let day_str = now.format("%a").to_string();
                        let date_str = now.format("%d %b").to_string();

                        let cpu_usage = sys.global_cpu_info().cpu_usage() as u32;
                        let total_mem = sys.total_memory();
                        let used_mem = sys.used_memory();
                        let ram_usage = if total_mem > 0 {
                            ((used_mem as f64 / total_mem as f64) * 100.0) as u32
                        } else {
                            0
                        };

                        let payload = format!(
                            "{{\"type\":\"sys_info\",\"time\":\"{}\",\"day\":\"{}\",\"date\":\"{}\",\"cpu\":{},\"ram\":{}}}\n",
                            time_str, day_str, date_str, cpu_usage, ram_usage
                        );

                        if let Ok(mut guard) = port_arc.lock() {
                            if guard.write_all(payload.as_bytes()).is_err() {
                                break;
                            }
                        } else {
                            break;
                        }
                    }

                    let _ = reader_handle.join();
                }
            }

            if was_connected {
                IS_CONNECTED.store(false, Ordering::SeqCst);
                was_connected = false;
                let _ = app_handle.emit("serial_status", false);
            }

            thread::sleep(Duration::from_secs(1));
        }
    });
}

#[tauri::command]
fn get_connection_status() -> bool {
    IS_CONNECTED.load(Ordering::SeqCst)
}

#[tauri::command]
fn restart_device() -> Result<(), String> {
    if let Ok(mut guard) = SERIAL_PORT_WRITER.lock() {
        if let Some(port) = guard.as_mut() {
            let _ = port.write_all(b"{\"type\":\"reset\"}\n");
            let _ = port.flush();
            return Ok(());
        }
    }
    Err("Perangkat belum terhubung".to_string())
}

#[tauri::command]
fn get_button_mappings() -> Result<HashMap<u32, ActionMapping>, String> {
    let conn = get_db()?;
    let mut stmt = conn
        .prepare("SELECT button_index, action_type, action_value FROM button_mappings")
        .map_err(|e| e.to_string())?;

    let rows = stmt
        .query_map([], |row| {
            let idx: u32 = row.get(0)?;
            let action = ActionMapping {
                r#type: row.get(1)?,
                value: row.get(2)?,
            };
            Ok((idx, action))
        })
        .map_err(|e| e.to_string())?;

    let mut map = HashMap::new();
    for row in rows {
        if let Ok((idx, action)) = row {
            map.insert(idx, action);
        }
    }
    Ok(map)
}

#[tauri::command]
fn save_button_mapping(button_index: u32, action_type: String, action_value: String) -> Result<(), String> {
    let conn = get_db()?;
    conn.execute(
        "INSERT OR REPLACE INTO button_mappings (button_index, action_type, action_value) VALUES (?1, ?2, ?3)",
        rusqlite::params![button_index, action_type, action_value],
    )
    .map_err(|e| e.to_string())?;
    Ok(())
}

#[tauri::command]
fn delete_button_mapping(button_index: u32) -> Result<(), String> {
    let conn = get_db()?;
    conn.execute(
        "DELETE FROM button_mappings WHERE button_index = ?1",
        rusqlite::params![button_index],
    )
    .map_err(|e| e.to_string())?;
    Ok(())
}

#[tauri::command]
fn get_encoder_mappings() -> Result<HashMap<String, ActionMapping>, String> {
    let conn = get_db()?;
    let mut stmt = conn
        .prepare("SELECT encoder_key, action_type, action_value FROM encoder_mappings")
        .map_err(|e| e.to_string())?;

    let rows = stmt
        .query_map([], |row| {
            let key: String = row.get(0)?;
            let action = ActionMapping {
                r#type: row.get(1)?,
                value: row.get(2)?,
            };
            Ok((key, action))
        })
        .map_err(|e| e.to_string())?;

    let mut map = HashMap::new();
    for row in rows {
        if let Ok((key, action)) = row {
            map.insert(key, action);
        }
    }
    Ok(map)
}

#[tauri::command]
fn save_encoder_mapping(encoder_key: String, action_type: String, action_value: String) -> Result<(), String> {
    let conn = get_db()?;
    conn.execute(
        "INSERT OR REPLACE INTO encoder_mappings (encoder_key, action_type, action_value) VALUES (?1, ?2, ?3)",
        rusqlite::params![encoder_key, action_type, action_value],
    )
    .map_err(|e| e.to_string())?;
    Ok(())
}

#[tauri::command]
fn delete_encoder_mapping(encoder_key: String) -> Result<(), String> {
    let conn = get_db()?;
    conn.execute(
        "DELETE FROM encoder_mappings WHERE encoder_key = ?1",
        rusqlite::params![encoder_key],
    )
    .map_err(|e| e.to_string())?;
    Ok(())
}

#[tauri::command]
fn execute_action(action_type: String, action_value: String) -> Result<String, String> {
    run_action(&action_type, &action_value);
    Ok("Sukses eksekusi".to_string())
}

#[tauri::command]
fn minimize_window(window: tauri::Window) {
    let _ = window.minimize();
}

#[tauri::command]
fn toggle_maximize_window(window: tauri::Window) {
    if window.is_maximized().unwrap_or(false) {
        let _ = window.unmaximize();
    } else {
        let _ = window.maximize();
    }
}

#[tauri::command]
fn close_window(window: tauri::Window) {
    let _ = window.hide();
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .setup(|app| {
            let _ = get_db();
            let show_item = MenuItem::with_id(app, "show", "Buka Axon Macropad", true, None::<&str>)?;
            let quit_item = MenuItem::with_id(app, "quit", "Keluar", true, None::<&str>)?;
            let menu = Menu::with_items(app, &[&show_item, &quit_item])?;

            let mut tray_builder = TrayIconBuilder::new()
                .tooltip("Axon Macropad")
                .menu(&menu)
                .show_menu_on_left_click(false);

            if let Some(icon) = app.default_window_icon() {
                tray_builder = tray_builder.icon(icon.clone());
            }

            let _tray = tray_builder
                .on_menu_event(|app, event| match event.id.as_ref() {
                    "show" => {
                        if let Some(window) = app.get_webview_window("main") {
                            let _ = window.show();
                            let _ = window.unminimize();
                            let _ = window.set_focus();
                        }
                    }
                    "quit" => {
                        app.exit(0);
                    }
                    _ => {}
                })
                .on_tray_icon_event(|tray, event| {
                    if let TrayIconEvent::Click {
                        button: MouseButton::Left,
                        button_state: MouseButtonState::Up,
                        ..
                    } = event
                    {
                        let app = tray.app_handle();
                        if let Some(window) = app.get_webview_window("main") {
                            let _ = window.show();
                            let _ = window.unminimize();
                            let _ = window.set_focus();
                        }
                    }
                })
                .build(app)?;

            if let Some(window) = app.get_webview_window("main") {
                if let Some(icon) = app.default_window_icon() {
                    let _ = window.set_icon(icon.clone());
                }
            }

            start_serial_service(app.handle().clone());
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            minimize_window,
            toggle_maximize_window,
            close_window,
            execute_action,
            get_button_mappings,
            save_button_mapping,
            delete_button_mapping,
            get_encoder_mappings,
            save_encoder_mapping,
            delete_encoder_mapping,
            get_connection_status,
            restart_device
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}