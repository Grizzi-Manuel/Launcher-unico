//! Only operate on a hidden, matched UI process, never a shared frame host,
//! game, installer, system service or a new process that reused the PID.
use super::*;
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use std::sync::atomic::AtomicBool;
use windows_sys::Win32::System::Diagnostics::ToolHelp::*;

static BUSY: AtomicBool = AtomicBool::new(false);
pub fn busy() -> bool {
    BUSY.load(Ordering::Acquire)
}
struct Permit;
impl Drop for Permit {
    fn drop(&mut self) {
        BUSY.store(false, Ordering::Release)
    }
}

pub struct Target {
    root: u32,
    file: String,
    windows: usize,
    handles: Vec<(u32, OwnedHandle)>,
}
fn verified_root(id: &str, path: &str) -> bool {
    if !belongs(id, path) {
        return false;
    }
    match id {
        "gog" => ["ProgramFiles", "ProgramFiles(x86)"]
            .iter()
            .filter_map(std::env::var_os)
            .any(|base| {
                PathBuf::from(base)
                    .join(r"GOG Galaxy\GalaxyClient.exe")
                    .to_string_lossy()
                    .eq_ignore_ascii_case(path)
            }),
        "xbox" => {
            path.contains(r"\windowsapps\microsoft.gamingapp_")
                && path.ends_with(r"__8wekyb3d8bbwe\xboxpcapp.exe")
        }
        _ => false,
    }
}
fn list() -> Result<Vec<(u32, u32, String)>, String> {
    let mut result = vec![];
    unsafe {
        let snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if snap == INVALID_HANDLE_VALUE {
            return Err("Verifica processi non riuscita.".into());
        }
        let mut item = PROCESSENTRY32W {
            dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32,
            ..Default::default()
        };
        let mut more = Process32FirstW(snap, &mut item);
        while more != 0 {
            let name = String::from_utf16_lossy(&item.szExeFile)
                .trim_end_matches('\0')
                .to_lowercase();
            result.push((item.th32ProcessID, item.th32ParentProcessID, name));
            more = Process32NextW(snap, &mut item);
        }
        CloseHandle(snap);
    }
    if result.is_empty() {
        return Err("Elenco processi non disponibile.".into());
    }
    Ok(result)
}
fn helper(id: &str, name: &str) -> bool {
    match id {
        "xbox" => matches!(
            name,
            "xboxpcappft.exe" | "xboxpctray.exe" | "xboxpctrayui.exe" | "xboxgamebarwidgets.exe"
        ),
        "gog" => matches!(
            name,
            "galaxyclienthelper.exe"
                | "qtwebengineprocess.exe"
                | "gog galaxy notifications renderer.exe"
        ),
        _ => false,
    }
}
fn same_session(pid: u32) -> bool {
    #[link(name = "kernel32")]
    extern "system" {
        fn ProcessIdToSessionId(pid: u32, session: *mut u32) -> i32;
    }
    unsafe {
        let (mut a, mut b) = (0, 0);
        ProcessIdToSessionId(pid, &mut a) != 0
            && ProcessIdToSessionId(std::process::id(), &mut b) != 0
            && a == b
    }
}
fn check(id: &str) -> Result<(), String> {
    if SESSION.load(Ordering::Acquire) != 0 || active_title().is_some() {
        return Err("Chiudi prima la partita o attendi l’avvio.".into());
    }

    if matches!(id, "xbox" | "gog") {
        let procs = list()?;
        if procs.iter().any(|(_, _, name)| match id {
            "gog" => {
                name.starts_with("galaxyupdat")
                    || name.starts_with("galaxyinstaller")
                    || name.starts_with("goggalaxysetup")
                    || name.starts_with("galaxypatcher")
            }
            _ => name.starts_with("xboxinstaller") || name.starts_with("gamingservicesinstaller"),
        }) {
            return Err("Aggiornamento del client in corso.".into());
        }
        let installed = if id == "gog" {
            crate::scanners::scan_gog_games()
        } else {
            let (games, warning) = crate::scanners::scan_xbox_games();
            if warning.is_some() {
                return Err("Impossibile controllare le partite Xbox attive.".into());
            }
            games
        };
        for game in installed {
            let matcher = WindowMatcher::new(&game);
            if procs.iter().any(|(pid, _, _)| matcher.matches(*pid)) {
                return Err("Un gioco del client è in esecuzione.".into());
            }
        }
    }
    crate::queues::check_idle(id)
}
pub fn request(c: &Client, id: &str) -> Result<Option<Target>, String> {
    let h = c.handle as HWND;
    if !c.valid() || unsafe { IsWindowVisible(h) != 0 } {
        return Err("Il client non è nascosto.".into());
    }
    let mut target = None;
    if matches!(id, "xbox" | "gog") {
        let (pid, file) = std::iter::once(c.pid)
            .chain(child_pids(h))
            .find_map(|p| {
                process_file(p)
                    .filter(|path| verified_root(id, path))
                    .map(|path| (p, path))
            })
            .ok_or("Impossibile identificare il processo del client.")?;
        let mut handles = vec![];
        let procs = list()?;
        for (p, parent, name) in &procs {
            if *p != pid && (!helper(id, name) || (id == "gog" && *parent != pid)) {
                continue;
            }
            if !same_session(*p) {
                continue;
            }
            let raw = unsafe {
                OpenProcess(
                    PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_TERMINATE | 0x100000,
                    0,
                    *p,
                )
            };
            if raw.is_null() {
                continue;
            }
            let owned = unsafe { OwnedHandle::from_raw_handle(raw) };
            let Some(actual) = process_file(*p) else {
                continue;
            };
            if (*p == pid && actual == file)
                || (*p != pid
                    && Path::new(&file).parent() == Path::new(&actual).parent()
                    && Path::new(&actual)
                        .file_name()
                        .is_some_and(|s| s == name.as_str()))
            {
                handles.push((*p, owned));
            }
        }
        if !handles.iter().any(|v| v.0 == pid) {
            return Err("Chiusura non disponibile per questo processo.".into());
        }
        handles.sort_by_key(|(p, _)| *p != pid);
        target = Some(Target {
            root: pid,
            file,
            windows: c.handle,
            handles,
        });
    }
    // Both clients expose the normal Windows close request. Never kill ApplicationFrameHost.
    if unsafe { PostMessageW(h, WM_CLOSE, 0, 0) } == 0 {
        return Err("Richiesta di uscita rifiutata.".into());
    }
    Ok(target)
}
// Windows can create a suspended XboxPcApp after WM_CLOSE. Only adopt
// inactive instances of the same installed package in this logon session.
fn refresh_xbox(target: &mut Target) -> Result<(), String> {
    let dir = Path::new(&target.file).parent();
    for (pid, _, name) in list()? {
        if !process_file(pid).is_some_and(|p| Path::new(&p).parent() == dir) {
            continue;
        }
        if target.handles.iter().any(|(p, h)| *p == pid && alive(h)) {
            continue;
        }
        if !same_session(pid) || (name != "xboxpcapp.exe" && !helper("xbox", &name)) {
            return Err("Processo Xbox non riconosciuto. Chiusura interrotta.".into());
        }
        let raw = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION | 0x100000, 0, pid) };
        if raw.is_null() {
            return Err("Processo Xbox non verificabile.".into());
        }
        let owned = unsafe { OwnedHandle::from_raw_handle(raw) };
        if !process_file(pid).is_some_and(|p| {
            Path::new(&p).parent() == dir
                && Path::new(&p)
                    .file_name()
                    .is_some_and(|f| f == name.as_str())
        }) {
            return Err("Processo Xbox cambiato. Chiusura interrotta.".into());
        }
        target.handles.push((pid, owned));
    }
    Ok(())
}
fn user_visible(h: HWND) -> bool {
    use windows::Win32::{Foundation::HWND as H, Graphics::Dwm::*};
    unsafe {
        if IsWindowVisible(h) == 0 {
            return false;
        }
        let mut flag = 0u32;
        let _ = DwmGetWindowAttribute(H(h), DWMWA_CLOAKED, (&mut flag as *mut u32).cast(), 4);
        flag == 0
    }
}
fn visible_client(target: &Target) -> bool {
    let tracked = |pid| target.handles.iter().any(|(p, h)| *p == pid && alive(h));
    windows(false).into_iter().any(|w| {
        let hwnd = w as HWND;
        (w == target.windows
            || tracked(window_pid(hwnd))
            || (class(hwnd) == "ApplicationFrameWindow"
                && child_pids(hwnd).into_iter().any(tracked)))
            && user_visible(hwnd)
    })
}
// Use the Windows package lifecycle for Xbox. Killing its tray, runtime and
// main window individually can cause Windows to relaunch the client.
fn finish_xbox(target: &Target) -> Result<(), String> {
    use windows::Win32::{
        System::Com::*,
        UI::Shell::{IPackageDebugSettings, PackageDebugSettings},
    };
    use windows_sys::Win32::Storage::Packaging::Appx::GetPackageFullName;
    let mut name = [0u16; 512];
    let mut len = name.len() as u32;
    let same_package = |path: &str| Path::new(path).parent() == Path::new(&target.file).parent();
    for (p, _, _) in list()? {
        if process_file(p).is_some_and(|path| same_package(&path))
            && !target.handles.iter().any(|(pid, h)| *pid == p && alive(h))
        {
            return Err(
                "Processi Xbox cambiati durante la chiusura. Riapri il client e riprova.".into(),
            );
        }
    }
    let Some((_, h)) = target.handles.iter().find(|(_, h)| alive(h)) else {
        return Ok(());
    };
    unsafe {
        if GetPackageFullName(h.as_raw_handle(), &mut len, name.as_mut_ptr()) != 0 || len < 2 {
            return Err("Identità del pacchetto Xbox non disponibile.".into());
        }
        let full = String::from_utf16_lossy(&name[..len as usize - 1]).to_lowercase();
        if !full.starts_with("microsoft.gamingapp_")
            || !full.ends_with("__8wekyb3d8bbwe")
            || !target.file.ends_with(&format!(r"\{}\xboxpcapp.exe", full))
        {
            return Err("Pacchetto Xbox non riconosciuto.".into());
        }
        let initialized = CoInitializeEx(None, COINIT_MULTITHREADED).is_ok();
        let result = (|| -> windows_core::Result<()> {
            let package: IPackageDebugSettings =
                CoCreateInstance(&PackageDebugSettings, None, CLSCTX_INPROC_SERVER)?;
            package.TerminateAllProcesses(windows_core::PCWSTR(name.as_ptr()))
        })();
        if initialized {
            CoUninitialize()
        }
        result
            .map_err(|_| "Windows non ha consentito la chiusura del pacchetto Xbox.".to_owned())?;
    }
    Ok(())
}
fn alive(h: &OwnedHandle) -> bool {
    unsafe { WaitForSingleObject(h.as_raw_handle(), 0) != WAIT_OBJECT_0 }
}
pub fn run(id: String) -> Result<String, String> {
    if BUSY.swap(true, Ordering::AcqRel) {
        return Err("Chiusura già in corso.".into());
    }
    let _guard = Permit;
    check(&id)?;
    let (tx, rx) = mpsc::channel();
    send(Action::Close(id.clone(), tx))?;
    let Some(mut target) = rx
        .recv_timeout(Duration::from_secs(4))
        .map_err(|_| "Il client non risponde.")??
    else {
        return Ok("Richiesta di chiusura inviata al client.".into());
    };
    for _ in 0..24 {
        if target.handles.iter().all(|(_, h)| !alive(h)) {
            break;
        }
        thread::sleep(Duration::from_millis(200));
    }
    if id == "xbox" {
        refresh_xbox(&mut target)?;
    }
    let clean = target.handles.iter().all(|(_, h)| !alive(h));
    if !clean {
        check(&id)?;
        if id == "xbox" {
            refresh_xbox(&mut target)?;
        }
        if visible_client(&target) {
            return Err("Il client è tornato visibile. Chiusura interrotta.".into());
        }
        if id == "xbox" {
            finish_xbox(&target)?;
        } else {
            for (p, h) in target.handles.iter() {
                if !alive(h) {
                    continue;
                }
                if *p == target.root && process_file(*p).as_deref() != Some(&target.file) {
                    return Err("Il client è cambiato. Riprova.".into());
                }
                if SESSION.load(Ordering::Acquire) != 0 || active_title().is_some() {
                    return Err("Gioco attivo. Chiusura interrotta.".into());
                }
                if unsafe { TerminateProcess(h.as_raw_handle(), 0) == 0 && alive(h) } {
                    return Err("Windows ha impedito la chiusura del processo residuo.".into());
                }
                unsafe {
                    WaitForSingleObject(h.as_raw_handle(), 1400);
                }
            }
        }
    }
    thread::sleep(Duration::from_millis(1500));
    if target.handles.iter().any(|(_, h)| alive(h))
        || list()?.iter().any(|(p, _, name)| {
            (helper(&id, name) || name == "galaxyclient.exe" || name == "xboxpcapp.exe")
                && same_session(*p)
                && process_file(*p).is_some_and(|path| {
                    Path::new(&path).parent() == Path::new(&target.file).parent()
                })
        })
    {
        return Err("Il client ha lasciato un processo attivo o si è riavviato.".into());
    }
    if clean {
        return Ok("Client chiuso regolarmente.".into());
    }
    Ok("Client chiuso. Processi residui terminati dopo i controlli di inattività.".into())
}
fn display_name(id: &str) -> &'static str {
    match id {
        "steam" => "Steam",
        "epic" => "Epic Games",
        "ea" => "EA App",
        "ubisoft" => "Ubisoft Connect",
        "rockstar" => "Rockstar Games",
        "xbox" => "Xbox",
        "gog" => "GOG Galaxy",
        _ => "Launcher",
    }
}
fn is_main_exe(id: &str, path: &str) -> bool {
    let lower = path.to_lowercase();
    if !belongs(id, &lower) {
        return false;
    }
    let file = Path::new(&lower)
        .file_name()
        .and_then(|f| f.to_str())
        .unwrap_or_default();
    match id {
        "steam" => file == "steam.exe",
        "epic" => file == "epicgameslauncher.exe",
        "ea" => file == "eadesktop.exe",
        "ubisoft" => matches!(file, "ubisoftconnect.exe" | "upc.exe"),
        "rockstar" => file == "launcher.exe",
        "xbox" => file == "xboxpcapp.exe",
        "gog" => file == "galaxyclient.exe",
        _ => false,
    }
}
pub fn is_running(id: &str) -> bool {
    let Ok(procs) = list() else {
        return false;
    };
    procs.into_iter().any(|(pid, _, _)| {
        same_session(pid) && process_file(pid).is_some_and(|path| is_main_exe(id, &path))
    })
}
fn targets_for_exit(only_nexus_started: bool) -> Vec<String> {
    let candidates: Vec<String> = if only_nexus_started {
        started_by_nexus()
    } else {
        SUPPORTED_CLIENTS.iter().map(|s| s.to_string()).collect()
    };
    if candidates.is_empty() {
        return vec![];
    }
    let Ok(procs) = list() else {
        return vec![];
    };
    let paths: Vec<String> = procs
        .into_iter()
        .filter(|(pid, _, _)| same_session(*pid))
        .filter_map(|(pid, _, _)| process_file(pid))
        .collect();
    candidates
        .into_iter()
        .filter(|id| paths.iter().any(|p| is_main_exe(id, p)))
        .collect()
}
fn active_updater(id: &str, procs: &[(u32, u32, String)]) -> bool {
    procs.iter().any(|(_, _, name)| match id {
        "gog" => {
            name.starts_with("galaxyupdat")
                || name.starts_with("galaxyinstaller")
                || name.starts_with("goggalaxysetup")
                || name.starts_with("galaxypatcher")
        }
        "xbox" => name.starts_with("xboxinstaller") || name.starts_with("gamingservicesinstaller"),
        _ => false,
    })
}
fn detect_running_game(id: &str, procs: &[(u32, u32, String)]) -> Result<Option<String>, String> {
    let installed = if id == "gog" {
        crate::scanners::scan_gog_games()
    } else {
        let (games, warning) = crate::scanners::scan_xbox_games();
        if warning.is_some() {
            return Err("Impossibile controllare le partite Xbox attive.".into());
        }
        games
    };
    for game in installed {
        let matcher = WindowMatcher::new(&game);
        if procs.iter().any(|(pid, _, _)| matcher.matches(*pid)) {
            return Ok(Some(game.title));
        }
    }
    Ok(None)
}
pub fn check_exit(only_nexus_started: bool) -> ExitCheck {
    let targets = targets_for_exit(only_nexus_started);
    if targets.is_empty() {
        return ExitCheck {
            should_prompt: false,
            active_game: None,
            active_downloads: vec![],
            targets,
            warnings: vec![],
        };
    }
    let mut active_game = active_title();
    if active_game.is_none() && SESSION.load(Ordering::Acquire) != 0 {
        active_game = Some("Sessione di gioco attiva".into());
    }
    let mut active_downloads = vec![];
    let mut warnings = vec![];
    let procs = list().ok();
    for id in &targets {
        if let Some(ref plist) = procs {
            if active_updater(id, plist) {
                warnings.push(format!(
                    "Aggiornamento di {} in corso.",
                    display_name(id)
                ));
            }
            if active_game.is_none() && matches!(id.as_str(), "gog" | "xbox") {
                match detect_running_game(id, plist) {
                    Ok(Some(title)) => active_game = Some(title),
                    Err(msg) => warnings.push(msg),
                    Ok(None) => {}
                }
            }
        }
        if let Err(err) = crate::queues::check_idle(id) {
            let low = err.to_lowercase();
            if low.contains("download") || low.contains("install") || low.contains("verifica") {
                active_downloads.push(display_name(id).to_string());
            } else {
                warnings.push(format!("{}: {}", display_name(id), err));
            }
        }
    }
    let should_prompt =
        active_game.is_some() || !active_downloads.is_empty() || !warnings.is_empty();
    ExitCheck {
        should_prompt,
        active_game,
        active_downloads,
        targets,
        warnings,
    }
}
fn try_acquire_permit(wait_ms: u64) -> Option<Permit> {
    let deadline = Instant::now() + Duration::from_millis(wait_ms);
    loop {
        if !BUSY.swap(true, Ordering::AcqRel) {
            return Some(Permit);
        }
        if Instant::now() >= deadline {
            return None;
        }
        thread::sleep(Duration::from_millis(150));
    }
}
fn collect_target(id: &str) -> Result<Option<Target>, String> {
    let procs = list()?;
    let Some((pid, file)) = procs
        .iter()
        .filter(|(p, _, _)| same_session(*p))
        .find_map(|(p, _, _)| {
            process_file(*p)
                .filter(|path| verified_root(id, path))
                .map(|path| (*p, path))
        })
    else {
        return Ok(None);
    };
    let mut handles = vec![];
    for (p, parent, name) in &procs {
        if *p != pid && (!helper(id, name) || (id == "gog" && *parent != pid)) {
            continue;
        }
        if !same_session(*p) {
            continue;
        }
        let raw = unsafe {
            OpenProcess(
                PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_TERMINATE | 0x100000,
                0,
                *p,
            )
        };
        if raw.is_null() {
            continue;
        }
        let owned = unsafe { OwnedHandle::from_raw_handle(raw) };
        let Some(actual) = process_file(*p) else {
            continue;
        };
        if (*p == pid && actual == file)
            || (*p != pid
                && Path::new(&file).parent() == Path::new(&actual).parent()
                && Path::new(&actual)
                    .file_name()
                    .is_some_and(|s| s == name.as_str()))
        {
            handles.push((*p, owned));
        }
    }
    if !handles.iter().any(|v| v.0 == pid) {
        return Err("Chiusura non disponibile per questo processo.".into());
    }
    handles.sort_by_key(|(p, _)| *p != pid);
    Ok(Some(Target {
        root: pid,
        file,
        windows: 0,
        handles,
    }))
}
fn collect_main_handles(id: &str) -> Result<Vec<(u32, String, OwnedHandle)>, String> {
    let mut handles = vec![];
    for (pid, _, _) in list()? {
        if !same_session(pid) {
            continue;
        }
        let Some(file) = process_file(pid).filter(|p| is_main_exe(id, p)) else {
            continue;
        };
        let raw = unsafe {
            OpenProcess(
                PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_TERMINATE | 0x100000,
                0,
                pid,
            )
        };
        if raw.is_null() {
            continue;
        }
        let owned = unsafe { OwnedHandle::from_raw_handle(raw) };
        if process_file(pid).as_deref() == Some(file.as_str()) {
            handles.push((pid, file, owned));
        }
    }
    Ok(handles)
}
fn post_close_to_pids(id: &str, pids: &[u32]) {
    if pids.is_empty() {
        return;
    }
    for raw in windows(true) {
        let h = raw as HWND;
        let matched = if id == "xbox" {
            class(h) == "ApplicationFrameWindow"
                && child_pids(h).iter().any(|cp| pids.contains(cp))
        } else {
            pids.contains(&window_pid(h))
        };
        if matched {
            unsafe {
                let _ = PostMessageW(h, WM_CLOSE, 0, 0);
            }
        }
    }
}
fn close_single_on_exit(id: &str, force: bool) -> Result<(), String> {
    use std::os::windows::process::CommandExt;
    if !is_running(id) {
        return Ok(());
    }
    if active_updater(id, &list()?) {
        return Err(format!("Aggiornamento di {} in corso.", display_name(id)));
    }
    if !force {
        check(id)?;
    }
    match id {
        "steam" => {
            let handles = collect_main_handles("steam")?;
            if handles.is_empty() {
                return Ok(());
            }
            let steam_exe = handles[0].1.clone();
            let mut cmd = Command::new(&steam_exe);
            cmd.arg("-shutdown")
                .env_remove("WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS")
                .env_remove("WEBVIEW2_USER_DATA_FOLDER")
                .creation_flags(0x08000000);
            let _ = cmd.spawn();
            for _ in 0..20 {
                if handles.iter().all(|(_, _, h)| !alive(h)) {
                    return Ok(());
                }
                thread::sleep(Duration::from_millis(200));
            }
            if handles.iter().any(|(_, _, h)| alive(h)) {
                return Err("Steam ha ricevuto la richiesta di uscita ma è ancora attivo.".into());
            }
            Ok(())
        }
        "xbox" => {
            let Some(mut target) = collect_target("xbox")? else {
                return Ok(());
            };
            let pids: Vec<u32> = target.handles.iter().map(|(p, _)| *p).collect();
            post_close_to_pids("xbox", &pids);
            for _ in 0..20 {
                if target.handles.iter().all(|(_, h)| !alive(h)) {
                    break;
                }
                thread::sleep(Duration::from_millis(200));
            }
            refresh_xbox(&mut target)?;
            if target.handles.iter().all(|(_, h)| !alive(h)) {
                return Ok(());
            }
            if !force {
                check("xbox")?;
            }
            if active_updater("xbox", &list()?) {
                return Err("Aggiornamento di Xbox in corso.".into());
            }
            finish_xbox(&target)
        }
        "gog" => {
            let Some(target) = collect_target("gog")? else {
                let handles = collect_main_handles("gog")?;
                let pids: Vec<u32> = handles.iter().map(|(p, _, _)| *p).collect();
                post_close_to_pids("gog", &pids);
                return Ok(());
            };
            post_close_to_pids("gog", &[target.root]);
            for _ in 0..20 {
                if target.handles.iter().all(|(_, h)| !alive(h)) {
                    return Ok(());
                }
                thread::sleep(Duration::from_millis(200));
            }
            if !force {
                check("gog")?;
            }
            if active_updater("gog", &list()?) {
                return Err("Aggiornamento di GOG Galaxy in corso.".into());
            }
            for (p, h) in &target.handles {
                if !alive(h) {
                    continue;
                }
                if *p == target.root && process_file(*p).as_deref() != Some(target.file.as_str()) {
                    return Err("Il client GOG Galaxy è cambiato.".into());
                }
                if unsafe { TerminateProcess(h.as_raw_handle(), 0) == 0 && alive(h) } {
                    return Err("Windows ha impedito la chiusura di GOG Galaxy.".into());
                }
                unsafe {
                    WaitForSingleObject(h.as_raw_handle(), 1400);
                }
            }
            Ok(())
        }
        _ => {
            let handles = collect_main_handles(id)?;
            if handles.is_empty() {
                return Ok(());
            }
            let pids: Vec<u32> = handles.iter().map(|(p, _, _)| *p).collect();
            post_close_to_pids(id, &pids);
            for _ in 0..18 {
                if handles.iter().all(|(_, _, h)| !alive(h)) {
                    return Ok(());
                }
                thread::sleep(Duration::from_millis(200));
            }
            if handles.iter().all(|(_, _, h)| !alive(h)) {
                return Ok(());
            }
            if !force {
                check(id)?;
            }
            if active_updater(id, &list()?) {
                return Err(format!("Aggiornamento di {} in corso.", display_name(id)));
            }
            for (p, file, h) in &handles {
                if !alive(h) {
                    continue;
                }
                if process_file(*p).as_deref() != Some(file.as_str()) {
                    continue;
                }
                if unsafe { TerminateProcess(h.as_raw_handle(), 0) == 0 && alive(h) } {
                    return Err(format!(
                        "Windows ha impedito la chiusura di {}.",
                        display_name(id)
                    ));
                }
                unsafe {
                    WaitForSingleObject(h.as_raw_handle(), 1400);
                }
            }
            Ok(())
        }
    }
}
pub fn close_on_exit(only_nexus_started: bool, force: bool) -> Vec<String> {
    let Some(_permit) = try_acquire_permit(3000) else {
        return vec!["Chiusura manuale di un client ancora in corso.".into()];
    };
    let targets = targets_for_exit(only_nexus_started);
    if targets.is_empty() {
        return vec![];
    }
    let workers: Vec<_> = targets
        .into_iter()
        .map(|id| {
            thread::spawn(move || {
                close_single_on_exit(&id, force)
                    .err()
                    .map(|e| format!("{}: {}", display_name(&id), e))
            })
        })
        .collect();
    workers
        .into_iter()
        .filter_map(|w| w.join().ok().flatten())
        .collect()
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn exclude_hosts_and_services() {
        assert!(!verified_root(
            "xbox",
            r"c:\windows\system32\applicationframehost.exe"
        ));
        assert!(!verified_root("gog", r"d:\other\galaxyclient.exe"));
        assert!(!helper("xbox", "gamingservices.exe"));
        assert!(!helper("gog", "galaxycommunication.exe"));
    }

    #[test]
    fn main_exe_excludes_games_and_hosts() {
        assert!(is_main_exe("steam", r"C:\Program Files (x86)\Steam\steam.exe"));
        assert!(!is_main_exe("steam", r"C:\Program Files (x86)\Steam\bin\cef\steamwebhelper.exe"));
        assert!(!is_main_exe("rockstar", r"d:\games\enlisted\launcher.exe"));
        assert!(is_main_exe("rockstar", r"C:\Program Files\Rockstar Games\Launcher\Launcher.exe"));
        assert!(!is_main_exe("xbox", r"c:\windows\system32\applicationframehost.exe"));
        assert!(is_main_exe("gog", r"C:\Program Files (x86)\GOG Galaxy\GalaxyClient.exe"));
        assert!(!is_main_exe("gog", r"C:\Program Files (x86)\GOG Galaxy\GalaxyCommunication.exe"));
    }
}
