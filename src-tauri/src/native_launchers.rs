//! Windows console host. UI commands are serialized on a worker, never on the WebView pump.
#[path = "client_exit.rs"]
mod client_exit;
use crate::{models::Game, playtime::WindowMatcher};
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    process::Command,
    sync::{
        atomic::{AtomicU64, AtomicUsize, Ordering},
        mpsc::{self, Sender},
        OnceLock,
    },
    thread,
    time::{Duration, Instant},
};
use tauri::{AppHandle, Emitter};
use windows_sys::Win32::{
    Foundation::*,
    System::Threading::*,
    UI::{HiDpi::GetDpiForWindow, WindowsAndMessaging::*},
};

static MAIN: AtomicUsize = AtomicUsize::new(0);
static WORK: OnceLock<Sender<Action>> = OnceLock::new();
static WAIT: AtomicU64 = AtomicU64::new(0);
static CANCELED: AtomicU64 = AtomicU64::new(0);
static SESSION: AtomicU64 = AtomicU64::new(0);
pub fn waiting() -> bool {
    WAIT.load(Ordering::Acquire) != 0
}
fn main_hwnd() -> HWND {
    MAIN.load(Ordering::Acquire) as HWND
}
pub fn console_focused() -> bool {
    unsafe {
        let fg = GetForegroundWindow();
        fg == main_hwnd() || GetAncestor(fg, GA_ROOT) == main_hwnd()
    }
}
pub fn emergency() {
    let _ = send(Action::Stop(false));
}
pub fn home() {
    let _ = send(Action::Stop(true));
}

#[derive(Clone, Copy, serde::Deserialize, Debug)]
pub struct Bounds {
    x: i32,
    y: i32,
    width: i32,
    height: i32,
}
#[derive(Clone, serde::Serialize)]
pub struct State {
    token: u64,
    phase: &'static str,
    detail: String,
    hwnd: usize,
    dpi: u32,
    pid: u32,
    child: bool,
}
struct Panel {
    id: String,
    token: u64,
    area: Bounds,
    since: Instant,
    spawned: bool,
    retried: bool,
    activated: Option<Instant>,
    confirmed: bool,
    focus_since: Option<Instant>,
    controlled: bool,
    candidate: Option<(usize, Instant)>,
    ready: bool,
}
struct Client {
    handle: usize,
    pid: u32,
    original: u32,
    extended: u32,
    child: bool,
    closed: bool,
}
enum Action {
    Open(String, u64, Bounds, bool),
    Resize(u64, Bounds),
    Hide(u64),
    Stop(bool),
    Close(String, Sender<Result<Option<client_exit::Target>, String>>),
    Game(Game, u64),
    Cancel(u64),
    Exit(Sender<()>),
    Inventory(Sender<Vec<String>>),
}
fn send(a: Action) -> Result<(), String> {
    WORK.get()
        .ok_or("Console non disponibile")?
        .send(a)
        .map_err(|_| "Gestore client non disponibile".into())
}
pub const SUPPORTED_CLIENTS: [&str; 7] = [
    "steam", "epic", "ea", "ubisoft", "rockstar", "xbox", "gog",
];
static STARTED_BY_NEXUS: std::sync::Mutex<Option<std::collections::HashSet<String>>> =
    std::sync::Mutex::new(None);
fn mark_started_by_nexus(id: &str) {
    if let Ok(mut guard) = STARTED_BY_NEXUS.lock() {
        guard
            .get_or_insert_with(std::collections::HashSet::new)
            .insert(id.to_string());
    }
}
fn unmark_started_by_nexus(id: &str) {
    if let Ok(mut guard) = STARTED_BY_NEXUS.lock() {
        if let Some(set) = guard.as_mut() {
            set.remove(id);
        }
    }
}
pub fn started_by_nexus() -> Vec<String> {
    let mut ids: Vec<String> = STARTED_BY_NEXUS
        .lock()
        .ok()
        .and_then(|g| g.as_ref().map(|s| s.iter().cloned().collect()))
        .unwrap_or_default();
    ids.sort();
    ids
}
#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ExitCheck {
    pub should_prompt: bool,
    pub active_game: Option<String>,
    pub active_downloads: Vec<String>,
    pub targets: Vec<String>,
    pub warnings: Vec<String>,
}
#[tauri::command]
pub async fn check_exit_activity(only_nexus_started: bool) -> Result<ExitCheck, String> {
    crate::run_blocking(move || Ok(client_exit::check_exit(only_nexus_started))).await
}
pub async fn close_launchers_on_exit(only_nexus_started: bool, force: bool) -> Vec<String> {
    crate::run_blocking(move || {
        shutdown();
        Ok(client_exit::close_on_exit(only_nexus_started, force))
    })
    .await
    .unwrap_or_default()
}
pub fn shutdown() {
    let (tx, rx) = mpsc::channel();
    if send(Action::Exit(tx)).is_ok() {
        let _ = rx.recv_timeout(Duration::from_secs(3));
    }
}
#[tauri::command]
pub fn native_panel(id: String, token: u64, bounds: Bounds) -> Result<(), String> {
    if !matches!(
        id.as_str(),
        "steam" | "epic" | "ea" | "ubisoft" | "rockstar" | "xbox" | "gog"
    ) || token == 0
    {
        return Err("Launcher non riconosciuto".into());
    }
    if client_exit::busy() {
        return Err("Chiusura di un client in corso.".into());
    }
    let external = matches!(id.as_str(), "xbox" | "gog");
    send(Action::Open(id, token, bounds, external))
}
#[tauri::command]
pub fn native_resize(token: u64, bounds: Bounds) -> Result<(), String> {
    send(Action::Resize(token, bounds))
}
#[tauri::command]
pub fn native_hide(token: u64) -> Result<(), String> {
    send(Action::Hide(token))
}
#[tauri::command]
pub async fn native_background() -> Result<Vec<String>, String> {
    crate::run_blocking(|| {
        let (tx, rx) = mpsc::channel();
        send(Action::Inventory(tx))?;
        rx.recv_timeout(Duration::from_secs(3))
            .map_err(|_| "Il client non risponde.".into())
    })
    .await
}
#[tauri::command]
pub async fn native_close(id: String) -> Result<String, String> {
    crate::run_blocking(move || {
        let res = client_exit::run(id.clone());
        if res.is_ok() && !client_exit::is_running(&id) {
            unmark_started_by_nexus(&id);
        }
        res
    })
    .await
}
#[tauri::command]
pub fn cancel_launch(token: u64) -> Result<(), String> {
    CANCELED.store(token, Ordering::Release);
    send(Action::Cancel(token))
}
pub fn game_transition(game: Game, token: u64) -> Result<(), String> {
    if client_exit::busy() {
        return Err("Chiusura di un client in corso.".into());
    }
    send(Action::Game(game, token))
}

fn window_pid(h: HWND) -> u32 {
    let mut p = 0;
    unsafe { GetWindowThreadProcessId(h, &mut p) };
    p
}
fn process_file(pid: u32) -> Option<String> {
    unsafe {
        let p = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if p.is_null() {
            return None;
        }
        let mut path = [0u16; 4096];
        let mut len = path.len() as u32;
        let ok = QueryFullProcessImageNameW(p, 0, path.as_mut_ptr(), &mut len);
        CloseHandle(p);
        if ok == 0 {
            return None;
        }
        Some(String::from_utf16_lossy(&path[..len as usize]).to_lowercase())
    }
}
fn windows(include_hidden: bool) -> Vec<usize> {
    unsafe extern "system" fn collect(h: HWND, l: LPARAM) -> i32 {
        let v = &mut *(l as *mut Vec<usize>);
        v.push(h as usize);
        1
    }
    let mut list = Vec::<usize>::new();
    unsafe {
        EnumWindows(Some(collect), &mut list as *mut _ as isize);
    }
    if !include_hidden {
        list.retain(|raw| unsafe { IsWindowVisible(*raw as HWND) != 0 });
    }
    list
}
fn child_pids(h: HWND) -> Vec<u32> {
    unsafe extern "system" fn visit(child: HWND, data: LPARAM) -> i32 {
        let pids = &mut *(data as *mut Vec<u32>);
        let pid = window_pid(child);
        if pid != 0 && !pids.contains(&pid) {
            pids.push(pid);
        }
        1
    }
    let mut pids = Vec::<u32>::new();
    unsafe {
        EnumChildWindows(h, Some(visit), &mut pids as *mut _ as isize);
    }
    pids
}
fn class(h: HWND) -> String {
    let mut text = [0u16; 128];
    let len = unsafe { GetClassNameW(h, text.as_mut_ptr(), 128) }.max(0);
    String::from_utf16_lossy(&text[..len as usize])
}
fn size(h: HWND) -> (i32, i32) {
    let mut r = RECT::default();
    unsafe { GetWindowRect(h, &mut r) };
    (r.right - r.left, r.bottom - r.top)
}
fn belongs(id: &str, path: &str) -> bool {
    let file = Path::new(path)
        .file_name()
        .and_then(|f| f.to_str())
        .unwrap_or_default();
    match id {
        "steam" => matches!(file, "steam.exe" | "steamwebhelper.exe"),
        "epic" => matches!(file, "epicgameslauncher.exe" | "epicwebhelper.exe"),
        "xbox" => file == "xboxpcapp.exe" && path.contains("microsoft.gamingapp"),
        "ea" => file == "eadesktop.exe",
        "ubisoft" => matches!(
            file,
            "ubisoftconnect.exe" | "upc.exe" | "ubisoftconnectwebcore.exe"
        ),
        "rockstar" => {
            matches!(file, "launcher.exe" | "socialclubhelper.exe")
                && path.contains(r"\rockstar games\")
        }
        "gog" => file == "galaxyclient.exe",
        _ => false,
    }
}
fn candidate(id: &str) -> Option<usize> {
    let mut best = None;
    let mut score = 0;
    // An app hidden by a previous Nexus session can still own its real main window.
    for raw in windows(matches!(id, "xbox" | "gog")) {
        let h = raw as HWND;
        let (w, hgt) = size(h);
        if w < 390 || hgt < 260 {
            continue;
        }
        let Some(file) = process_file(window_pid(h)) else {
            continue;
        };
        let xbox_frame = id == "xbox"
            && file.ends_with("applicationframehost.exe")
            && class(h) == "ApplicationFrameWindow"
            && child_pids(h)
                .into_iter()
                .any(|pid| process_file(pid).is_some_and(|path| belongs(id, &path)));
        if !belongs(id, &file) && !xbox_frame {
            continue;
        }
        let cls = class(h);
        if id == "xbox"
            && (cls == "Windows.UI.Core.CoreWindow"
                || unsafe { GetWindowLongW(h, GWL_STYLE) as u32 & WS_CHILD != 0 })
        {
            continue;
        }
        if id == "rockstar" && cls != "Rockstar Games Launcher" {
            continue;
        }
        if id == "gog" && (!cls.contains("QWindow") || w < 600 || hgt < 400) {
            continue;
        }
        let mut s = [0u16; 128];
        let n = unsafe { GetWindowTextW(h, s.as_mut_ptr(), 128) }.max(0) as usize;
        let title = String::from_utf16_lossy(&s[..n]).to_lowercase();
        if title.contains("updat") || title.contains("aggiornament") || title.contains("bootstrap")
        {
            continue;
        }
        if id == "steam" && (title.contains("friends") || title.contains("amici")) {
            continue;
        }
        let visible = unsafe { IsWindowVisible(h) != 0 };
        if !visible && id == "xbox" && !xbox_frame {
            continue;
        }
        let weight = w as i64 * hgt as i64
            + if visible { 100_000_000 } else { 0 }
            + if title == "steam" || title == "xbox" || title == "gog galaxy" {
                1000000
            } else {
                0
            };
        if weight > score {
            best = Some(raw);
            score = weight;
        }
    }
    best
}
fn launch_client(id: &str) -> Result<(), String> {
    let program = PathBuf::from(std::env::var_os("ProgramFiles").unwrap_or_default());
    let x86 = PathBuf::from(std::env::var_os("ProgramFiles(x86)").unwrap_or_default());
    let reg = |key: &str, val: &str| crate::scanners::find_reg_value(key, val).map(PathBuf::from);
    let list = match id {
        "steam" => vec![crate::scanners::detect_steam_root()
            .ok_or("Steam non installato.")?
            .join("steam.exe")],
        "epic" => vec![
            dirs::data_local_dir()
                .unwrap_or_default()
                .join(r"Epic Games\Launcher\EpicGamesLauncher.exe"),
            x86.join(r"Epic Games\Launcher\Portal\Binaries\Win64\EpicGamesLauncher.exe"),
            program.join(r"Epic Games\Launcher\Portal\Binaries\Win64\EpicGamesLauncher.exe"),
        ],
        "ea" => vec![program.join(r"Electronic Arts\EA Desktop\EA Desktop\EADesktop.exe")],
        "rockstar" => vec![reg(
            r"HKLM\SOFTWARE\WOW6432Node\Rockstar Games\Launcher",
            "InstallFolder",
        )
        .unwrap_or_else(|| program.join(r"Rockstar Games\Launcher"))
        .join("Launcher.exe")],
        "ubisoft" => vec![
            reg(r"HKLM\SOFTWARE\WOW6432Node\Ubisoft\Launcher", "InstallDir")
                .unwrap_or_else(|| x86.join(r"Ubisoft\Ubisoft Game Launcher"))
                .join("UbisoftConnect.exe"),
        ],
        "gog" => vec![
            x86.join(r"GOG Galaxy\GalaxyClient.exe"),
            program.join(r"GOG Galaxy\GalaxyClient.exe"),
        ],
        "xbox" => {
            let already = client_exit::is_running("xbox");
            let res = crate::system::open_registered(
                r"shell:AppsFolder\Microsoft.GamingApp_8wekyb3d8bbwe!Microsoft.Xbox.App",
            );
            if res.is_ok() && !already {
                mark_started_by_nexus("xbox");
            }
            return res;
        }
        _ => return Err("Launcher sconosciuto.".into()),
    };
    let path = list
        .into_iter()
        .find(|p| p.is_absolute() && p.is_file())
        .ok_or("Installazione del client non trovata. Controlla il percorso.")?;
    let already = client_exit::is_running(id);
    let mut c = Command::new(&path);
    c.current_dir(path.parent().unwrap());
    // Test instrumentation on the Nexus WebView must never propagate to other apps.
    c.env_remove("WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS")
        .env_remove("WEBVIEW2_USER_DATA_FOLDER");
    if id == "steam" {
        c.arg("steam://open/games");
    }
    c.spawn()
        .map(|_| {
            if !already {
                mark_started_by_nexus(id);
            }
        })
        .map_err(|e| format!("Avvio non riuscito. {e}"))
}
fn top(active: bool) {
    unsafe {
        // Releasing an already cleared TOPMOST flag can reorder Nexus in front of the client.
        static REQUESTED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
        let releasing = REQUESTED.swap(active, Ordering::AcqRel);
        if !active
            && !releasing
            && GetWindowLongW(main_hwnd(), GWL_EXSTYLE) as u32 & WS_EX_TOPMOST == 0
        {
            return;
        }
        SetWindowPos(
            main_hwnd(),
            if active { HWND_TOPMOST } else { HWND_NOTOPMOST },
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_ASYNCWINDOWPOS,
        );
    }
}
fn in_front(c: &Client) -> bool {
    unsafe {
        let h = c.handle as HWND;
        let fg = GetForegroundWindow();
        let mut cloaked = 0u32;
        use windows::Win32::{Foundation::HWND as WinHwnd, Graphics::Dwm::*};
        let _ = DwmGetWindowAttribute(
            WinHwnd(h),
            DWMWA_CLOAKED,
            (&mut cloaked as *mut u32).cast(),
            4,
        );
        c.valid()
            && GetWindowLongW(h, GWL_STYLE) as u32 & WS_CHILD == 0
            && cloaked == 0
            && IsWindowVisible(h) != 0
            && IsIconic(h) == 0
            && (fg == h || GetAncestor(fg, GA_ROOT) == h)
    }
}
fn activate(c: &Client) {
    unsafe {
        if !c.valid() {
            return;
        }
        let h = c.handle as HWND;
        top(false);
        if GetWindowLongW(main_hwnd(), GWL_EXSTYLE) as u32 & WS_EX_TOPMOST != 0 {
            return;
        }
        if console_focused() {
            AllowSetForegroundWindow(c.pid);
        }
        SetForegroundWindow(h);
    }
}
fn focus_home() {
    unsafe {
        if IsIconic(main_hwnd()) != 0 {
            ShowWindowAsync(main_hwnd(), SW_RESTORE);
        }
        SetForegroundWindow(main_hwnd());
    }
}

impl Client {
    fn valid(&self) -> bool {
        self.pid != 0 && window_pid(self.handle as HWND) == self.pid
    }
    fn embedded(&self) -> bool {
        unsafe {
            self.valid()
                && GetParent(self.handle as HWND) == main_hwnd()
                && GetWindowLongW(self.handle as HWND, GWL_STYLE) as u32 & WS_CHILD != 0
        }
    }
    fn attach(raw: usize, controlled: bool) -> Result<Self, String> {
        let h = raw as HWND;
        let pid = window_pid(h);
        if pid == 0 || pid == std::process::id() {
            return Err("Finestra non disponibile.".into());
        }
        unsafe {
            let original = GetWindowLongW(h, GWL_STYLE) as u32;
            let extended = GetWindowLongW(h, GWL_EXSTYLE) as u32;
            let client = Self {
                handle: raw,
                pid,
                original,
                extended,
                child: !controlled,
                closed: false,
            };
            if !controlled && (IsIconic(h) != 0 || IsZoomed(h) != 0) {
                ShowWindow(h, SW_RESTORE);
            }
            if !controlled {
                ShowWindow(h, SW_HIDE);
                let new = (original
                    & !(WS_POPUP
                        | WS_VISIBLE
                        | WS_CAPTION
                        | WS_THICKFRAME
                        | WS_MAXIMIZE
                        | WS_MINIMIZE
                        | WS_SYSMENU))
                    | WS_CHILD
                    | WS_CLIPSIBLINGS
                    | WS_CLIPCHILDREN;
                SetWindowLongW(h, GWL_STYLE, new as i32);
                SetWindowLongW(
                    h,
                    GWL_EXSTYLE,
                    (extended & !(WS_EX_APPWINDOW | WS_EX_TOPMOST)) as i32,
                );
                SetLastError(0);
                SetParent(h, main_hwnd());
                let err = GetLastError();
                if !client.embedded() {
                    client.release();
                    return Err(format!(
                        "Windows ha rifiutato l’integrazione (codice {err})."
                    ));
                }
            }
            Ok(client)
        }
    }
    fn place(&self, area: Bounds, first: bool) -> bool {
        if !self.valid() || self.child && !self.embedded() {
            return false;
        }
        let h = self.handle as HWND;
        unsafe {
            // Windows maximizes the client on its own monitor. No panel coordinates, parenting or overlay.
            if !self.child {
                if first || IsWindowVisible(h) == 0 || IsIconic(h) != 0 {
                    if IsHungAppWindow(h) != 0 {
                        return false;
                    }
                    if class(h).contains("QWindow") {
                        ShowWindowAsync(h, SW_SHOWMAXIMIZED);
                    } else if IsWindowVisible(h) == 0 && IsZoomed(h) != 0 {
                        ShowWindow(h, SW_SHOW);
                    } else {
                        ShowWindow(h, SW_SHOWMAXIMIZED);
                    }
                    activate(self);
                }
                return true;
            }
            if !self.embedded() {
                return false;
            }
            let mut r = RECT::default();
            GetClientRect(main_hwnd(), &mut r);
            if r.right <= 0 || r.bottom <= 0 {
                return false;
            }
            let pos = POINT {
                x: area.x.clamp(0, r.right - 1),
                y: area.y.clamp(0, r.bottom - 1),
            };
            let w = area.width.clamp(1, r.right - pos.x);
            let ht = area.height.clamp(1, r.bottom - pos.y);
            let flags = SWP_NOACTIVATE | SWP_SHOWWINDOW | if first { SWP_FRAMECHANGED } else { 0 };
            if SetWindowPos(h, HWND_TOP, pos.x, pos.y, w, ht, flags) == 0 {
                return false;
            }
            if first {
                ShowWindow(h, SW_SHOWNOACTIVATE);
            }
            IsWindowVisible(h) != 0
        }
    }
    fn hide(&self) {
        if self.valid() {
            unsafe {
                ShowWindowAsync(self.handle as HWND, SW_HIDE);
            }
        }
    }
    // Only on final Nexus exit, never on tab changes. Do not kill clients or downloads.
    fn release(&self) {
        if !self.valid() {
            return;
        }
        unsafe {
            let h = self.handle as HWND;
            ShowWindow(h, SW_HIDE);
            if self.child {
                if GetParent(h) == main_hwnd() {
                    SetParent(h, std::ptr::null_mut());
                }
                SetWindowLongW(h, GWL_STYLE, (self.original & !WS_VISIBLE) as i32);
                SetWindowLongW(h, GWL_EXSTYLE, self.extended as i32);
            }
        }
    }
}
fn report(app: &AppHandle, p: &Panel, phase: &'static str, detail: &str, c: Option<&Client>) {
    let state = State {
        token: p.token,
        phase,
        detail: detail.into(),
        hwnd: c.map_or(0, |c| c.handle),
        dpi: unsafe { GetDpiForWindow(main_hwnd()) },
        pid: c.map_or(0, |c| c.pid),
        child: c.is_some_and(|c| c.embedded()),
    };
    let _ = app.emit_to("main", "native-state", state);
}

struct Host {
    app: AppHandle,
    panel: Option<Panel>,
    clients: HashMap<String, Client>,
    last_check: Instant,
}
impl Host {
    fn hide(&mut self) {
        if let Some(p) = self.panel.take() {
            if let Some(c) = self.clients.get(&p.id) {
                c.hide();
            }
            top(false);
            focus_home();
        }
    }
    fn tick(&mut self) {
        if self.last_check.elapsed() < Duration::from_millis(220) {
            return;
        }
        self.last_check = Instant::now();
        self.clients.retain(|id, c| {
            c.valid()
                && (id != "xbox"
                    || unsafe {
                        GetWindowLongW(c.handle as HWND, GWL_STYLE) as u32 & WS_CHILD == 0
                    })
        });
        for (id, c) in &self.clients {
            if self.panel.as_ref().is_none_or(|p| p.id != *id)
                && unsafe { IsWindowVisible(c.handle as HWND) != 0 }
            {
                c.hide();
            }
        }
        let Some(mut p) = self.panel.take() else {
            return;
        };
        if let Some(c) = self.clients.get(&p.id) {
            if p.ready {
                if c.child && !c.embedded() {
                    report(
                        &self.app,
                        &p,
                        "error",
                        "Il client si è sganciato. Riprova l’apertura.",
                        Some(c),
                    );
                    c.hide();
                    self.clients.remove(&p.id);
                    return;
                }
                if unsafe { IsIconic(main_hwnd()) } != 0 {
                    if !c.child {
                        c.hide();
                    }
                } else if unsafe { IsWindowVisible(c.handle as HWND) } == 0 {
                    c.place(p.area, false);
                }
                if !c.child && !p.confirmed && unsafe { IsIconic(main_hwnd()) == 0 } {
                    if !in_front(c) {
                        p.focus_since = None;
                    } else if p.focus_since.is_none() {
                        p.focus_since = Some(Instant::now());
                    }
                    if p.focus_since
                        .is_some_and(|t| t.elapsed() >= Duration::from_millis(450))
                    {
                        p.confirmed = true;
                        report(&self.app, &p, "controlled", "Finestra attiva", Some(c));
                    } else if p.id == "xbox"
                        && !p.retried
                        && p.activated
                            .is_some_and(|t| t.elapsed() > Duration::from_secs(2))
                    {
                        p.retried = true;
                        p.ready = false;
                        p.candidate = None;
                        p.spawned = false;
                        p.since = Instant::now();
                        self.clients.remove(&p.id);
                        self.panel = Some(p);
                        return;
                    } else if p
                        .activated
                        .is_some_and(|t| t.elapsed() > Duration::from_secs(5))
                    {
                        c.hide();
                        top(false);
                        report(&self.app,&p,"error","Windows non ha portato il client in primo piano. Premi Riprova per riattivarlo.",None);
                        return;
                    } else if console_focused() || unsafe { GetForegroundWindow().is_null() } {
                        let (raw, pid) = (c.handle, c.pid);
                        let _ = self.app.run_on_main_thread(move || unsafe {
                            let h = raw as HWND;
                            if console_focused() && window_pid(h) == pid && IsWindowVisible(h) != 0
                            {
                                AllowSetForegroundWindow(pid);
                                SetForegroundWindow(h);
                            }
                        });
                    }
                }
                self.panel = Some(p);
                return;
            }
        } else if p.ready {
            p.ready = false;
            p.confirmed = false;
            p.focus_since = None;
            p.since = Instant::now();
            p.candidate = None;
            report(
                &self.app,
                &p,
                "opening",
                "Il client si sta riavviando…",
                None,
            );
            top(!p.controlled);
        }
        if p.since.elapsed() > Duration::from_secs(90) {
            top(false);
            report(&self.app,&p,"error","Il client non ha mostrato una finestra utilizzabile. Controlla l’accesso o riprova.",None);
            return;
        }
        if p.id == "xbox" && !p.spawned {
            p.spawned = true;
            if let Err(e) = launch_client("xbox") {
                top(false);
                report(&self.app, &p, "error", &e, None);
                return;
            }
            self.panel = Some(p);
            return;
        }
        if !self.clients.contains_key(&p.id) {
            if let Some(raw) = candidate(&p.id) {
                if p.candidate.map(|c| c.0) != Some(raw) {
                    p.candidate = Some((raw, Instant::now()));
                }
                if p.candidate
                    .is_some_and(|c| c.1.elapsed() >= Duration::from_millis(1100))
                {
                    match Client::attach(raw, p.controlled) {
                        Ok(c) => {
                            self.clients.insert(p.id.clone(), c);
                        }
                        Err(e) => {
                            top(false);
                            report(&self.app, &p, "error", &e, None);
                            return;
                        }
                    }
                }
            } else if (!p.spawned && p.since.elapsed() >= Duration::from_millis(450))
                || (p.id == "xbox" && !p.retried && p.since.elapsed() >= Duration::from_secs(12))
            {
                p.retried = p.spawned;
                p.spawned = true;
                if let Err(e) = launch_client(&p.id) {
                    top(false);
                    report(&self.app, &p, "error", &e, None);
                    return;
                }
            }
        }
        if let Some(c) = self.clients.get_mut(&p.id) {
            c.closed = false;
            top(false);
            if c.place(p.area, true) {
                p.ready = true;
                p.activated = Some(Instant::now());
                report(
                    &self.app,
                    &p,
                    if c.child { "attached" } else { "opening" },
                    if c.child {
                        "Client integrato"
                    } else {
                        "Passaggio al client in corso…"
                    },
                    Some(c),
                );
            } else {
                c.hide();
                report(
                    &self.app,
                    &p,
                    "error",
                    "Il client non ha risposto al ridimensionamento.",
                    Some(c),
                );
                return;
            }
        }
        self.panel = Some(p);
    }
    fn handle(&mut self, a: Action) -> bool {
        match a {
            Action::Open(id, token, area, controlled) => {
                self.hide();
                if WAIT.load(Ordering::Acquire) != 0 {
                    cancel_wait(WAIT.load(Ordering::Acquire));
                }
                // A suspended UWP frame may still have a valid HWND. Reactivate the
                // registered app on each visit before choosing its current frame.
                let xbox = id == "xbox";
                top(!controlled);
                if xbox {
                    self.clients.remove(&id);
                }
                self.panel = Some(Panel {
                    id,
                    token,
                    area,
                    since: Instant::now(),
                    spawned: false,
                    retried: false,
                    activated: None,
                    confirmed: false,
                    focus_since: None,
                    controlled,
                    candidate: None,
                    ready: false,
                });
            }
            Action::Resize(token, area) => {
                if let Some(p) = self.panel.as_mut().filter(|p| p.token == token) {
                    p.area = area;
                    if let Some(c) = self.clients.get(&p.id).filter(|c| c.child) {
                        c.place(area, false);
                    }
                }
            }
            Action::Hide(token) => {
                if self.panel.as_ref().is_some_and(|p| p.token == token) {
                    self.hide();
                }
            }
            Action::Stop(home) => {
                self.hide();
                if WAIT.swap(0, Ordering::AcqRel) != 0 {
                    SESSION.store(0, Ordering::Release);
                }
                top(false);
                if home {
                    focus_home();
                }
            }
            Action::Game(game, token) => {
                if token == 0 || CANCELED.load(Ordering::Acquire) == token {
                    return true;
                }
                self.hide();
                SESSION.store(token, Ordering::Release);
                WAIT.store(token, Ordering::Release);
                top(true);
                watch_game(self.app.clone(), game, token);
            }
            Action::Cancel(token) => {
                if cancel_wait(token) {
                    focus_home();
                }
            }
            Action::Inventory(reply) => {
                let _ = reply.send(
                    self.clients
                        .iter()
                        .filter(|(k, c)| {
                            c.valid()
                                && !c.closed
                                && self.panel.as_ref().is_none_or(|p| &p.id != *k)
                        })
                        .map(|(k, _)| k.clone())
                        .collect(),
                );
            }
            Action::Close(id, reply) => {
                let result = if self.panel.as_ref().is_some_and(|p| p.id == id)
                    || SESSION.load(Ordering::Acquire) != 0
                {
                    Err("Sessione attiva. Chiusura interrotta.".into())
                } else if let Some(c) = self.clients.get_mut(&id).filter(|c| c.valid() && !c.closed)
                {
                    let r = client_exit::request(c, &id);
                    c.closed = matches!(r, Ok(None));
                    r
                } else {
                    Err("Il client non è disponibile.".into())
                };
                let _ = reply.send(result);
            }
            Action::Exit(reply) => {
                self.hide();
                top(false);
                SESSION.store(0, Ordering::Release);
                for c in self.clients.values() {
                    c.release();
                }
                let _ = reply.send(());
                return false;
            }
        }
        true
    }
}
fn cancel_wait(token: u64) -> bool {
    if token != 0
        && WAIT
            .compare_exchange(token, 0, Ordering::AcqRel, Ordering::Acquire)
            .is_ok()
    {
        SESSION.store(0, Ordering::Release);
        top(false);
        true
    } else {
        false
    }
}
struct RunningGame {
    title: String,
    window: usize,
    pid: u32,
    token: u64,
    matcher: WindowMatcher,
}
static GAME: std::sync::Mutex<Option<RunningGame>> = std::sync::Mutex::new(None);
impl RunningGame {
    fn current(&self) -> bool {
        self.pid != 0
            && self.matcher.matches(self.pid)
            && (window_pid(self.window as HWND) == self.pid
                || child_pids(self.window as HWND).contains(&self.pid))
    }
}
pub fn active_title() -> Option<String> {
    GAME.lock()
        .ok()?
        .as_ref()
        .filter(|g| g.current())
        .map(|g| g.title.clone())
}
#[tauri::command]
pub fn game_action(action: String) -> Result<(), String> {
    let guard = GAME.lock().map_err(|_| "Partita non accessibile.")?;
    let game = guard
        .as_ref()
        .filter(|g| g.current())
        .ok_or("Gioco non più attivo.")?;
    let h = game.window as HWND;
    unsafe {
        if action == "resume" {
            if IsIconic(h) != 0 {
                ShowWindowAsync(h, SW_RESTORE);
            }
            if SetForegroundWindow(h) == 0 {
                return Err("Impossibile riprendere la partita.".into());
            }
        } else if action == "close" {
            if PostMessageW(h, WM_CLOSE, 0, 0) == 0 {
                return Err("Uscita non riuscita.".into());
            }
        } else if action == "force" {
            let path = process_file(game.pid).ok_or("Processo non disponibile.")?;
            if game.pid == std::process::id()
                || path.contains(r"\windows\")
                || ["steam", "gog", "ea", "ubisoft", "rockstar", "epic", "xbox"]
                    .iter()
                    .any(|id| belongs(id, &path))
                || path.ends_with("explorer.exe")
            {
                return Err("Processo protetto.".into());
            }
            let proc = OpenProcess(
                PROCESS_TERMINATE | PROCESS_QUERY_LIMITED_INFORMATION,
                0,
                game.pid,
            );
            if proc.is_null() {
                return Err("Chiusura negata.".into());
            }
            let ok = game.current() && TerminateProcess(proc, 1) != 0;
            CloseHandle(proc);
            if !ok {
                return Err("Impossibile chiudere il gioco.".into());
            }
        } else {
            return Err("Azione non disponibile.".into());
        }
    }
    Ok(())
}
fn watch_game(app: AppHandle, game: Game, token: u64) {
    thread::spawn(move || {
        let matcher = WindowMatcher::new(&game);
        let start = Instant::now();
        let mut seen: Option<Instant> = None;
        let mut first: Option<(usize, Instant)> = None;
        while SESSION.load(Ordering::Acquire) == token {
            let found = windows(false).into_iter().find(|h| {
                let hwnd = *h as HWND;
                let (w, ht) = size(hwnd);
                w >= 320
                    && ht >= 180
                    && (matcher.matches(window_pid(hwnd))
                        || (class(hwnd) == "ApplicationFrameWindow"
                            && child_pids(hwnd).into_iter().any(|pid| matcher.matches(pid))))
            });
            if let Some(raw) = found {
                if first.is_none_or(|old| old.0 != raw) {
                    first = Some((raw, Instant::now()));
                }
                if first.is_some_and(|old| old.1.elapsed() >= Duration::from_millis(650))
                    && seen.is_none()
                    && WAIT
                        .compare_exchange(token, 0, Ordering::AcqRel, Ordering::Acquire)
                        .is_ok()
                {
                    top(false);
                    unsafe {
                        SetForegroundWindow(raw as HWND);
                    }
                    if let Some(pid) = std::iter::once(window_pid(raw as HWND))
                        .chain(child_pids(raw as HWND))
                        .find(|p| matcher.matches(*p))
                    {
                        *GAME.lock().unwrap() = Some(RunningGame {
                            title: game.title.clone(),
                            window: raw,
                            pid,
                            token,
                            matcher: WindowMatcher::new(&game),
                        });
                    }
                    let _ = app.emit_to("main", "game-ready", token);
                    seen = Some(Instant::now());
                }
                if seen.is_some() {
                    seen = Some(Instant::now());
                }
            } else if seen.is_some_and(|t| t.elapsed() > Duration::from_secs(6)) {
                if SESSION
                    .compare_exchange(token, 0, Ordering::AcqRel, Ordering::Acquire)
                    .is_ok()
                {
                    if let Ok(mut g) = GAME.lock() {
                        if g.as_ref().is_some_and(|v| v.token == token) {
                            *g = None;
                        }
                    }
                    focus_home();
                    let _ = app.emit_to("main", "console-home", ());
                }
                return;
            }
            if seen.is_none() && start.elapsed() > Duration::from_secs(300) {
                if cancel_wait(token) {
                    let _ = app.emit_to("main", "game-timeout", token);
                }
                return;
            }
            thread::sleep(Duration::from_millis(if seen.is_some() {
                1250
            } else {
                350
            }));
        }
    });
}
pub fn start(app: AppHandle, hwnd: usize) {
    MAIN.store(hwnd, Ordering::Release);
    let (tx, rx) = mpsc::channel();
    let _ = WORK.set(tx);
    thread::spawn(move || {
        let mut host = Host {
            app,
            panel: None,
            clients: HashMap::new(),
            last_check: Instant::now(),
        };
        loop {
            match rx.recv_timeout(Duration::from_millis(120)) {
                Ok(a) => {
                    if !host.handle(a) {
                        break;
                    }
                }
                Err(mpsc::RecvTimeoutError::Disconnected) => break,
                _ => {}
            }
            host.tick();
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn restrict_client_detection() {
        assert!(belongs(
            "rockstar",
            r"c:\program files\rockstar games\social club\socialclubhelper.exe"
        ));
        assert!(!belongs("rockstar", r"d:\games\enlisted\launcher.exe"));
        assert!(belongs(
            "xbox",
            r"c:\program files\windowsapps\microsoft.gamingapp_1\xboxpcapp.exe"
        ));
        assert!(!belongs(
            "xbox",
            r"c:\windows\system32\applicationframehost.exe"
        ));
        assert!(belongs("steam", r"c:\steam\steamwebhelper.exe"));
        assert!(belongs("ea", r"c:\ea\eadesktop.exe"));
        assert!(belongs("ubisoft", r"c:\ubisoft\upc.exe"));
        assert!(belongs("gog", r"c:\gog\galaxyclient.exe"));
        assert!(belongs("epic", r"c:\epic\epicgameslauncher.exe"));
    }

    #[test]
    fn cancel_does_not_consume_a_newer_game_request() {
        WAIT.store(2, Ordering::Release);
        assert!(!cancel_wait(1));
        assert_eq!(WAIT.swap(0, Ordering::AcqRel), 2);
    }

    #[test]
    fn started_by_nexus_tracks_and_clears() {
        let key = "__test_launcher__";
        unmark_started_by_nexus(key);
        assert!(!started_by_nexus().iter().any(|s| s == key));
        mark_started_by_nexus(key);
        assert!(started_by_nexus().iter().any(|s| s == key));
        unmark_started_by_nexus(key);
        assert!(!started_by_nexus().iter().any(|s| s == key));
    }
}
