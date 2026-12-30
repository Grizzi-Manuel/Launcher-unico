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
}
