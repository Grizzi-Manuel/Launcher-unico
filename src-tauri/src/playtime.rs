use crate::models::Game;
use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};

type Records = HashMap<String, HashMap<String, u64>>;
static RECORDS: OnceLock<Mutex<Records>> = OnceLock::new();

fn records() -> &'static Mutex<Records> {
    RECORDS.get_or_init(|| {
        let path = crate::storage::data_file_path().with_file_name("playtime.json");
        let existing = std::fs::read(path)
            .ok()
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default();
        Mutex::new(existing)
    })
}

pub fn for_profile(profile: &str) -> HashMap<String, u64> {
    records()
        .lock()
        .ok()
        .and_then(|all| all.get(profile).cloned())
        .unwrap_or_default()
}

#[cfg(windows)]
pub use windows::{track, WindowMatcher};

#[cfg(not(windows))]
pub fn track(_game: Game, _profile: String) {}

#[cfg(windows)]
mod windows {
    use super::*;
    use std::collections::HashSet;
    use std::path::{Path, PathBuf};
    use std::time::{Duration, Instant};
    use windows_sys::Win32::Foundation::{CloseHandle, HANDLE, INVALID_HANDLE_VALUE};
    use windows_sys::Win32::Storage::Packaging::Appx::GetApplicationUserModelId;
    use windows_sys::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W,
        TH32CS_SNAPPROCESS,
    };
    use windows_sys::Win32::System::Threading::{
        OpenProcess, QueryFullProcessImageNameW, PROCESS_QUERY_LIMITED_INFORMATION,
    };

    static ACTIVE: OnceLock<Mutex<HashSet<String>>> = OnceLock::new();

    struct Handle(HANDLE);
    impl Drop for Handle {
        fn drop(&mut self) {
            unsafe { CloseHandle(self.0) };
        }
    }

    struct Match {
        app_id: Option<String>,
        exe: Option<PathBuf>,
        directory: Option<PathBuf>,
        roblox: bool,
    }

    fn path_key(path: &Path) -> PathBuf {
        let text = path.to_string_lossy();
        PathBuf::from(
            text.trim_start_matches(r"\\?\")
                .replace('/', "\\")
                .to_lowercase(),
        )
    }

    fn launcher_helper(name: &str) -> bool {
        [
            "launcher",
            "crash",
            "anticheat",
            "installer",
            "unins",
            "updater",
            "redist",
        ]
        .iter()
        .any(|marker| name.contains(marker))
    }

    pub struct WindowMatcher(Match);
    impl WindowMatcher {
        pub fn new(game: &Game) -> Self {
            Self(Match {
                app_id: game
                    .launch_target
                    .strip_prefix("shell:AppsFolder\\")
                    .map(str::to_owned),
                exe: crate::system::shortcut_target(&game.launch_target)
                    .as_deref()
                    .map(path_key),
                directory: game
                    .install_dir
                    .as_deref()
                    .map(Path::new)
                    .filter(|p| {
                        !game.is_custom
                            && p.components().count() > 2
                            && !crate::game_info::is_common_folder(p)
                    })
                    .map(path_key),
                roblox: game.title.eq_ignore_ascii_case("Roblox"),
            })
        }
        pub fn matches(&self, pid: u32) -> bool {
            matches_process(&self.0, pid)
        }
    }

    fn has_process(game: &Match) -> Option<bool> {
        let raw = unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) };
        if raw == INVALID_HANDLE_VALUE {
            return None;
        }
        let snapshot = Handle(raw);
        let mut entry = PROCESSENTRY32W {
            dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32,
            ..Default::default()
        };
        if unsafe { Process32FirstW(snapshot.0, &mut entry) } == 0 {
            return None;
        }
        loop {
            if matches_process(game, entry.th32ProcessID) {
                return Some(true);
            }
            if unsafe { Process32NextW(snapshot.0, &mut entry) } == 0 {
                return Some(false);
            }
        }
    }
    fn matches_process(game: &Match, pid: u32) -> bool {
        let raw = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid) };
        if !raw.is_null() {
            let process = Handle(raw);
            if let Some(expected) = &game.app_id {
                let mut app_id = [0u16; 512];
                let mut length = app_id.len() as u32;
                if unsafe { GetApplicationUserModelId(process.0, &mut length, app_id.as_mut_ptr()) }
                    == 0
                    && String::from_utf16_lossy(&app_id[..length.saturating_sub(1) as usize])
                        .eq_ignore_ascii_case(expected)
                {
                    return true;
                }
            }
            if game.exe.is_some() || game.directory.is_some() || game.roblox {
                let mut path = [0u16; 4096];
                let mut length = path.len() as u32;
                if unsafe {
                    QueryFullProcessImageNameW(process.0, 0, path.as_mut_ptr(), &mut length)
                } != 0
                {
                    let actual = path_key(Path::new(&String::from_utf16_lossy(
                        &path[..length as usize],
                    )));
                    let name = actual
                        .file_name()
                        .and_then(|value| value.to_str())
                        .unwrap_or_default();
                    if (game.roblox
                        && name == "robloxplayerbeta.exe"
                        && actual.to_string_lossy().contains(r"\roblox\"))
                        || game.exe.as_ref() == Some(&actual)
                        || (!launcher_helper(name)
                            && game
                                .directory
                                .as_ref()
                                .is_some_and(|root| actual.starts_with(root)))
                    {
                        return true;
                    }
                }
            }
        }
        false
    }

    fn checkpoint(profile: &str, game: &str, seconds: u64) {
        let Ok(mut all) = records().lock() else {
            return;
        };
        let value = all
            .entry(profile.to_owned())
            .or_default()
            .entry(game.to_owned())
            .or_default();
        *value = value.saturating_add(seconds);
        let path = crate::storage::data_file_path().with_file_name("playtime.json");
        let temp = path.with_extension("tmp");
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        if let Ok(data) = serde_json::to_vec(&*all) {
            let _ = std::fs::write(&temp, data).and_then(|_| std::fs::rename(&temp, &path));
        }
    }

    pub fn track(game: Game, profile: String) {
        if game.launch_target.starts_with("steam://install/")
            || game.title.eq_ignore_ascii_case("Minecraft Launcher")
        {
            return;
        }
        let active = ACTIVE.get_or_init(|| Mutex::new(HashSet::new()));
        if !active
            .lock()
            .is_ok_and(|mut sessions| sessions.insert(game.id.clone()))
        {
            return;
        }
        std::thread::spawn(move || {
            let exe = crate::system::shortcut_target(&game.launch_target).filter(|path| {
                path.extension()
                    .is_some_and(|ext| ext.eq_ignore_ascii_case("exe"))
                    && path.file_name().is_some_and(|name| {
                        !launcher_helper(&name.to_string_lossy().to_lowercase())
                    })
            });
            let root = game.install_dir.as_deref().map(Path::new).filter(|dir| {
                !game.is_custom
                    && dir.is_absolute()
                    && dir.components().count() > 2
                    && !crate::game_info::is_common_folder(dir)
            });
            let matcher = Match {
                app_id: game
                    .launch_target
                    .strip_prefix("shell:AppsFolder\\")
                    .map(str::to_owned),
                exe: exe.as_deref().map(path_key),
                directory: root.map(path_key),
                roblox: game.title.eq_ignore_ascii_case("Roblox"),
            };
            if matcher.exe.is_some()
                || matcher.directory.is_some()
                || matcher.app_id.is_some()
                || matcher.roblox
            {
                let start = Instant::now();
                let mut last_seen: Option<Instant> = None;
                let mut elapsed = Duration::ZERO;
                loop {
                    let now = Instant::now();
                    match has_process(&matcher) {
                        Some(true) => {
                            if let Some(last) = last_seen {
                                elapsed += now.duration_since(last).min(Duration::from_secs(8));
                            }
                            last_seen = Some(now);
                        }
                        Some(false)
                            if last_seen.is_some()
                                || start.elapsed() >= Duration::from_secs(300) =>
                        {
                            break
                        }
                        None if last_seen
                            .map_or(start.elapsed() >= Duration::from_secs(300), |last| {
                                last.elapsed() >= Duration::from_secs(30)
                            }) =>
                        {
                            break
                        }
                        _ => {}
                    }
                    let seconds = elapsed.as_secs();
                    if seconds > 0 {
                        checkpoint(&profile, &game.id, seconds);
                        elapsed -= Duration::from_secs(seconds);
                    }
                    std::thread::sleep(Duration::from_secs(5));
                }
            }
            if let Ok(mut sessions) = active.lock() {
                sessions.remove(&game.id);
            }
        });
    }
}
