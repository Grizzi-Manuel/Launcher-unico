//! Local, read-only views. A missing source never authorizes client termination.
use serde::{Deserialize, Serialize};
use std::{
    ffi::{c_char, c_void, CStr, CString},
    fs,
    os::windows::process::CommandExt,
    path::PathBuf,
    process::{Command, Stdio},
    ptr,
    sync::Mutex,
    time::{Duration, Instant},
};

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Item {
    title: String,
    status: String,
    current: u64,
    total: u64,
}
impl Item {
    fn new(title: &str, status: &str) -> Self {
        Self {
            title: title.into(),
            status: status.into(),
            current: 0,
            total: 0,
        }
    }
}
#[derive(Serialize)]
pub struct Snapshot {
    source: &'static str,
    items: Vec<Item>,
    partial: bool,
}
static OFFLINE: Mutex<Vec<String>> = Mutex::new(Vec::new());
pub fn offline(name: String, active: bool) {
    if let Ok(mut files) = OFFLINE.lock() {
        if active {
            files.push(name)
        } else {
            files.retain(|f| f != &name)
        }
    }
}

// System SQLite, SQLITE_OPEN_READONLY. Only the Galaxy installation queue is opened.
type Db = *mut c_void;
#[link(name = "winsqlite3", kind = "raw-dylib")]
extern "C" {
    fn sqlite3_open_v2(file: *const c_char, db: *mut Db, flags: i32, vfs: *const c_char) -> i32;
    fn sqlite3_exec(
        db: Db,
        sql: *const c_char,
        cb: unsafe extern "C" fn(Db, i32, *mut *mut c_char, *mut *mut c_char) -> i32,
        data: Db,
        error: *mut *mut c_char,
    ) -> i32;
    fn sqlite3_close(db: Db) -> i32;
}
const JOBS: &str = r#"SELECT COALESCE(i.gameName,u.gameName,e.gameName,g.gameName,c.gameName,'Attività Galaxy'),
CASE WHEN i.jobId IS NOT NULL THEN 'Installazione' WHEN u.jobId IS NOT NULL THEN
CASE WHEN u.isVerifying=1 THEN 'Verifica file' ELSE 'Aggiornamento' END
WHEN e.jobId IS NOT NULL THEN 'Contenuti extra' WHEN c.jobId IS NOT NULL THEN 'Salvataggi'
ELSE 'Operazione in coda' END,
COALESCE(i.downloadProgress,u.downloadProgress,e.downloadProgress,g.downloadProgress,0),
COALESCE(i.downloadSize,u.downloadSize,e.downloadSize,g.downloadSize,0) FROM Jobs j
LEFT JOIN InstallProductJobs i USING(jobId) LEFT JOIN UpdateProductJobs u USING(jobId)
LEFT JOIN ExtrasDownloadJobs e USING(jobId) LEFT JOIN GameActivationJobs g USING(jobId)
LEFT JOIN CloudSavesBackupDownloadJobs c USING(jobId) ORDER BY j.jobOrderIndex"#;
unsafe extern "C" fn row(data: Db, n: i32, cols: *mut *mut c_char, _: *mut *mut c_char) -> i32 {
    if n != 4 || cols.is_null() || data.is_null() {
        return 1;
    }
    let col = |index: usize| {
        let value = *cols.add(index);
        if value.is_null() {
            String::new()
        } else {
            CStr::from_ptr(value).to_string_lossy().into_owned()
        }
    };
    let mut item = Item::new(&col(0), &col(1));
    item.current = col(2).parse().unwrap_or_default();
    item.total = col(3).parse().unwrap_or_default();
    (&mut *(data as *mut Vec<Item>)).push(item);
    0
}
fn program_data() -> PathBuf {
    std::env::var_os("ProgramData")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(r"C:\ProgramData"))
}
fn galaxy() -> Result<Vec<Item>, String> {
    let file = program_data().join(r"GOG.com\Galaxy\storage\jobs.db");
    let path = CString::new(file.to_string_lossy().as_bytes()).map_err(|e| e.to_string())?;
    let mut db = ptr::null_mut();
    let mut items = Vec::<Item>::new();
    let sql = CString::new(JOBS).unwrap();
    let ok = unsafe {
        let open = sqlite3_open_v2(path.as_ptr(), &mut db, 1, ptr::null());
        let res = open == 0
            && sqlite3_exec(
                db,
                sql.as_ptr(),
                row,
                &mut items as *mut _ as Db,
                ptr::null_mut(),
            ) == 0;
        if !db.is_null() {
            sqlite3_close(db);
        }
        res
    };
    if !ok {
        return Err("Coda di Galaxy non leggibile. Controlla il client.".into());
    }
    for name in OFFLINE
        .lock()
        .map_err(|_| "Stato dei file non disponibile")?
        .iter()
    {
        items.push(Item::new(name, "Installer offline"));
    }
    Ok(items)
}
pub(crate) fn read_ps(script: &str) -> Result<String, String> {
    let exe = PathBuf::from(std::env::var_os("SystemRoot").ok_or("Windows non disponibile")?)
        .join(r"System32\WindowsPowerShell\v1.0\powershell.exe");
    let mut child = Command::new(exe)
        .creation_flags(0x08000000)
        .args(["-NoProfile", "-NonInteractive", "-Command", script])
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| e.to_string())?;
    let pipe = child
        .stdout
        .take()
        .ok_or("Lettura della coda non disponibile.")?;
    let reader = std::thread::spawn(move || {
        use std::io::Read;
        let mut data = Vec::new();
        pipe.take(2 * 1024 * 1024)
            .read_to_end(&mut data)
            .map(|_| data)
    });
    let start = Instant::now();
    loop {
        if child.try_wait().map_err(|e| e.to_string())?.is_some() {
            break;
        }
        if start.elapsed() > Duration::from_secs(8) {
            let _ = child.kill();
            let _ = child.wait();
            return Err("Windows non ha risposto in tempo.".into());
        }
        std::thread::sleep(Duration::from_millis(60));
    }
    let status = child.wait().map_err(|e| e.to_string())?;
    if !status.success() {
        return Err("Windows non ha reso disponibile lo stato delle installazioni.".into());
    }
    let data = reader
        .join()
        .map_err(|_| "Lettura della coda interrotta.")?
        .map_err(|e| e.to_string())?;
    Ok(String::from_utf8_lossy(&data).trim().to_owned())
}
fn xbox() -> Result<Vec<Item>, String> {
    serde_json::from_str(&read_ps(include_str!("windows_queue.ps1"))?)
        .map_err(|_| "Stato dei trasferimenti Windows non leggibile.".into())
}
fn epic_item(json: &str) -> Option<Item> {
    let v: serde_json::Value = serde_json::from_str(json.trim_start_matches('\u{feff}')).ok()?;
    if !v["bIsIncompleteInstall"].as_bool()? {
        return None;
    }
    Some(Item::new(
        v["DisplayName"].as_str().unwrap_or("Gioco Epic"),
        "Installazione incompleta",
    ))
}
fn epic() -> Vec<Item> {
    let path = crate::scanners::find_reg_value(
        r"HKLM\SOFTWARE\WOW6432Node\Epic Games\EpicGamesLauncher",
        "AppDataPath",
    )
    .map(PathBuf::from)
    .unwrap_or_else(|| program_data().join(r"Epic\EpicGamesLauncher\Data"))
    .join("Manifests");
    fs::read_dir(path)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.path().extension().is_some_and(|ext| ext == "item"))
        .filter_map(|e| epic_item(&fs::read_to_string(e.path()).ok()?))
        .collect()
}
// Client-specific progress signals, without exporting any text from their logs.
fn signal(id: &str, text: &str) -> Option<Item> {
    for line in text.lines().rev().take(250) {
        let line = line.to_ascii_lowercase();
        if line.contains("download completed")
            || line.contains("stopping game downloads")
            || line.contains("startshutdown")
            || line.contains("phase=[18:cleanup]")
            || line.contains("download canceled")
        {
            break;
        }
        match id {
            "ea" if line.contains("starting install flow:")
                || line.contains("downloader phase update:")
                || line.contains("setting target download rate") =>
            {
                return Some(Item::new("EA App", "Attività di installazione recente"))
            }
            "rockstar" if line.contains("[downloadprogress] dl:") => {
                return Some(Item::new(
                    "Rockstar Games Launcher",
                    "Trasferimento recente",
                ))
            }
            "ubisoft"
                if (line.contains("downloadmanager.cpp")
                    || line.contains("downloadjob.cpp")
                    || line.contains("gamedownload.cpp"))
                    && (line.contains("progress")
                        || line.contains("downloading")
                        || line.contains("installing")) =>
            {
                return Some(Item::new("Ubisoft Connect", "Trasferimento recente"))
            }
            _ => {}
        }
    }
    None
}
fn recent(id: &str) -> Vec<Item> {
    use std::io::{Read, Seek, SeekFrom};
    let path = match id {
        "ea" => program_data().join(r"EA Desktop\Logs\EABackgroundService.log"),
        "rockstar" => dirs::document_dir()
            .unwrap_or_default()
            .join(r"Rockstar Games\Launcher\launcher.log"),
        "ubisoft" => crate::scanners::find_reg_value(
            r"HKLM\SOFTWARE\WOW6432Node\Ubisoft\Launcher",
            "InstallDir",
        )
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(std::env::var_os("ProgramFiles(x86)").unwrap_or_default())
                .join(r"Ubisoft\Ubisoft Game Launcher")
        })
        .join(r"logs\launcher_log.txt"),
        _ => return vec![],
    };
    let read = || -> Option<Item> {
        let mut f = fs::File::open(&path).ok()?;
        let meta = f.metadata().ok()?;
        if meta.modified().ok()?.elapsed().ok()? > Duration::from_secs(60) {
            return None;
        }
        f.seek(SeekFrom::Start(meta.len().saturating_sub(32768)))
            .ok()?;
        let mut buf = vec![];
        f.take(32768).read_to_end(&mut buf).ok()?;
        signal(id, &String::from_utf8_lossy(&buf))
    };
    read().into_iter().collect()
}
fn empty(queue: Result<Vec<Item>, String>) -> Result<bool, String> {
    queue.map(|tasks| tasks.is_empty())
}
pub fn check_idle(id: &str) -> Result<(), String> {
    let clear = match id {
        "gog" => empty(galaxy())?,
        "xbox" => empty(xbox())?,
        "steam" => !crate::steam_downloads::has_work()?,
        "epic" => epic().is_empty(),
        "ea" | "ubisoft" | "rockstar" => recent(id).is_empty(),
        _ => return Err("Client sconosciuto.".into()),
    };
    if clear {
        Ok(())
    } else {
        Err("Download, installazione o verifica rilevata. Il client resta aperto.".into())
    }
}
#[tauri::command]
pub async fn download_queue(id: String) -> Result<Snapshot, String> {
    crate::run_blocking(move||{
        let (source,items,partial)=match id.as_str(){
            "gog"=>("Coda locale Galaxy e installer offline di Nexus",galaxy()?,false),
            "xbox"=>("Microsoft Store e trasferimenti Windows. Possono includere altre app e non coprire tutti i giochi Xbox.",xbox()?,true),
            "epic"=>("Installazioni incomplete registrate nei manifest Epic. Consulta il client per la coda completa.",epic(),true),
            "ea"|"ubisoft"|"rockstar"=>("Segnali recenti dal registro locale. Il client originale mostra la coda completa e i comandi di installazione.",recent(&id),true),
            _=>return Err("Coda non disponibile.".into())
        };
        Ok(Snapshot{source,items,partial})
    }).await
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn protect_active_and_unknown_queues() {
        assert_eq!(empty(Ok(vec![])), Ok(true));
        assert_eq!(
            empty(Ok(vec![Item::new("Prova", "Installazione")])),
            Ok(false)
        );
        assert!(empty(Err("non accessibile".into())).is_err());
        assert!(check_idle("other").is_err());
    }
    #[test]
    fn recent_activity() {
        assert!(signal("ea", "Starting install flow: game").is_some());
        assert!(signal(
            "ea",
            "Starting install flow: game\nDownloader Phase Update: Phase=[18:Cleanup]"
        )
        .is_none());
        assert!(signal(
            "ubisoft",
            "ScheduledTasks.cpp Client patch download completed."
        )
        .is_none());
        assert!(signal("rockstar", "[downloadprogress] Dl: D|0").is_some());
        assert!(signal("rockstar", "[titlemanager] Downloading title list...").is_none());
    }
    #[test]
    fn epic_only_unfinished() {
        assert_eq!(
            epic_item(r#"{"bIsIncompleteInstall":true,"DisplayName":"Test"}"#)
                .unwrap()
                .title,
            "Test"
        );
        assert!(epic_item(r#"{"bIsIncompleteInstall":false}"#).is_none());
        assert!(epic_item("bad").is_none());
    }
}
