mod store_popup;
mod queues;
mod console;
mod embedded_pages;
mod game_info;
mod models;
mod native_launchers;
mod padmouse;
mod playtime;
mod rss;
mod scanners;
mod steam_downloads;
mod steam_store;
mod storage;
mod system;
mod watchdog;

use base64::engine::general_purpose::STANDARD as BASE64;
use base64::Engine;
use models::{AppData, ArtworkOverride, Game, NewsItem, RssFeedConfig, ScanResult, SystemStatus};
use std::fs;
use std::path::Path;
use std::sync::Mutex;
use tauri::Manager;

static APP_DATA_IO: Mutex<()> = Mutex::new(());
static EXITING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

async fn run_blocking<T: Send + 'static>(
    work: impl FnOnce() -> Result<T, String> + Send + 'static,
) -> Result<T, String> {
    tauri::async_runtime::spawn_blocking(work)
        .await
        .map_err(|error| error.to_string())?
}

#[tauri::command]
async fn load_app_data() -> Result<AppData, String> {
    run_blocking(|| {
        let _guard = APP_DATA_IO.lock().map_err(|error| error.to_string())?;
        Ok(storage::load_data())
    }).await
}

#[tauri::command]
async fn save_app_data(data: AppData) -> Result<(), String> {
    run_blocking(move || {
        let _guard = APP_DATA_IO.lock().map_err(|error| error.to_string())?;
        storage::save_data(&data)
    }).await
}

#[tauri::command]
async fn scan_all_games() -> Result<ScanResult, String> {
    run_blocking(|| Ok(scanners::scan_all())).await
}

#[tauri::command]
async fn resolve_artwork(title: String, platform: String, external_id: Option<String>) -> Result<Option<ArtworkOverride>, String> {
    steam_store::resolve_game_artwork(&title, &platform, external_id.as_deref()).await
}

#[tauri::command]
async fn read_local_image_data_url(path: String) -> Result<String, String> {
    run_blocking(move || encode_local_image(Path::new(&path))).await
}

fn encode_local_image(p: &Path) -> Result<String, String> {
    use std::io::Read;
    const LIMIT: u64 = 8 * 1024 * 1024;
    if !p.is_file() {
        return Err("Immagine locale non trovata.".to_string());
    }
    let meta = fs::metadata(p).map_err(|e| e.to_string())?;
    if meta.len() > LIMIT {
        return Err("Immagine troppo grande (>8 MB).".to_string());
    }
    let mut bytes = Vec::new();
    fs::File::open(p)
        .map_err(|e| e.to_string())?
        .take(LIMIT + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| e.to_string())?;
    if bytes.len() as u64 > LIMIT {
        return Err("Immagine troppo grande (>8 MB).".to_string());
    }
    let ext = p.extension().and_then(|e| e.to_str()).unwrap_or("jpg").to_lowercase();
    let mime = match ext.as_str() {
        "png" => "image/png",
        "webp" => "image/webp",
        "bmp" => "image/bmp",
        "gif" => "image/gif",
        _ => "image/jpeg",
    };
    Ok(format!("data:{mime};base64,{}", BASE64.encode(bytes)))
}

#[tauri::command]
async fn launch_game(
    game: Game,
    profile_id: String,
    token:u64,
) -> Result<(), String> {
    if matches!(game.platform.as_str(), "steam" | "epic" | "xbox" | "ea" | "ubisoft" | "rockstar" | "gog") {
        return launch_local_launcher_game(game.id, profile_id,token).await;
    }
    if game.launch_target.contains("://") {
        return Err("Questo collegamento avvierebbe un’app esterna e non è disponibile in Nexus.".into());
    }
    run_blocking(move || {
        native_launchers::game_transition(game.clone(),token)?;
        if let Err(e)=system::launch_game(&game.launch_target, &game.platform, game.install_dir.as_deref(), game.launch_args.as_deref()){
            let _=native_launchers::cancel_launch(token);
            return Err(e);
        }
        playtime::track(game, profile_id);
        Ok(())
    }).await
}

#[tauri::command]
async fn launch_local_launcher_game(id: String, profile_id: String,token:u64) -> Result<(), String> {
    run_blocking(move || {
        let game = scanners::local_launcher_game(&id)
            .ok_or("Avvio diretto non disponibile per questo gioco.")?;
        native_launchers::game_transition(game.clone(),token)?;
        if let Err(e)=system::launch_game(&game.launch_target, &game.platform, game.install_dir.as_deref(), game.launch_args.as_deref()){
            let _=native_launchers::cancel_launch(token);
            return Err(e);
        }
        playtime::track(game, profile_id);
        Ok(())
    }).await
}

#[tauri::command]
async fn get_install_size(game: Game) -> Result<Option<game_info::InstallSize>, String> {
    run_blocking(move || Ok(game_info::install_size(&game))).await
}

#[tauri::command]
async fn get_recorded_playtime(profile_id: String) -> Result<std::collections::HashMap<String, u64>, String> {
    run_blocking(move || Ok(playtime::for_profile(&profile_id))).await
}

#[tauri::command]
async fn get_steam_playtime() -> Result<std::collections::HashMap<String, u64>, String> {
    run_blocking(|| Ok(scanners::steam_playtime())).await
}

#[tauri::command]
async fn get_steam_downloads(webview: tauri::Webview) -> Result<steam_downloads::SteamDownloads, String> {
    if webview.label() != "main" {
        return Err("Funzione disponibile nella schermata Steam di Nexus.".into());
    }
    run_blocking(steam_downloads::snapshot).await
}

#[tauri::command]
async fn open_url(url: String) -> Result<(), String> {
    if !url.starts_with("https://") && !url.starts_with("http://") {
        return Err("Questo protocollo avvierebbe un’app esterna e non è disponibile in Nexus.".into());
    }
    run_blocking(move || system::open_url(&url)).await
}

#[tauri::command]
async fn open_folder(path: String) -> Result<(), String> {
    run_blocking(move || system::open_folder(&path)).await
}

#[tauri::command]
async fn pick_executable_file() -> Result<Option<String>, String> {
    run_blocking(|| system::pick_file(
        "Seleziona un gioco o collegamento",
        "Eseguibili e collegamenti (*.exe;*.lnk;*.bat)|*.exe;*.lnk;*.bat|Tutti i file (*.*)|*.*",
    )).await
}

#[tauri::command]
async fn pick_image_file() -> Result<Option<String>, String> {
    run_blocking(|| system::pick_file(
        "Seleziona un'immagine di copertina",
        "Immagini (*.jpg;*.jpeg;*.png;*.webp)|*.jpg;*.jpeg;*.png;*.webp",
    )).await
}

#[tauri::command]
async fn fetch_news_feeds(feeds: Vec<RssFeedConfig>) -> Result<Vec<NewsItem>, String> {
    rss::fetch_all_feeds(feeds).await
}

#[tauri::command]
async fn get_system_status() -> Result<SystemStatus, String> {
    run_blocking(|| Ok(system::get_status())).await
}

#[tauri::command]
async fn set_autostart(enabled: bool) -> Result<(), String> {
    run_blocking(move || system::set_autostart(enabled)).await
}

#[tauri::command]
async fn set_shell_mode(enable_nexus: bool) -> Result<(), String> {
    run_blocking(move || system::set_shell_mode(enable_nexus)).await
}

#[tauri::command]
fn launch_windows_desktop() -> Result<(), String> {
    system::launch_desktop()
}

#[tauri::command]
fn system_power_action(action: String) -> Result<(), String> {
    system::power_action(&action)
}

#[tauri::command]
fn toggle_fullscreen(app: tauri::AppHandle) -> Result<bool, String> {
    let win = app
        .get_window("main")
        .ok_or_else(|| "Finestra principale non trovata.".to_string())?;
    let is_fs = win.is_fullscreen().unwrap_or(false);
    win.set_fullscreen(!is_fs).map_err(|e| e.to_string())?;
    Ok(!is_fs)
}

#[tauri::command]
fn minimize_window(app: tauri::AppHandle) -> Result<(), String> {
    let win = app
        .get_window("main")
        .ok_or_else(|| "Finestra principale non trovata.".to_string())?;
    win.minimize().map_err(|e| e.to_string())
}

#[tauri::command]
async fn exit_app(
    app: tauri::AppHandle,
    close_launchers: Option<bool>,
    only_nexus_started: Option<bool>,
    force_close: Option<bool>,
) {
    use std::sync::atomic::Ordering;
    if EXITING.swap(true, Ordering::AcqRel) {
        return;
    }
    if close_launchers.unwrap_or(false) {
        let _ = native_launchers::close_launchers_on_exit(
            only_nexus_started.unwrap_or(true),
            force_close.unwrap_or(false),
        )
        .await;
    }
    app.exit(0);
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    if watchdog::enter_if_guard(){return;}
    watchdog::spawn_guard();
    let commands: fn(tauri::ipc::Invoke<tauri::Wry>) -> bool = tauri::generate_handler![
            load_app_data,
            save_app_data,
            scan_all_games,
            resolve_artwork,
            read_local_image_data_url,
            launch_game,
            launch_local_launcher_game,
            get_install_size,
            get_recorded_playtime,
            get_steam_playtime,
            get_steam_downloads,
            queues::download_queue,
            console::quick_status,
            console::quick_audio,
            console::quick_network,
            native_launchers::game_action,
            native_launchers::native_panel,
            native_launchers::native_resize,
            native_launchers::native_hide,
            native_launchers::native_close,
            native_launchers::check_exit_activity,
            native_launchers::native_background,
            native_launchers::cancel_launch,
            watchdog::console_heartbeat,
            watchdog::configure_combo,
            watchdog::guard_ready,
            open_url,
            open_folder,
            pick_executable_file,
            pick_image_file,
            fetch_news_feeds,
            get_system_status,
            set_autostart,
            set_shell_mode,
            launch_windows_desktop,
            system_power_action,
            toggle_fullscreen,
            minimize_window,
            exit_app,
            store_popup::store_dialog,
            embedded_pages::show_embedded_page,
            embedded_pages::reload_embedded_page,
            embedded_pages::hide_embedded_page
    ];
    tauri::Builder::default()
        .on_window_event(|window, event| {
            if window.label() == "main" {
                if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                    if !EXITING.load(std::sync::atomic::Ordering::Acquire) {
                        use tauri::Emitter;
                        api.prevent_close();
                        let _ = window.emit("exit-requested", ());
                    }
                }
            }
        })
        .setup(|app| {
            let main=app.get_window("main").ok_or("Finestra Nexus non trovata")?;
            let hwnd=main.hwnd()?.0 as usize;
            native_launchers::start(app.handle().clone(),hwnd);
            watchdog::start_controls(app.handle().clone(),hwnd);
            padmouse::start(app.handle().clone());
            Ok(())
        })
        .invoke_handler(move |invoke: tauri::ipc::Invoke<tauri::Wry>| {
            if invoke.message.webview_ref().label() != "main" {
                invoke.resolver.reject("Comando riservato alla schermata di Nexus.");
                return true;
            }
            commands(invoke)
        })
        .build(tauri::generate_context!())
        .expect("errore avvio Nexus Launcher")
        .run(|_,event| {
            if matches!(event, tauri::RunEvent::ExitRequested{..}) {
                native_launchers::shutdown();
                watchdog::stop();
            }
        });
}
