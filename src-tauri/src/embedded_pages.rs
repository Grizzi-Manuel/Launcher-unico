use tauri::{AppHandle, Emitter, Manager, Url, Webview};

thread_local! {
    static PAGE_STATE:std::cell::RefCell<std::collections::HashMap<String,&'static str>>=std::cell::RefCell::new(std::collections::HashMap::new());
}
fn page_state(app: &AppHandle, page: &str, state: &'static str) {
    PAGE_STATE.with_borrow_mut(|pages| pages.insert(page.to_owned(), state));
    if !crate::store_popup::active(page) || crate::store_popup::is_open() {
        return;
    }
    if let Some(view) = app.get_webview(&format!("store-{page}")) {
        if state == "ready" {
            let _ = view.show();
        } else {
            let _ = view.hide();
        }
    }
    let _ = app.emit_to(
        tauri::EventTarget::webview("main"),
        &format!("store-state-{page}"),
        state,
    );
}
pub(crate) fn restore(app: &AppHandle, page: &str) {
    let state = PAGE_STATE.with_borrow(|pages| pages.get(page).copied().unwrap_or("loading"));
    page_state(app, page, state);
}

const EMBEDDED_PAGES: &[(&str, &str)] = &[
    ("steam", "https://store.steampowered.com/?l=italian"),
    (
        "steam-library",
        "https://steamcommunity.com/my/games/?tab=all&l=italian",
    ),
    ("epic", "https://store.epicgames.com/it/"),
    ("gog", "https://www.gog.com/it/"),
    ("gog-library", "https://www.gog.com/account"),
    ("xbox", "https://www.xbox.com/it-IT/microsoft-store"),
    ("ea", "https://www.ea.com/it-it/games"),
    ("ubisoft", "https://store.ubisoft.com/it/"),
    (
        "rockstar",
        "https://store.rockstargames.com/it/view-all-games",
    ),
    ("discord", "https://discord.com/app"),
    ("spotify", "https://open.spotify.com/"),
];

pub(crate) const CLIENT_REQUIRED: &str =
    "Questa azione richiede un’app esterna. Nexus l’ha bloccata.";

pub(crate) fn notice(app: &AppHandle, page: &str, message: &str) {
    let _ = app.emit_to(
        tauri::EventTarget::webview("main"),
        &format!("embedded-notice-{page}"),
        message,
    );
}

fn check_main(webview: &Webview) -> Result<(), String> {
    if webview.label() == "main" {
        Ok(())
    } else {
        Err("Comando riservato alla schermata di Nexus.".into())
    }
}

pub(crate) fn web_url(url: &Url) -> bool {
    url.scheme() == "https" && url.host_str().is_some_and(|host| host != "tauri.localhost")
}

/// Nasconde i negozi aperti (la pagina resta in memoria, con l'accesso fatto)
#[tauri::command]
pub async fn hide_embedded_page(
    webview: Webview,
    app: AppHandle,
    page: String,
) -> Result<(), String> {
    check_main(&webview)?;
    if !EMBEDDED_PAGES.iter().any(|(id, _)| *id == page.as_str()) {
        return Err("Pagina sconosciuta.".into());
    }
    if let Some(view) = app.get_webview(&format!("store-{page}")) {
        view.with_webview(move |_| {
            if crate::store_popup::active(&page) {
                crate::store_popup::select("");
            }
        })
        .map_err(|e| e.to_string())?;
        view.hide().map_err(|error| error.to_string())?;
    }
    Ok(())
}

#[tauri::command]
pub async fn reload_embedded_page(
    webview: Webview,
    app: AppHandle,
    page: String,
) -> Result<(), String> {
    check_main(&webview)?;
    if !EMBEDDED_PAGES.iter().any(|(id, _)| *id == page.as_str()) {
        return Err("App sconosciuta.".into());
    }
    let view = app
        .get_webview(&format!("store-{page}"))
        .ok_or("Apri l'app prima di ricaricarla.")?;
    view.reload().map_err(|error| error.to_string())
}

/// Mostra il negozio ufficiale dentro la finestra di Nexus, nel riquadro indicato
#[tauri::command]
pub async fn show_embedded_page(
    webview: Webview,
    app: AppHandle,
    page: String,
    x: f64,
    y: f64,
    width: f64,
    height: f64,
    reveal: bool,
) -> Result<(), String> {
    use tauri::webview::DownloadEvent;
    use tauri::{LogicalPosition, LogicalSize, Rect, WebviewBuilder, WebviewUrl};
    check_main(&webview)?;
    let (_, url) = EMBEDDED_PAGES
        .iter()
        .find(|(id, _)| *id == page.as_str())
        .ok_or("Pagina sconosciuta.")?;
    if ![x, y, width, height].iter().all(|n| n.is_finite()) || width <= 0.0 || height <= 0.0 {
        return Err("Dimensioni del riquadro non valide.".into());
    }
    let label = format!("store-{page}");
    let (pos, size) = (LogicalPosition::new(x, y), LogicalSize::new(width, height));
    if let Some(w) = app.get_webview(&label) {
        w.set_bounds(Rect {
            position: pos.into(),
            size: size.into(),
        })
        .map_err(|e| e.to_string())?;
        if reveal {
            let key = page.clone();
            let handle = app.clone();
            w.with_webview(move |_| {
                crate::store_popup::select(&key);
                restore(&handle, &key);
            })
            .map_err(|e| e.to_string())?;
        }
        return Ok(());
    }
    let url: Url = url
        .parse()
        .map_err(|_| "Indirizzo non valido.".to_string())?;
    let window = app
        .get_window("main")
        .ok_or("Finestra principale non trovata.")?;
    let navigation_app = app.clone();
    let navigation_page = page.clone();
    let download_app = app.clone();
    let download_page = page.clone();
    let profile = crate::storage::data_file_path().with_file_name("StoreWebView2");
    std::fs::create_dir_all(&profile).map_err(|e| e.to_string())?;
    let view = window
        .add_child(
            WebviewBuilder::new(label, WebviewUrl::External("about:blank".parse().unwrap()))
                .data_directory(profile)
                .background_color(tauri::window::Color(13,20,33,255))
                .on_navigation(move |url| {
                    if web_url(url) || url.as_str() == "about:blank" {
                        return true;
                    }
                    notice(&navigation_app, &navigation_page, CLIENT_REQUIRED);
                    false
                })
                .on_download(move |_, event| match event {
                    DownloadEvent::Requested { url, destination } => {
                        if let Some(path) = gog_destination(&download_page, &url, destination) {
                            crate::queues::offline(path.file_name().unwrap_or_default().to_string_lossy().into_owned(),true);
                            *destination = path;
                            notice(&download_app, &download_page, "Download dell’installer GOG avviato. L’installazione non parte automaticamente.");
                            true
                        } else {
                            notice(&download_app, &download_page, "Download bloccato. Gli installer offline GOG si scaricano dalla sezione Libreria GOG; un file già presente non viene sostituito.");
                            false
                        }
                    }
                    DownloadEvent::Finished { path, success, .. } => {
                        if download_page=="gog-library"{if let Some(name)=path.as_deref().and_then(std::path::Path::file_name){crate::queues::offline(name.to_string_lossy().into_owned(),false);}}
                        if success && download_page == "gog-library" {
                            if let Some(name) = path.as_deref().and_then(std::path::Path::file_name) {
                                notice(&download_app, &download_page, &format!("{} salvato in Download / Nexus GOG.", name.to_string_lossy()));
                            }
                        }
                        true
                    }
                    _ => false,
                }),
            pos,
            size,
        )
        .map_err(|e| e.to_string())?;
    #[cfg(windows)]
    view.hide().map_err(|e| e.to_string())?;
    if let Err(error) = configure_windows(&view, &app, &page, url).await {
        let _ = view.close();
        return Err(error);
    }
    #[cfg(not(windows))]
    {
        let _ = view.close();
        return Err(
            "I riquadri protetti dei launcher sono disponibili in Nexus per Windows.".into(),
        );
    }
    #[cfg(windows)]
    if let Some(main) = app.get_webview("main") {
        let _ = main.set_focus(); // il controller resta a Nexus
    }
    Ok(())
}

fn gog_destination(
    page: &str,
    url: &Url,
    proposed: &std::path::Path,
) -> Option<std::path::PathBuf> {
    if page != "gog-library"
        || !web_url(url)
        || !url.host_str().is_some_and(|host| {
            host == "gog.com" || host.ends_with(".gog.com") || host.ends_with(".gogcdn.net")
        })
    {
        return None;
    }
    let ext = proposed.extension()?.to_str()?.to_ascii_lowercase();
    if !matches!(ext.as_str(), "exe" | "bin") {
        return None;
    }
    let directory = dirs::download_dir()?.join("Nexus GOG");
    std::fs::create_dir_all(&directory).ok()?;
    let target = directory.join(proposed.file_name()?);
    (!target.try_exists().ok()?).then_some(target)
}

#[cfg(windows)]
async fn configure_windows(
    view: &Webview,
    app: &AppHandle,
    page: &str,
    url: Url,
) -> Result<(), String> {
    use webview2_com::Microsoft::Web::WebView2::Win32::*;
    use webview2_com::NavigationCompletedEventHandler;
    use windows_core::{Interface, HSTRING};
    let (send, receive) = std::sync::mpsc::channel();
    let app = app.clone();
    let page = page.to_owned();
    view.with_webview(move |platform| {
        let result = (|| unsafe {
            let core = platform.controller().CoreWebView2()?;
            crate::store_popup::select(&page);
            crate::store_popup::secure(&core,app.clone(),page.clone())?;
            crate::store_popup::install(&core,platform.environment(),app.clone(),page.clone())?;
            let (start_app,start_page)=(app.clone(),page.clone());
            core.add_NavigationStarting(&webview2_com::NavigationStartingEventHandler::create(Box::new(move|_,args|{
                if let Some(args)=args{
                    let mut uri=windows_core::PWSTR::null();args.Uri(&mut uri)?;
                    let addr=webview2_com::take_pwstr(uri);
                    if addr.starts_with("https://"){page_state(&start_app,&start_page,"loading");}
                }
                Ok(())
            })),&mut 0)?;
            core.add_NavigationCompleted(
                &NavigationCompletedEventHandler::create(Box::new(move |sender, args| {

                    if let Some(core)=sender{let mut uri=windows_core::PWSTR::null();core.Source(&mut uri)?; if webview2_com::take_pwstr(uri)=="about:blank"{return Ok(())}}
                    if let Some(args) = args {
                        let mut status = COREWEBVIEW2_WEB_ERROR_STATUS_UNKNOWN;
                        let mut success = false.into();
                        args.IsSuccess(&mut success)?;
                        args.WebErrorStatus(&mut status)?;
                        let mut http = 0;
                        if let Ok(args) = args.cast::<ICoreWebView2NavigationCompletedEventArgs2>() {
                            let _ = args.HttpStatusCode(&mut http);
                        }
                        if (!success.as_bool() && status != COREWEBVIEW2_WEB_ERROR_STATUS_OPERATION_CANCELED) || http >= 400 {
                            page_state(&app,&page,"failed");
                            notice(&app, &page, "Il servizio non ha caricato questa pagina nel riquadro. Se l’accesso o l’acquisto è bloccato dalla piattaforma, non verrà aperta un’altra applicazione.");
                        }else{
                            page_state(&app,&page,"ready");
                        }
                    }
                    Ok(())
                })), &mut 0,
            )?;
            core.Navigate(&HSTRING::from(url.as_str()))
        })().map_err(|error| error.to_string());
        let _ = send.send(result);
    }).map_err(|error| error.to_string())?;
    crate::run_blocking(move || {
        receive
            .recv_timeout(std::time::Duration::from_secs(8))
            .map_err(|error| format!("Impossibile inizializzare il riquadro: {error}"))?
    })
    .await
}
