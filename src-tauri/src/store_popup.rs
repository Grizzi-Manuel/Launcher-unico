//! All WebView2 objects stay on the hosting STA. No auxiliary desktop window.
use crate::embedded_pages::{notice, web_url, CLIENT_REQUIRED};
use std::cell::RefCell;
use std::sync::atomic::{AtomicBool, Ordering};
use tauri::{AppHandle, Emitter, Manager, Url};
use webview2_com::{Microsoft::Web::WebView2::Win32::*, *};
use windows::Win32::Foundation::{HWND, RECT};
use windows_core::{Interface, PWSTR};

static OPEN: AtomicBool = AtomicBool::new(false);
pub fn is_open() -> bool {
    OPEN.load(Ordering::Acquire)
}
#[derive(Default)]
struct State {
    page: String,
    seq: u64,
    popup: Option<ICoreWebView2Controller>,
    pending: bool,
    ready: bool,
    bounds: Option<RECT>,
}
thread_local! {static UI:RefCell<State>=RefCell::new(State::default());}
fn emit(app: &AppHandle, page: &str, status: &str) {
    let _ = app.emit_to(
        tauri::EventTarget::webview("main"),
        &format!("store-state-{page}"),
        status,
    );
}
pub fn active(page: &str) -> bool {
    UI.with_borrow(|s| s.page == page)
}
pub fn select(page: &str) {
    if active(page) {
        return;
    }
    let old = UI.with_borrow_mut(|s| {
        let old = s.popup.take();
        *s = State {
            page: page.into(),
            seq: s.seq.wrapping_add(1),
            ..Default::default()
        };
        old
    });
    OPEN.store(false, Ordering::Release);
    if let Some(ctrl) = old {
        unsafe {
            let _ = ctrl.Close();
        }
    }
}
fn close(app: &AppHandle, page: &str) {
    if !active(page) {
        return;
    }
    let popup = UI.with_borrow_mut(|s| {
        s.seq = s.seq.wrapping_add(1);
        s.pending = false;
        s.ready = false;
        s.bounds = None;
        s.popup.take()
    });
    OPEN.store(false, Ordering::Release);
    if let Some(ctrl) = popup {
        unsafe {
            let _ = ctrl.Close();
        }
    }
    crate::embedded_pages::restore(app, page);
    emit(app, page, "closed");
    if let Some(v) = app.get_webview("main") {
        let _ = v.set_focus();
    }
}
fn reveal() -> windows_core::Result<()> {
    let (ctrl, bounds, ready) = UI.with_borrow(|s| (s.popup.clone(), s.bounds, s.ready));
    if let (Some(ctrl), Some(bounds)) = (ctrl, bounds) {
        unsafe {
            ctrl.SetBounds(bounds)?;
            ctrl.SetIsVisible(ready)?;
        }
    }
    Ok(())
}
pub fn back(app: &AppHandle) {
    let handle = app.clone();
    let _ = app.run_on_main_thread(move || {
        let page = UI.with_borrow(|s| s.page.clone());
        if is_open() {
            act(&handle, &page, "back", None);
        }
    });
}
fn act(app: &AppHandle, page: &str, action: &str, rect: Option<RECT>) {
    if !active(page) {
        return;
    }
    if let Some(r) = rect {
        UI.with_borrow_mut(|s| s.bounds = Some(r));
        let _ = reveal();
        return;
    }
    if action == "back" {
        let ctrl = UI.with_borrow(|s| s.popup.clone());
        if let Some(ctrl) = ctrl {
            unsafe {
                if let Ok(core) = ctrl.CoreWebView2() {
                    let mut can = false.into();
                    if core.CanGoBack(&mut can).is_ok() && can.as_bool() && core.GoBack().is_ok() {
                        return;
                    }
                }
            }
        }
    }
    if is_open() {
        close(app, page)
    }
}
#[tauri::command]
pub async fn store_dialog(
    app: AppHandle,
    page: String,
    action: String,
    bounds: Option<[i32; 4]>,
) -> std::result::Result<(), String> {
    let rect = match (action.as_str(), bounds) {
        ("place", Some([left, top, w, h]))
            if left >= 0
                && top >= 0
                && w > 0
                && h > 0
                && [left, top, w, h].iter().all(|n| *n < 32768) =>
        {
            Some(RECT {
                left,
                top,
                right: left + w,
                bottom: top + h,
            })
        }
        ("close" | "back", None) => None,
        _ => return Err("Comando finestra non valido.".into()),
    };
    let a = app.clone();
    app.run_on_main_thread(move || act(&a, &page, &action, rect))
        .map_err(|e| e.to_string())
}
fn allowed(uri: &str) -> bool {
    uri == "about:blank" || Url::parse(uri).is_ok_and(|url| web_url(&url))
}
pub unsafe fn secure(
    core: &ICoreWebView2,
    app: AppHandle,
    page: String,
) -> windows_core::Result<()> {
    let settings = core.Settings()?;
    settings.SetAreDefaultContextMenusEnabled(false)?;
    settings.SetAreDefaultScriptDialogsEnabled(false)?;
    settings.SetIsBuiltInErrorPageEnabled(false)?;
    core.cast::<ICoreWebView2_18>()?
        .add_LaunchingExternalUriScheme(
            &LaunchingExternalUriSchemeEventHandler::create(Box::new(move |_, args| {
                if let Some(args) = args {
                    args.SetCancel(true)?;
                    notice(&app, &page, CLIENT_REQUIRED);
                }
                Ok(())
            })),
            &mut 0,
        )?;
    Ok(())
}
unsafe fn child(
    controller: &ICoreWebView2Controller,
    app: &AppHandle,
    page: &str,
    seq: u64,
) -> windows_core::Result<ICoreWebView2> {
    controller.SetIsVisible(false)?;
    let core = controller.CoreWebView2()?;
    secure(&core, app.clone(), page.into())?;
    controller
        .cast::<ICoreWebView2Controller2>()?
        .SetDefaultBackgroundColor(COREWEBVIEW2_COLOR {
            A: 255,
            R: 13,
            G: 20,
            B: 33,
        })?;
    let (a, p) = (app.clone(), page.to_owned());
    core.add_NavigationStarting(
        &NavigationStartingEventHandler::create(Box::new(move |_, args| {
            if let Some(args) = args {
                let mut uri = PWSTR::null();
                args.Uri(&mut uri)?;
                let uri = take_pwstr(uri);
                if !allowed(&uri) {
                    args.SetCancel(true)?;
                    notice(&a, &p, CLIENT_REQUIRED);
                } else if UI.with_borrow(|s| s.seq == seq) {
                    let host = Url::parse(&uri)
                        .ok()
                        .and_then(|u| u.host_str().map(str::to_owned))
                        .unwrap_or_default();
                    emit(&a, &p, &format!("host:{host}"));
                }
            }
            Ok(())
        })),
        &mut 0,
    )?;
    let (a, p) = (app.clone(), page.to_owned());
    core.add_NavigationCompleted(
        &NavigationCompletedEventHandler::create(Box::new(move |_, args| {
            if !UI.with_borrow(|s| s.seq == seq) {
                return Ok(());
            }
            if let Some(args) = args {
                let mut ok = false.into();
                args.IsSuccess(&mut ok)?;
                let mut code = 0;
                if let Ok(args) = args.cast::<ICoreWebView2NavigationCompletedEventArgs2>() {
                    let _ = args.HttpStatusCode(&mut code);
                }
                let mut status = COREWEBVIEW2_WEB_ERROR_STATUS_UNKNOWN;
                args.WebErrorStatus(&mut status)?;
                if status == COREWEBVIEW2_WEB_ERROR_STATUS_OPERATION_CANCELED {
                    return Ok(());
                }
                let ready = ok.as_bool() && code < 400;
                UI.with_borrow_mut(|s| s.ready = ready);
                reveal()?;
                emit(
                    &a,
                    &p,
                    if ready {
                        "dialog-ready"
                    } else {
                        "dialog-error"
                    },
                );
            }
            Ok(())
        })),
        &mut 0,
    )?;
    let (a, p) = (app.clone(), page.to_owned());
    core.add_NewWindowRequested(&NewWindowRequestedEventHandler::create(Box::new(move|_,args|{
        if let Some(args)=args{args.SetHandled(true)?;notice(&a,&p,"Il servizio richiede un’altra finestra. Chiudi la modale e riprova dal negozio.");}
        Ok(())
    })),&mut 0)?;
    core.cast::<ICoreWebView2_4>()?.add_DownloadStarting(
        &DownloadStartingEventHandler::create(Box::new(|_, args| {
            if let Some(args) = args {
                args.SetCancel(true)?;
                args.SetHandled(true)?;
            }
            Ok(())
        })),
        &mut 0,
    )?;
    let (a, p) = (app.clone(), page.to_owned());
    core.add_WindowCloseRequested(
        &WindowCloseRequestedEventHandler::create(Box::new(move |_, _| {
            if UI.with_borrow(|s| s.seq == seq) {
                close(&a, &p)
            }
            Ok(())
        })),
        &mut 0,
    )?;
    Ok(core)
}
pub unsafe fn install(
    core: &ICoreWebView2,
    env: ICoreWebView2Environment,
    app: AppHandle,
    page: String,
) -> windows_core::Result<()> {
    let raw = app
        .get_window("main")
        .and_then(|w| w.hwnd().ok())
        .ok_or_else(|| windows_core::Error::from(windows::Win32::Foundation::E_POINTER))?
        .0;
    core.add_NewWindowRequested(
        &NewWindowRequestedEventHandler::create(Box::new(move |_, args| {
            let Some(args) = args else { return Ok(()) };
            args.SetHandled(true)?;
            let mut uri = PWSTR::null();
            args.Uri(&mut uri)?;
            let url = take_pwstr(uri);
            if !active(&page) {
                return Ok(());
            }
            if !allowed(&url) {
                notice(&app, &page, CLIENT_REQUIRED);
                return Ok(());
            }
            if is_open() {
                notice(&app, &page, "Completa o chiudi la finestra già aperta.");
                return Ok(());
            }
            let def = args.GetDeferral()?;
            let seq = UI.with_borrow_mut(|s| {
                s.seq = s.seq.wrapping_add(1);
                s.pending = true;
                s.seq
            });
            OPEN.store(true, Ordering::Release);
            if let Some(parent) = app.get_webview(&format!("store-{page}")) {
                let _ = parent.hide();
            }
            emit(&app, &page, "dialog");
            let (a, p, done) = (app.clone(), page.clone(), def.clone());
            let handler = CreateCoreWebView2ControllerCompletedHandler::create(Box::new(
                move |status, ctrl| {
                    let valid = UI.with_borrow(|s| s.seq == seq && s.pending);
                    let result = (|| -> windows_core::Result<()> {
                        status?;
                        let ctrl = ctrl.as_ref().ok_or_else(|| {
                            windows_core::Error::from(windows::Win32::Foundation::E_POINTER)
                        })?;
                        if !valid {
                            return Ok(());
                        }
                        let popup = child(ctrl, &a, &p, seq)?;
                        args.SetNewWindow(&popup)?;
                        UI.with_borrow_mut(|s| {
                            s.pending = false;
                            s.popup = Some(ctrl.clone());
                        });
                        Ok(())
                    })();
                    let _ = done.Complete();
                    if result.is_err() || !valid {
                        if let Some(ctrl) = ctrl {
                            let _ = ctrl.Close();
                        }
                        if valid {
                            close(&a, &p);
                            notice(&a, &p, "Impossibile aprire questa finestra nel negozio.");
                        }
                    }
                    Ok(())
                },
            ));
            if env
                .CreateCoreWebView2Controller(HWND(raw), &handler)
                .is_err()
            {
                let _ = def.Complete();
                close(&app, &page);
                notice(&app, &page, "Impossibile aprire la finestra interna.");
            }
            Ok(())
        })),
        &mut 0,
    )?;
    Ok(())
}
#[cfg(test)]
mod tests {
    #[test]
    fn safe_protocols() {
        assert!(super::allowed("about:blank"));
        assert!(super::allowed(
            "https://store.rockstargames.com/it/view-all-games"
        ));
        for url in [
            "steam://install/1",
            "ms-windows-store://",
            "file:///c:/",
            "https://tauri.localhost/",
            "http://example.org",
        ] {
            assert!(!super::allowed(url))
        }
    }
}
