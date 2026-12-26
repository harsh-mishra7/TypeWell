mod autostart;
mod capture;
mod config;
mod db;
mod gemini;
mod hotkey;
mod secrets;

use serde::Serialize;
use std::path::PathBuf;
use std::sync::Mutex;
use tauri::ipc::Channel;
use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::TrayIconBuilder;
use tauri::{AppHandle, Emitter, Manager, State, WindowEvent};

const MAX_CHARS: usize = 8000;
const KEYRING_SERVICE: &str = "typewell";
const KEYRING_USER: &str = "gemini_api_key";

struct AppState {
    db: Mutex<rusqlite::Connection>,
    settings: Mutex<config::Settings>,
    settings_path: PathBuf,
    api_key: Mutex<Option<String>>,
    /// The capture waiting for the popup to pick it up.
    pending: Mutex<Option<Capture>>,
}

#[derive(Clone, Serialize)]
struct Capture {
    text: Option<String>,
    error: Option<String>,
}

#[derive(Serialize)]
struct Done {
    id: i64,
    improved: String,
    changes: Vec<gemini::Change>,
}

#[derive(Serialize)]
struct SettingsView {
    hotkey: String,
    hotkey_label: String,
    model: String,
    autostart: bool,
    theme: String,
    has_key: bool,
    hotkey_supported: bool,
    trigger_command: String,
    saved_messages: i64,
}

// The keyring library must not run on an async runtime thread, so use a plain thread.
fn keyring_call<T: Send + 'static>(f: impl FnOnce(keyring::Entry) -> Result<T, String> + Send + 'static) -> Result<T, String> {
    std::thread::spawn(move || {
        let entry = keyring::Entry::new(KEYRING_SERVICE, KEYRING_USER)
            .map_err(|e| format!("Could not open the system keyring: {e}"))?;
        f(entry)
    })
    .join()
    .map_err(|_| "The system keyring did not respond.".to_string())?
}

fn load_api_key() -> Result<Option<String>, String> {
    keyring_call(|entry| match entry.get_password() {
        Ok(p) => Ok(Some(p)),
        Err(keyring::Error::NoEntry) => Ok(None),
        Err(e) => Err(format!("Could not read the API key from the system keyring: {e}")),
    })
}

fn show_window(app: &AppHandle, label: &str) {
    if let Some(w) = app.get_webview_window(label) {
        let _ = w.show();
        let _ = w.unminimize();
        let _ = w.set_focus();
    }
}

/// Runs when the user presses the hotkey: read the selection and show the popup.
fn trigger(app: &AppHandle) {
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        let capture = match capture::selected_text().await {
            Ok(t) if t.trim().is_empty() => Capture {
                text: None,
                error: Some("No text is selected. Select the message you want to improve, then press the hotkey.".into()),
            },
            Ok(t) => Capture { text: Some(t), error: None },
            Err(e) => Capture { text: None, error: Some(e) },
        };
        *app.state::<AppState>().pending.lock().unwrap() = Some(capture);
        show_window(&app, "popup");
        let _ = app.emit_to("popup", "capture", ());
    });
}

#[tauri::command]
fn take_pending(state: State<'_, AppState>) -> Option<Capture> {
    state.pending.lock().unwrap().take()
}

/// Checks that the text may be sent to Gemini. Returns the API key and the model to use.
fn ready_to_send(state: &AppState, text: &str) -> Result<(String, String), String> {
    if text.chars().count() > MAX_CHARS {
        return Err(format!("This text is too long. TypeWell checks messages of up to {MAX_CHARS} characters."));
    }
    if let Some(kind) = secrets::find(text) {
        return Err(format!("This text looks like it contains {kind}. TypeWell did not send or save it."));
    }
    let key = state
        .api_key
        .lock()
        .unwrap()
        .clone()
        .ok_or("Add your Gemini API key in settings to start.")?;
    if text.contains(key.as_str()) {
        return Err("This text contains your Gemini API key. TypeWell did not send or save it.".into());
    }
    let model = state.settings.lock().unwrap().model.clone();
    Ok((key, model))
}

#[tauri::command]
async fn improve(state: State<'_, AppState>, text: String, on_text: Channel<String>) -> Result<Done, String> {
    let (key, model) = ready_to_send(&state, &text)?;

    let raw = gemini::stream_improve(&key, &model, Some("minimal"), &text, |full| {
        let _ = on_text.send(gemini::visible_part(full).to_string());
    })
    .await?;
    let (improved, changes) = gemini::parse(&raw);

    let id = db::insert_entry(&mut state.db.lock().unwrap(), &text, &improved, &changes)
        .map_err(|e| format!("Could not save the message: {e}"))?;
    Ok(Done { id, improved, changes })
}

/// Other ways to write the same message. They are shown only and not saved.
#[tauri::command]
async fn variants(state: State<'_, AppState>, text: String) -> Result<Vec<gemini::Variant>, String> {
    let (key, model) = ready_to_send(&state, &text)?;
    gemini::variants(&key, &model, Some("minimal"), &text).await
}

/// More variants in the style of one of the variants already shown.
#[tauri::command]
async fn more_variants(state: State<'_, AppState>, text: String, style: String, existing: Vec<String>) -> Result<Vec<gemini::Variant>, String> {
    let (key, model) = ready_to_send(&state, &text)?;
    // The style name comes from an earlier answer of the model. Keep it a short plain label.
    let style: String = style.chars().filter(|c| c.is_alphanumeric() || " -".contains(*c)).take(40).collect();
    let style = style.trim();
    if style.is_empty() || existing.len() > 30 {
        return Err("Could not get more variants of this type. Press \"More variants\" to start again.".into());
    }
    gemini::more_variants(&key, &model, Some("minimal"), &text, style, &existing).await
}

/// Records what the user did with a result. For "replace" and "copy" the text goes to the
/// clipboard. Returns true when the text was also pasted into the app the user came from.
#[tauri::command]
async fn finish(app: AppHandle, state: State<'_, AppState>, id: Option<i64>, action: String, text: Option<String>) -> Result<bool, String> {
    if !matches!(action.as_str(), "replace" | "copy" | "dismiss") {
        return Err("Unknown action.".into());
    }
    if let Some(id) = id {
        let _ = db::set_action(&state.db.lock().unwrap(), id, &action);
    }
    if action == "dismiss" {
        return Ok(false);
    }
    capture::copy(&text.unwrap_or_default()).await?;
    if action == "replace" && capture::can_paste() {
        if let Some(w) = app.get_webview_window("popup") {
            let _ = w.hide();
        }
        tokio::time::sleep(std::time::Duration::from_millis(200)).await;
        return Ok(capture::try_paste().await);
    }
    Ok(false)
}

#[tauri::command]
fn hide_popup(app: AppHandle) {
    if let Some(w) = app.get_webview_window("popup") {
        let _ = w.hide();
    }
}

#[tauri::command]
fn open_settings(app: AppHandle) {
    show_window(&app, "settings");
    let _ = app.emit_to("settings", "refresh", ());
}

#[tauri::command]
fn get_settings(state: State<'_, AppState>) -> SettingsView {
    let s = state.settings.lock().unwrap().clone();
    SettingsView {
        hotkey: s.hotkey,
        hotkey_label: s.hotkey_label,
        model: s.model,
        autostart: s.autostart,
        theme: s.theme,
        has_key: state.api_key.lock().unwrap().is_some(),
        hotkey_supported: hotkey::supported(),
        trigger_command: hotkey::trigger_command(),
        saved_messages: db::count(&state.db.lock().unwrap()).unwrap_or(0),
    }
}

#[tauri::command]
#[allow(clippy::too_many_arguments)]
fn save_settings(
    app: AppHandle,
    state: State<'_, AppState>,
    hotkey: String,
    hotkey_label: String,
    model: String,
    autostart: bool,
    theme: String,
    api_key: Option<String>,
) -> Result<(), String> {
    if !config::THEMES.contains(&theme.as_str()) {
        return Err("Unknown theme.".into());
    }
    let model = model.trim().to_string();
    if model.is_empty() {
        return Err("Enter a model name.".into());
    }
    if let Some(key) = api_key.map(|k| k.trim().to_string()).filter(|k| !k.is_empty()) {
        let stored = key.clone();
        keyring_call(move |entry| {
            entry
                .set_password(&stored)
                .map_err(|e| format!("Could not save the API key in the system keyring: {e}"))
        })?;
        *state.api_key.lock().unwrap() = Some(key);
    }
    let changed_hotkey = state.settings.lock().unwrap().hotkey != hotkey;
    if !hotkey.is_empty() && hotkey::supported() {
        // Register every time, so the shortcut also follows the app if it moved.
        hotkey::register(&hotkey)?;
    } else if changed_hotkey && !hotkey.is_empty() {
        return Err("TypeWell can set the hotkey by itself only on GNOME. On this desktop, add the shortcut in your system settings with the command shown below.".into());
    }
    autostart::sync(autostart)?;
    let new = config::Settings { hotkey, hotkey_label, model, autostart, theme: theme.clone() };
    config::save(&state.settings_path, &new)?;
    *state.settings.lock().unwrap() = new;
    let _ = app.emit("theme", theme);
    Ok(())
}

#[tauri::command]
fn get_theme(state: State<'_, AppState>) -> String {
    let theme = state.settings.lock().unwrap().theme.clone();
    if config::THEMES.contains(&theme.as_str()) { theme } else { config::THEMES[0].into() }
}

#[tauri::command]
fn delete_all_data(state: State<'_, AppState>) -> Result<(), String> {
    db::delete_all(&state.db.lock().unwrap()).map_err(|e| format!("Could not delete the data: {e}"))
}

pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, argv, _cwd| {
            if argv.iter().any(|a| a == "--trigger") {
                trigger(app);
            } else {
                open_settings(app.clone());
            }
        }))
        .setup(|app| {
            let dir = app.path().app_data_dir()?;
            std::fs::create_dir_all(&dir)?;
            let settings_path = dir.join("settings.json");
            let api_key = load_api_key().unwrap_or_else(|e| {
                eprintln!("typewell: {e}");
                None
            });
            let has_key = api_key.is_some();
            let settings = config::load(&settings_path);
            let has_hotkey = !settings.hotkey.is_empty();
            if let Err(e) = autostart::sync(settings.autostart) {
                eprintln!("typewell: {e}");
            }
            app.manage(AppState {
                db: Mutex::new(db::open(&dir.join("typewell.db"))?),
                settings: Mutex::new(settings),
                settings_path,
                api_key: Mutex::new(api_key),
                pending: Mutex::new(None),
            });

            let improve_item = MenuItem::with_id(app, "improve", "Improve selected text", true, None::<&str>)?;
            let settings_item = MenuItem::with_id(app, "settings", "Settings", true, None::<&str>)?;
            let quit_item = MenuItem::with_id(app, "quit", "Quit TypeWell", true, None::<&str>)?;
            let menu = Menu::with_items(
                app,
                &[&improve_item, &settings_item, &PredefinedMenuItem::separator(app)?, &quit_item],
            )?;
            TrayIconBuilder::with_id("main")
                .icon(app.default_window_icon().expect("window icon").clone())
                .tooltip("TypeWell")
                .menu(&menu)
                .on_menu_event(|app, event| match event.id.as_ref() {
                    "improve" => trigger(app),
                    "settings" => open_settings(app.clone()),
                    "quit" => app.exit(0),
                    _ => {}
                })
                .build(app)?;

            // Closing a window hides it. The app keeps running in the tray.
            for label in ["popup", "settings"] {
                if let Some(w) = app.get_webview_window(label) {
                    let win = w.clone();
                    w.on_window_event(move |event| {
                        if let WindowEvent::CloseRequested { api, .. } = event {
                            api.prevent_close();
                            let _ = win.hide();
                        }
                    });
                }
            }

            if std::env::args().any(|a| a == "--trigger") {
                trigger(app.handle());
            } else if !has_key || !has_hotkey {
                show_window(app.handle(), "settings");
            }
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            take_pending,
            improve,
            variants,
            more_variants,
            finish,
            hide_popup,
            open_settings,
            get_settings,
            save_settings,
            get_theme,
            delete_all_data
        ])
        .run(tauri::generate_context!())
        .expect("error while running TypeWell");
}

#[cfg(test)]
mod live_tests {
    use super::*;

    /// Calls the real Gemini API with the key saved in the system keyring.
    /// Run with: cargo test live -- --ignored --nocapture
    #[test]
    #[ignore]
    fn live_gemini_rewrite() {
        let key = load_api_key().unwrap().expect("no API key in the keyring");
        let model = std::env::var("TYPEWELL_MODEL").unwrap_or_else(|_| config::DEFAULT_MODEL.into());
        let thinking = std::env::var("TYPEWELL_THINKING").ok();
        let text = "i has went to office yesterday and me and my manager discuss about the project, it were going good";
        let started = std::time::Instant::now();
        let mut first = None;
        let mut updates = 0;
        let raw = tauri::async_runtime::block_on(gemini::stream_improve(&key, &model, thinking.as_deref(), text, |_| {
            first.get_or_insert_with(|| started.elapsed());
            updates += 1;
        }))
        .unwrap();
        let (improved, changes) = gemini::parse(&raw);
        println!("{model} thinking={thinking:?}: first text after {:?}, finished after {:?}, {updates} updates", first.unwrap(), started.elapsed());
        println!("improved: {improved}");
        for c in &changes {
            println!("  [{}/{}] {} -> {} ({})", c.kind, c.category, c.original, c.replacement, c.reason);
        }
        assert!(!improved.is_empty() && improved != text);
        assert!(!changes.is_empty());
    }

    /// Run with: cargo test live_gemini_variants -- --ignored --nocapture
    #[test]
    #[ignore]
    fn live_gemini_variants() {
        let key = load_api_key().unwrap().expect("no API key in the keyring");
        let model = std::env::var("TYPEWELL_MODEL").unwrap_or_else(|_| config::DEFAULT_MODEL.into());
        let text = "i has went to office yesterday and me and my manager discuss about the project, it were going good";
        let started = std::time::Instant::now();
        let list = tauri::async_runtime::block_on(gemini::variants(&key, &model, Some("minimal"), text)).unwrap();
        println!("{model}: {} variants after {:?}", list.len(), started.elapsed());
        for v in &list {
            println!("  [{}] {}", v.label, v.text);
        }
        assert!(list.len() >= 2);

        let style = list[1].label.clone();
        let existing = vec![list[1].text.clone()];
        let more = tauri::async_runtime::block_on(gemini::more_variants(&key, &model, Some("minimal"), text, &style, &existing)).unwrap();
        println!("more of \"{style}\" after {:?}", started.elapsed());
        for v in &more {
            println!("  [{}] {}", v.label, v.text);
        }
        assert!(!more.is_empty() && more.iter().all(|v| v.label == style && v.text != existing[0]));
    }

    /// Lists the Gemini models this key can use for text generation.
    #[test]
    #[ignore]
    fn live_list_models() {
        let key = load_api_key().unwrap().expect("no API key in the keyring");
        let body: serde_json::Value = tauri::async_runtime::block_on(async {
            reqwest::Client::new()
                .get("https://generativelanguage.googleapis.com/v1beta/models?pageSize=200")
                .header("x-goog-api-key", key)
                .send()
                .await
                .unwrap()
                .json()
                .await
                .unwrap()
        });
        for m in body["models"].as_array().unwrap() {
            let methods = m["supportedGenerationMethods"].to_string();
            if methods.contains("generateContent") {
                println!("MODEL {} thinking={}", m["name"].as_str().unwrap_or(""), m["thinking"]);
            }
        }
    }
}
