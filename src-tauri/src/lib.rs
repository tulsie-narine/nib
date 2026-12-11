use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use enigo::{Direction, Enigo, Key, Keyboard, Settings};
use tauri::{
    menu::{CheckMenuItem, CheckMenuItemBuilder, MenuBuilder, MenuItemBuilder},
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
    AppHandle, Manager, State,
};
use tauri_plugin_autostart::{MacosLauncher, ManagerExt};
use tauri_plugin_clipboard_manager::ClipboardExt;
use tauri_plugin_sql::{Migration, MigrationKind};

mod ai;
mod badge_click;
mod chatgpt_plan;
mod checker;
mod foreground;
mod migrate;
mod style;
mod watcher;

/// Passed by the autostart entry so a login launch stays in the tray.
const MINIMIZED_ARG: &str = "--minimized";

struct OnboardingState(AtomicBool);

/// The tray's "Check as I type" item, kept in sync with Settings.
pub(crate) struct TrayCheck(pub(crate) CheckMenuItem<tauri::Wry>);

/// Ctrl+<letter> via raw virtual-key codes (VK_A..VK_Z equal ASCII uppercase),
/// which works regardless of keyboard layout.
fn send_ctrl(letter: char) -> Result<(), String> {
    let mut enigo = Enigo::new(&Settings::default()).map_err(|e| e.to_string())?;
    let vk = Key::Other(letter.to_ascii_uppercase() as u32);
    enigo
        .key(Key::Control, Direction::Press)
        .map_err(|e| e.to_string())?;
    let res = enigo.key(vk, Direction::Click).map_err(|e| e.to_string());
    enigo
        .key(Key::Control, Direction::Release)
        .map_err(|e| e.to_string())?;
    res
}

/// Replace the current selection in the focused app: paste `text`, or press
/// Delete when it is empty. Restores the user's clipboard afterwards.
pub(crate) fn paste_text(app: &AppHandle, text: &str) -> Result<(), String> {
    if text.is_empty() {
        let mut enigo = Enigo::new(&Settings::default()).map_err(|e| e.to_string())?;
        return enigo
            .key(Key::Delete, Direction::Click)
            .map_err(|e| e.to_string());
    }
    let clip = app.clipboard();
    let previous = clip.read_text().ok();
    clip.write_text(text).map_err(|e| e.to_string())?;
    std::thread::sleep(Duration::from_millis(60));
    send_ctrl('v')?;
    // Give the target app time to read the clipboard before restoring it.
    std::thread::sleep(Duration::from_millis(250));
    if let Some(p) = previous {
        let _ = clip.write_text(p);
    }
    Ok(())
}

#[tauri::command]
fn check_launch_at_login(app: AppHandle) -> bool {
    app.autolaunch().is_enabled().unwrap_or(false)
}

#[tauri::command]
fn set_launch_at_login(app: AppHandle, enabled: bool) -> bool {
    let autostart = app.autolaunch();
    let _ = if enabled {
        autostart.enable()
    } else {
        autostart.disable()
    };
    autostart.is_enabled().unwrap_or(false)
}

#[tauri::command]
fn set_onboarding_complete(state: State<'_, OnboardingState>, complete: bool) {
    state.0.store(complete, Ordering::Relaxed);
}

#[tauri::command]
fn show_main_window(app: AppHandle) {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.show();
        let _ = w.unminimize();
        let _ = w.set_focus();
    }
}

fn build_tray(app: &tauri::App) -> tauri::Result<()> {
    let open_item = MenuItemBuilder::with_id("open", "Open Nib").build(app)?;
    let check_item = CheckMenuItemBuilder::with_id("checking", "Check as I type")
        .checked(checker::load_prefs(app.handle()).enabled)
        .build(app)?;
    let quit_item = MenuItemBuilder::with_id("quit", "Quit").build(app)?;
    let menu = MenuBuilder::new(app)
        .items(&[&open_item, &check_item])
        .separator()
        .items(&[&quit_item])
        .build()?;
    app.manage(TrayCheck(check_item));

    TrayIconBuilder::with_id("main-tray")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .tooltip("Nib")
        .icon(app.default_window_icon().unwrap().clone())
        .on_menu_event(|app, event| match event.id().as_ref() {
            "open" => show_main_window(app.clone()),
            "checking" => {
                let on = app
                    .state::<TrayCheck>()
                    .0
                    .is_checked()
                    .unwrap_or(true);
                let _ = watcher::set_checking_enabled(app.clone(), on);
            }
            "quit" => app.exit(0),
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                show_main_window(tray.app_handle().clone());
            }
        })
        .build(app)?;
    Ok(())
}

/// Must match `identifier` in tauri.conf.json.
const APP_ID: &str = "app.nib.desktop";

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    migrate::from_old_identifier(APP_ID);
    migrate::credentials(ai::KEYRING_SERVICE);
    let migrations = vec![
        Migration {
            version: 1,
            description: "create_proofs_table",
            sql: "CREATE TABLE proofs (
                    id          TEXT PRIMARY KEY,
                    ts          INTEGER NOT NULL,
                    source_app  TEXT NOT NULL,
                    before_text TEXT NOT NULL,
                    after_text  TEXT,
                    status      TEXT NOT NULL,
                    error       TEXT,
                    screenshot  BLOB
                  );
                  CREATE INDEX idx_proofs_ts ON proofs (ts DESC);",
            kind: MigrationKind::Up,
        },
        Migration {
            version: 2,
            description: "add_completed_ts",
            sql: "ALTER TABLE proofs ADD COLUMN completed_ts INTEGER;",
            kind: MigrationKind::Up,
        },
    ];

    tauri::Builder::default()
        // Must be first: a second launch focuses the running app instead.
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            show_main_window(app.clone());
        }))
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_clipboard_manager::init())
        .plugin(tauri_plugin_autostart::init(
            MacosLauncher::LaunchAgent,
            Some(vec![MINIMIZED_ARG]),
        ))
        .plugin(
            tauri_plugin_sql::Builder::default()
                .add_migrations("sqlite:proofs.db", migrations)
                .build(),
        )
        .manage(OnboardingState(AtomicBool::new(false)))
        .manage(ai::AiState::default())
        .manage(chatgpt_plan::LoginState::default())
        .manage(watcher::WatcherState::default())
        .invoke_handler(tauri::generate_handler![
            check_launch_at_login,
            set_launch_at_login,
            set_onboarding_complete,
            show_main_window,
            ai::ai_status,
            ai::set_api_key,
            ai::set_provider,
            ai::stored_providers,
            ai::remove_api_key,
            ai::get_model_settings,
            ai::set_model,
            ai::rewrite_text,
            ai::get_style,
            ai::set_style,
            chatgpt_plan::chatgpt_login,
            chatgpt_plan::chatgpt_cancel_login,
            watcher::get_check_state,
            watcher::apply_fix,
            watcher::ignore_issue,
            watcher::replace_field_text,
            watcher::get_checker_prefs,
            watcher::set_checking_enabled,
            watcher::set_dictionary,
            watcher::toggle_panel,
        ])
        .setup(|app| {
            // Enable launch-at-login once, on first run.
            if let Ok(dir) = app.path().app_config_dir() {
                let marker = dir.join(".autostart-initialized");
                if !marker.exists() {
                    let _ = std::fs::create_dir_all(&dir);
                    let _ = app.autolaunch().enable();
                    let _ = std::fs::write(marker, b"1");
                }
            }

            if std::env::args().any(|a| a == MINIMIZED_ARG) {
                if let Some(w) = app.get_webview_window("main") {
                    let _ = w.hide();
                }
            }

            build_tray(app)?;
            watcher::start(app.handle().clone());
            badge_click::start(app.handle().clone());
            Ok(())
        })
        .on_window_event(|window, event| {
            if window.label() != "main" {
                return;
            }
            if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                // Closing hides to the tray once set up; Quit lives in the tray menu.
                let onboarded = window
                    .state::<OnboardingState>()
                    .0
                    .load(Ordering::Relaxed);
                if onboarded {
                    api.prevent_close();
                    let _ = window.hide();
                }
            }
        })
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
