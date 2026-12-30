use crate::models::{Game, ScanResult};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

#[cfg(target_os = "windows")]
const CREATE_NO_WINDOW: u32 = 0x08000000;

fn silent_cmd(program: &str) -> Command {
    let mut cmd = Command::new(program);
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    cmd
}

/// Parses Steam VDF/ACF quoted key-value pairs cleanly without extra crates.
fn vdf_tokens(content: &str) -> Vec<String> {
    let mut tokens: Vec<String> = Vec::new();
    let mut chars = content.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '/' && chars.peek() == Some(&'/') {
            for ch in chars.by_ref() {
                if ch == '\n' {
                    break;
                }
            }
            continue;
        }
        if c == '"' {
            let mut buf = String::new();
            while let Some(ch) = chars.next() {
                if ch == '\\' {
                    if let Some(next_ch) = chars.next() {
                        match next_ch {
                            '\\' => buf.push('\\'),
                            '"' => buf.push('"'),
                            'n' => buf.push('\n'),
                            't' => buf.push('\t'),
                            other => buf.push(other),
                        }
                    }
                } else if ch == '"' {
                    break;
                } else {
                    buf.push(ch);
                }
            }
            tokens.push(buf);
        } else if c == '{' || c == '}' {
            tokens.push(c.to_string());
        }
    }

    tokens
}

fn parse_vdf_pairs(content: &str) -> Vec<(String, String)> {
    let tokens = vdf_tokens(content);
    let mut pairs = Vec::new();
    let mut i = 0;
    while i + 1 < tokens.len() {
        let key = &tokens[i];
        let val = &tokens[i + 1];
        if key != "{" && key != "}" && val != "{" && val != "}" {
            pairs.push((key.clone(), val.clone()));
            i += 2;
        } else {
            i += 1;
        }
    }
    pairs
}

pub(crate) fn vdf_values(content: &str, mut visit: impl FnMut(&[&str], &str, &str)) {
    let tokens = vdf_tokens(content);
    let mut parents = Vec::new();
    let mut index = 0;
    while let Some(key) = tokens.get(index).map(String::as_str) {
        if key == "}" {
            parents.pop();
            index += 1;
            continue;
        }
        let Some(value) = tokens.get(index + 1).map(String::as_str) else { break };
        if value == "{" {
            parents.push(key);
        } else {
            visit(&parents, key, value);
        }
        index += 2;
    }
}

pub(crate) fn steam_playtime() -> HashMap<String, u64> {
    let mut seconds = HashMap::new();
    let Some(root) = detect_steam_root() else { return seconds };
    let active = find_reg_value(r"HKCU\Software\Valve\Steam\ActiveProcess", "ActiveUser")
        .and_then(|value| {
            value.strip_prefix("0x").and_then(|hex| u32::from_str_radix(hex, 16).ok())
                .or_else(|| value.parse::<u32>().ok())
        }).filter(|id| *id != 0);
    let account = active.or_else(|| {
        let users = fs::read_to_string(root.join("config/loginusers.vdf")).ok()?;
        let mut recent = None;
        vdf_values(&users, |parents, field, value| {
            if field.eq_ignore_ascii_case("MostRecent") && value == "1" {
                recent = parents.last().and_then(|id| id.parse::<u64>().ok())
                    .and_then(|id| id.checked_sub(76_561_197_960_265_728))
                    .and_then(|id| u32::try_from(id).ok());
            }
        });
        recent
    });
    let Some(account) = account else { return seconds };
    let Ok(data) = fs::read_to_string(root.join("userdata").join(account.to_string()).join("config/localconfig.vdf")) else { return seconds };
    vdf_values(&data, |parents, field, value| {
        if let [.., steam, apps, id] = parents {
            if steam.eq_ignore_ascii_case("Steam") && apps.eq_ignore_ascii_case("apps") && field.eq_ignore_ascii_case("Playtime")
                && id.bytes().all(|byte| byte.is_ascii_digit()) {
                if let Ok(minutes) = value.parse::<u64>() {
                    seconds.insert(format!("steam:{id}"), minutes.saturating_mul(60));
                }
            }
        }
    });
    seconds
}

pub(crate) fn find_reg_value(key: &str, value_name: &str) -> Option<String> {
    #[cfg(not(target_os = "windows"))]
    {
        let _ = (key, value_name);
        return None;
    }
    #[cfg(target_os = "windows")]
    {
        let out = silent_cmd("reg")
            .args(["query", key, "/v", value_name])
            .output()
            .ok()?;
        if !out.status.success() {
            return None;
        }
        let text = String::from_utf8_lossy(&out.stdout);
        for line in text.lines() {
            let trimmed = line.trim();
            if trimmed.to_lowercase().starts_with(&value_name.to_lowercase()) {
                // Format: ValueName    REG_SZ    ValueData
                if let Some(idx) = trimmed.find("REG_") {
                    let after = &trimmed[idx..];
                    let parts: Vec<&str> = after.splitn(2, char::is_whitespace).collect();
                    if parts.len() == 2 {
                        let val = parts[1].trim().to_string();
                        if !val.is_empty() {
                            return Some(val);
                        }
                    }
                }
            }
        }
        None
    }
}

pub(crate) fn detect_steam_root() -> Option<PathBuf> {
    let registry_keys = [
        (r"HKCU\Software\Valve\Steam", "SteamPath"),
        (r"HKLM\SOFTWARE\WOW6432Node\Valve\Steam", "InstallPath"),
        (r"HKLM\SOFTWARE\Valve\Steam", "InstallPath"),
    ];
    for c in registry_keys.into_iter().filter_map(|(key, value)| find_reg_value(key, value)) {
        let p = PathBuf::from(c.replace('/', "\\"));
        if p.join("steamapps").exists() {
            return Some(p);
        }
    }

    let fallback_paths = [
        r"C:\Program Files (x86)\Steam",
        r"C:\Program Files\Steam",
        r"D:\Steam",
        r"D:\Program Files (x86)\Steam",
        r"E:\Steam",
        r"F:\Steam",
    ];
    for fp in fallback_paths {
        let p = PathBuf::from(fp);
        if p.join("steamapps").exists() {
            return Some(p);
        }
    }
    None
}

fn find_local_steam_art(steam_root: &Path, appid: &str) -> (Option<String>, Option<String>) {
    let cache = steam_root.join("appcache").join("librarycache");
    let cover_candidates = [
        cache.join(appid).join("library_header.jpg"),
        cache.join(appid).join("header.jpg"),
        cache.join(format!("{appid}_header.jpg")),
        cache.join(appid).join("library_600x900.jpg"),
        cache.join(format!("{appid}_library_600x900.jpg")),
    ];
    let hero_candidates = [
        cache.join(appid).join("library_hero_2x.jpg"),
        cache.join(appid).join("library_hero.jpg"),
        cache.join(format!("{appid}_library_hero.jpg")),
    ];
    let local_cover = cover_candidates
        .into_iter()
        .find(|p| p.is_file())
        .map(|p| p.to_string_lossy().to_string());
    let local_hero = hero_candidates
        .into_iter()
        .find(|p| p.is_file())
        .map(|p| p.to_string_lossy().to_string());
    (local_cover, local_hero)
}

pub(crate) fn steam_libraries(steam_root: &Path) -> Vec<PathBuf> {
    let mut libraries = vec![steam_root.to_path_buf()];
    let lib_vdf = steam_root.join("steamapps").join("libraryfolders.vdf");
    if let Ok(content) = fs::read_to_string(&lib_vdf) {
        for (k, v) in parse_vdf_pairs(&content) {
            if k.eq_ignore_ascii_case("path") {
                let p = PathBuf::from(v.replace('/', "\\"));
                if p.join("steamapps").exists() && !libraries.iter().any(|x| x.eq_ignore_ascii_case(&p)) {
                    libraries.push(p);
                }
            }
        }
    }
    libraries
}

pub fn scan_steam_games() -> (Vec<Game>, Option<String>) {
    let Some(steam_root) = detect_steam_root() else {
        return (Vec::new(), None);
    };

    let mut seen_ids = HashSet::new();
    let mut games = Vec::new();
    let skip_appids: HashSet<&str> = ["228980", "1070560", "1391110", "1628350"].into_iter().collect();

    for lib in steam_libraries(&steam_root) {
        let steamapps = lib.join("steamapps");
        let Ok(entries) = fs::read_dir(&steamapps) else { continue };
        for entry in entries.flatten() {
            let file_name = entry.file_name().to_string_lossy().to_string();
            if !(file_name.starts_with("appmanifest_") && file_name.ends_with(".acf")) {
                continue;
            }
            let Ok(content) = fs::read_to_string(entry.path()) else { continue };
            let pairs = parse_vdf_pairs(&content);
            let mut appid = String::new();
            let mut name = String::new();
            let mut installdir = String::new();
            let mut size_bytes: Option<u64> = None;
            let mut last_played: Option<i64> = None;
            let mut state_flags: Option<u32> = None;

            for (k, v) in pairs {
                match k.to_lowercase().as_str() {
                    "appid" => appid = v,
                    "name" => name = v,
                    "installdir" => installdir = v,
                    "sizeondisk" => size_bytes = v.parse::<u64>().ok(),
                    "stateflags" => state_flags = v.parse::<u32>().ok(),
                    "lastplayed" => {
                        if let Ok(ts) = v.parse::<i64>() {
                            if ts > 0 {
                                last_played = Some(ts);
                            }
                        }
                    }
                    _ => {}
                }
            }

            if let Some(flags) = state_flags {
                // Bit 4 = StateFullyInstalled
                if flags & 4 == 0 {
                    continue;
                }
            }
            if appid.is_empty() || name.is_empty() {
                continue;
            }
            if skip_appids.contains(appid.as_str()) {
                continue;
            }
            let lower_name = name.to_lowercase();
            if lower_name.contains("proton ")
                || lower_name.contains("steam linux runtime")
                || lower_name.contains("redistributables")
                || lower_name.contains("soundtrack")
            {
                continue;
            }
            if !seen_ids.insert(appid.clone()) {
                continue;
            }

            let full_install = if installdir.is_empty() {
                None
            } else {
                Some(steamapps.join("common").join(installdir).to_string_lossy().to_string())
            };

            let (local_cover, local_hero) = find_local_steam_art(&steam_root, &appid);

            games.push(Game {
                id: format!("steam:{appid}"),
                title: name,
                platform: "steam".to_string(),
                launch_target: format!("steam://rungameid/{appid}"),
                launch_args: None,
                install_dir: full_install,
                external_id: Some(appid.clone()),
                cover_url: Some(format!("https://cdn.cloudflare.steamstatic.com/steam/apps/{appid}/header.jpg")),
                hero_url: Some(format!("https://cdn.cloudflare.steamstatic.com/steam/apps/{appid}/library_hero.jpg")),
                logo_url: Some(format!("https://cdn.cloudflare.steamstatic.com/steam/apps/{appid}/logo.png")),
                local_cover_path: local_cover,
                local_hero_path: local_hero,
                size_bytes,
                last_played_ts: last_played,
                play_count: 0,
                is_custom: false,
                genre: None,
            });
        }
    }

    (games, None)
}

trait PathEqIgnoreCase {
    fn eq_ignore_ascii_case(&self, other: &Path) -> bool;
}

impl PathEqIgnoreCase for PathBuf {
    fn eq_ignore_ascii_case(&self, other: &Path) -> bool {
        self.to_string_lossy()
            .to_lowercase()
            .trim_end_matches('\\')
            == other
                .to_string_lossy()
                .to_lowercase()
                .trim_end_matches('\\')
    }
}

pub fn scan_epic_games() -> (Vec<Game>, Option<String>) {
    let program_data = std::env::var("PROGRAMDATA").unwrap_or_else(|_| r"C:\ProgramData".to_string());
    // Percorso scelto da Epic (registro), altrimenti quello predefinito
    let from_reg = find_reg_value(r"HKLM\SOFTWARE\WOW6432Node\Epic Games\EpicGamesLauncher", "AppDataPath")
        .map(|p| PathBuf::from(p).join("Manifests"))
        .filter(|p| p.exists());
    let default_dir = PathBuf::from(&program_data)
        .join("Epic")
        .join("EpicGamesLauncher")
        .join("Data")
        .join("Manifests");
    let manifests_dir = from_reg.unwrap_or(default_dir);

    let mut games = Vec::new();
    let mut seen = HashSet::new();

    for entry in fs::read_dir(&manifests_dir).into_iter().flatten().flatten() {
        let p = entry.path();
        if p.extension().and_then(|e| e.to_str()) != Some("item") {
            continue;
        }
        let Ok(content) = fs::read_to_string(&p) else { continue };
        let Ok(v) = serde_json::from_str::<serde_json::Value>(content.trim_start_matches('\u{feff}')) else { continue };

        if v.get("bIsIncompleteInstall").and_then(|x| x.as_bool()).unwrap_or(false) {
            continue;
        }
        let app_name = v.get("AppName").and_then(|x| x.as_str()).unwrap_or("").trim();
        let title = v.get("DisplayName").and_then(|x| x.as_str()).unwrap_or("").trim();
        let ns = v.get("CatalogNamespace").and_then(|x| x.as_str()).unwrap_or("").trim();
        let item_id = v.get("CatalogItemId").and_then(|x| x.as_str()).unwrap_or("").trim();
        let install_loc = v.get("InstallLocation").and_then(|x| x.as_str()).unwrap_or("").trim();
        let size_bytes = v.get("InstallSize").and_then(|x| x.as_u64());

        if app_name.is_empty() || title.is_empty() || app_name.starts_with("UE_") {
            continue;
        }
        let lower_title = title.to_lowercase();
        if lower_title.contains("unreal engine") || lower_title.contains("epic online services") {
            continue;
        }
        if !seen.insert(app_name.to_string()) {
            continue;
        }

        let launch_target = if !ns.is_empty() && !item_id.is_empty() {
            format!("com.epicgames.launcher://apps/{ns}%3A{item_id}%3A{app_name}?action=launch&silent=true")
        } else if let Some(exe) = v.get("LaunchExecutable").and_then(|x| x.as_str()) {
            PathBuf::from(install_loc).join(exe).to_string_lossy().to_string()
        } else {
            continue;
        };

        games.push(Game {
            id: format!("epic:{app_name}"),
            title: title.to_string(),
            platform: "epic".to_string(),
            launch_target,
            launch_args: None,
            install_dir: if install_loc.is_empty() { None } else { Some(install_loc.to_string()) },
            external_id: Some(app_name.to_string()),
            cover_url: None,
            hero_url: None,
            logo_url: None,
            local_cover_path: None,
            local_hero_path: None,
            size_bytes,
            last_played_ts: None,
            play_count: 0,
            is_custom: false,
            genre: None,
        });
    }

    // Seconda fonte: elenco delle installazioni, utile se mancano i manifest
    let dat = PathBuf::from(&program_data).join("Epic").join("UnrealEngineLauncher").join("LauncherInstalled.dat");
    let list = fs::read_to_string(dat)
        .ok()
        .and_then(|c| serde_json::from_str::<serde_json::Value>(c.trim_start_matches('\u{feff}')).ok())
        .and_then(|v| v.get("InstallationList").and_then(|l| l.as_array().cloned()))
        .unwrap_or_default();
    for v in list {
        let text = |k: &str| v.get(k).and_then(|x| x.as_str()).unwrap_or("").to_string();
        let (app, dir, ns, item) = (text("AppName"), text("InstallLocation"), text("NamespaceId"), text("ItemId"));
        let Some(title) = Path::new(&dir).file_name().map(|n| n.to_string_lossy().to_string()) else { continue };
        if app.is_empty() || app.starts_with("UE_") || ns == "ue" || !Path::new(&dir).exists() || !seen.insert(app.clone()) {
            continue;
        }
        let id = if ns.is_empty() || item.is_empty() { app.clone() } else { format!("{ns}%3A{item}%3A{app}") };
        games.push(Game {
            id: format!("epic:{app}"),
            title,
            platform: "epic".to_string(),
            launch_target: format!("com.epicgames.launcher://apps/{id}?action=launch&silent=true"),
            launch_args: None,
            install_dir: Some(dir),
            external_id: Some(app),
            cover_url: None,
            hero_url: None,
            logo_url: None,
            local_cover_path: None,
            local_hero_path: None,
            size_bytes: None,
            last_played_ts: None,
            play_count: 0,
            is_custom: false,
            genre: None,
        });
    }

    // Terza fonte: cartelle dei giochi su tutti i dischi (riconosciute da .egstore)
    for drive in 'C'..='Z' {
        for root in ["", "Epic Games", "Program Files", "Program Files\\Epic Games", "Program Files (x86)",
                     "Program Files (x86)\\Epic Games", "Games", "Games\\Epic Games", "Giochi", "Giochi\\Epic Games"] {
            let base = PathBuf::from(format!("{drive}:\\")).join(root);
            for dir in fs::read_dir(base).into_iter().flatten().flatten().map(|e| e.path()) {
                for file in fs::read_dir(dir.join(".egstore")).into_iter().flatten().flatten().map(|e| e.path()) {
                    if file.extension().and_then(|e| e.to_str()) != Some("mancpn") {
                        continue;
                    }
                    let Some(v) = fs::read_to_string(&file)
                        .ok()
                        .and_then(|c| serde_json::from_str::<serde_json::Value>(c.trim_start_matches('\u{feff}')).ok())
                    else { continue };
                    let text = |k: &str| v.get(k).and_then(|x| x.as_str()).unwrap_or("").to_string();
                    let (app, ns, item) = (text("AppName"), text("CatalogNamespace"), text("CatalogItemId"));
                    if app.is_empty() || app.starts_with("UE_") || ns == "ue" || !seen.insert(app.clone()) {
                        continue;
                    }
                    let Some(title) = dir.file_name().map(|n| n.to_string_lossy().to_string()) else { continue };
                    let id = if ns.is_empty() || item.is_empty() { app.clone() } else { format!("{ns}%3A{item}%3A{app}") };
                    games.push(Game {
                        id: format!("epic:{app}"),
                        title,
                        platform: "epic".to_string(),
                        launch_target: format!("com.epicgames.launcher://apps/{id}?action=launch&silent=true"),
                        launch_args: None,
                        install_dir: Some(dir.to_string_lossy().to_string()),
                        external_id: Some(app),
                        cover_url: None,
                        hero_url: None,
                        logo_url: None,
                        local_cover_path: None,
                        local_hero_path: None,
                        size_bytes: None,
                        last_played_ts: None,
                        play_count: 0,
                        is_custom: false,
                        genre: None,
                    });
                }
            }
        }
    }

    // Terza fonte: cartelle dei giochi su tutti i dischi (riconosciute da .egstore)
    let dirs = ('C'..='Z').flat_map(|d| {
        [format!(r"{d}:\Program Files\Epic Games"), format!(r"{d}:\Epic Games")]
    });
    for root in dirs {
        for folder in fs::read_dir(root).into_iter().flatten().flatten() {
            let dir = folder.path();
            let store = dir.join(".egstore");
            if !store.is_dir() {
                continue;
            }
            let title = folder.file_name().to_string_lossy().to_string();
            let info = fs::read_dir(&store)
                .into_iter()
                .flatten()
                .flatten()
                .map(|f| f.path())
                .find(|p| p.extension().is_some_and(|e| e == "mancpn"))
                .and_then(|p| fs::read_to_string(p).ok())
                .and_then(|c| serde_json::from_str::<serde_json::Value>(c.trim_start_matches('\u{feff}')).ok())
                .unwrap_or_default();
            let text = |k: &str| info.get(k).and_then(|x| x.as_str()).unwrap_or("").to_string();
            let (mut app, ns, item) = (text("AppName"), text("CatalogNamespace"), text("CatalogItemId"));
            if app.is_empty() {
                app = title.clone();
            }
            let install = dir.to_string_lossy().to_string();
            let already = games.iter().any(|g| {
                g.install_dir.as_deref().is_some_and(|d| d.replace('/', "\\").eq_ignore_ascii_case(&install))
            });
            if already || app.starts_with("UE_") || !seen.insert(app.clone()) {
                continue;
            }
            let id = if ns.is_empty() || item.is_empty() { app.clone() } else { format!("{ns}%3A{item}%3A{app}") };
            games.push(Game {
                id: format!("epic:{app}"),
                title,
                platform: "epic".to_string(),
                launch_target: format!("com.epicgames.launcher://apps/{id}?action=launch&silent=true"),
                launch_args: None,
                install_dir: Some(install),
                external_id: Some(app),
                cover_url: None,
                hero_url: None,
                logo_url: None,
                local_cover_path: None,
                local_hero_path: None,
                size_bytes: None,
                last_played_ts: None,
                play_count: 0,
                is_custom: false,
                genre: None,
            });
        }
    }

    let note = games.is_empty().then(|| "Nessun gioco Epic trovato.".to_string());
    (games, note)
}

pub fn scan_gog_games() -> Vec<Game> {
    #[cfg(not(target_os = "windows"))]
    {
        return Vec::new();
    }
    #[cfg(target_os = "windows")]
    {
        let ps = r#"
[Console]::OutputEncoding = [System.Text.Encoding]::UTF8
$roots = @('HKLM:\SOFTWARE\WOW6432Node\GOG.com\Games', 'HKLM:\SOFTWARE\GOG.com\Games')
$list = @()
foreach ($r in $roots) {
  if (Test-Path $r) {
    Get-ChildItem $r -ErrorAction SilentlyContinue | ForEach-Object {
      $p = Get-ItemProperty $_.PSPath -ErrorAction SilentlyContinue
      if ($p -and $p.gameName -and $p.exe) {
        $list += [PSCustomObject]@{
          id = [string]$p.gameID
          title = [string]$p.gameName
          exe = [string]$p.exe
          path = [string]$p.path
          args = [string]$p.launchParam
        }
      }
    }
  }
}
@($list) | ConvertTo-Json -Compress
"#;
        let Ok(out) = silent_cmd("powershell")
            .args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-Command", ps])
            .output()
        else {
            return Vec::new();
        };
        if !out.status.success() {
            return Vec::new();
        }
        let raw = String::from_utf8_lossy(&out.stdout).trim().to_string();
        if raw.is_empty() {
            return Vec::new();
        }
        let val: serde_json::Value = match serde_json::from_str(&raw) {
            Ok(v) => v,
            Err(_) => return Vec::new(),
        };
        let arr = match val {
            serde_json::Value::Array(a) => a,
            obj @ serde_json::Value::Object(_) => vec![obj],
            _ => return Vec::new(),
        };
        let mut seen = HashSet::new();
        let mut games = Vec::new();
        for item in arr {
            let gid = item.get("id").and_then(|x| x.as_str()).unwrap_or("").trim();
            let title = item.get("title").and_then(|x| x.as_str()).unwrap_or("").trim();
            let exe = item.get("exe").and_then(|x| x.as_str()).unwrap_or("").trim();
            let path = item.get("path").and_then(|x| x.as_str()).unwrap_or("").trim();
            let args = item.get("args").and_then(|x| x.as_str()).unwrap_or("").trim();
            if title.is_empty() || exe.is_empty() {
                continue;
            }
            let key = if gid.is_empty() { title.to_lowercase() } else { gid.to_string() };
            if !seen.insert(key.clone()) {
                continue;
            }
            games.push(Game {
                id: format!("gog:{key}"),
                title: title.to_string(),
                platform: "gog".to_string(),
                launch_target: exe.to_string(),
                launch_args: if args.is_empty() { None } else { Some(args.to_string()) },
                install_dir: if path.is_empty() { None } else { Some(path.to_string()) },
                external_id: if gid.is_empty() { None } else { Some(gid.to_string()) },
                cover_url: None,
                hero_url: None,
                logo_url: None,
                local_cover_path: None,
                local_hero_path: None,
                size_bytes: None,
                last_played_ts: None,
                play_count: 0,
                is_custom: false,
                genre: None,
            });
        }
        games
    }
}

pub fn scan_xbox_games() -> (Vec<Game>, Option<String>) {
    #[cfg(not(target_os = "windows"))]
    {
        return (Vec::new(), None);
    }
    #[cfg(target_os = "windows")]
    {
        let ps = r#"
[Console]::OutputEncoding = [System.Text.Encoding]::UTF8
$results = @()
$seen = @{}

try {
  $startApps = Get-StartApps -ErrorAction SilentlyContinue
  $pkgMap = @{}
  Get-AppxPackage -PackageTypeFilter Main -ErrorAction SilentlyContinue | ForEach-Object {
    if ($_.PackageFamilyName) {
      $pkgMap[$_.PackageFamilyName.ToLower()] = $_
    }
  }

  $excludeNames = @('Xbox','Microsoft Store','Gaming Services','Xbox Console Companion','Xbox Game Bar','Game Bar','Feedback Hub','Get Help','Solitaire & Casual Games')
  foreach ($app in $startApps) {
    $aumid = [string]$app.AppID
    $name = [string]$app.Name
    if (-not $aumid -or -not $name -or -not $aumid.Contains('!')) { continue }
    $pfn = $aumid.Split('!')[0].ToLower()
    if (-not $pkgMap.ContainsKey($pfn)) { continue }
    $pkg = $pkgMap[$pfn]
    $loc = [string]$pkg.InstallLocation
    if (-not $loc) { continue }

    $isXboxFolder = $loc -match '\\XboxGames\\'
    $cfgPath1 = Join-Path $loc 'MicrosoftGame.config'
    $cfgPath2 = Join-Path $loc 'Content\MicrosoftGame.config'
    $hasGameCfg = (Test-Path $cfgPath1) -or (Test-Path $cfgPath2)

    if (-not ($isXboxFolder -or $hasGameCfg -or $name -eq "Minecraft Launcher")) { continue }
    if ($excludeNames -contains $name) { continue }
    if ($seen.ContainsKey($aumid)) { continue }
    $seen[$aumid] = $true
    $visual = $null
    try {
      $manifest = Get-AppxPackageManifest -Package $pkg.PackageFullName -ErrorAction Stop
      $appId = $aumid.Split('!')[1]
      $appElement = @($manifest.Package.Applications.Application) | Where-Object Id -eq $appId | Select-Object -First 1
      if ($appElement) { $visual = $appElement.SelectSingleNode("*[local-name()='VisualElements']") }
    } catch {}
    $tile = if ($visual) { [string]$visual.GetAttribute('Square150x150Logo') } else { '' }
    $wide = if ($visual) { $visual.SelectSingleNode("*[local-name()='DefaultTile']") } else { $null }

    $results += [PSCustomObject]@{
      title = $name
      aumid = $aumid
      installDir = $loc
      artRoot = $loc
      cover = $tile
      hero = if ($wide) { [string]$wide.GetAttribute('Wide310x150Logo') } else { '' }
    }
  }
} catch {}

# Fallback scan of X:\XboxGames folders with MicrosoftGame.config
$drives = Get-PSDrive -PSProvider FileSystem -ErrorAction SilentlyContinue | Select-Object -ExpandProperty Root
foreach ($d in $drives) {
  $xg = Join-Path $d 'XboxGames'
  if (-not (Test-Path $xg)) { continue }
  Get-ChildItem $xg -Directory -ErrorAction SilentlyContinue | ForEach-Object {
    $dir = $_.FullName
    $cfg = Join-Path $dir 'Content\MicrosoftGame.config'
    if (-not (Test-Path $cfg)) { $cfg = Join-Path $dir 'MicrosoftGame.config' }
    if (-not (Test-Path $cfg)) { return }
    try {
      [xml]$xml = Get-Content $cfg -Raw -ErrorAction Stop
      $disp = $xml.Game.ShellVisuals.DefaultDisplayName
      if (-not $disp) { $disp = $_.Name }
      if ($disp -like 'ms-resource:*') { $disp = $_.Name }
      $idName = $xml.Game.Identity.Name
      $exe = $null
      if ($xml.Game.ExecutableList.Executable) {
        $firstExe = @($xml.Game.ExecutableList.Executable)[0]
        $exe = $firstExe.Name
      }
      $alreadyTitle = $false
      foreach ($r in $results) { if ($r.title -eq $disp) { $alreadyTitle = $true } }
      if ($alreadyTitle) { return }
      $exeFull = if ($exe) { Join-Path (Split-Path $cfg -Parent) $exe } else { '' }
      $key = if ($idName) { [string]$idName } else { [string]$_.Name }
      $results += [PSCustomObject]@{
        title = [string]$disp
        aumid = ''
        fallbackId = $key
        exePath = [string]$exeFull
        installDir = [string]$dir
        artRoot = Split-Path $cfg -Parent
        cover = [string]$xml.Game.ShellVisuals.Square150x150Logo
        hero = [string]$xml.Game.ShellVisuals.SplashScreenImage
      }
    } catch {}
  }
}

@($results) | ConvertTo-Json -Compress
"#;
        let Ok(out) = silent_cmd("powershell")
            .args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-Command", ps])
            .output()
        else {
            return (Vec::new(), Some("Scansione Xbox / Game Pass non riuscita.".to_string()));
        };
        if !out.status.success() {
            return (Vec::new(), Some("Scansione Xbox non riuscita.".into()));
        }
        let raw = String::from_utf8_lossy(&out.stdout).trim().to_string();
        if raw.is_empty() {
            return (Vec::new(), None);
        }
        let val: serde_json::Value = match serde_json::from_str(&raw) {
            Ok(v) => v,
            Err(_) => return (Vec::new(), Some("Elenco Xbox non leggibile.".into())),
        };
        let arr = match val {
            serde_json::Value::Array(a) => a,
            obj @ serde_json::Value::Object(_) => vec![obj],
            _ => return (Vec::new(), None),
        };

        let mut games = Vec::new();
        let mut seen = HashSet::new();
        for item in arr {
            let title = item.get("title").and_then(|x| x.as_str()).unwrap_or("").trim();
            let aumid = item.get("aumid").and_then(|x| x.as_str()).unwrap_or("").trim();
            let exe_path = item.get("exePath").and_then(|x| x.as_str()).unwrap_or("").trim();
            let install_dir = item.get("installDir").and_then(|x| x.as_str()).unwrap_or("").trim();
            let fallback_id = item.get("fallbackId").and_then(|x| x.as_str()).unwrap_or("").trim();

            if title.is_empty() {
                continue;
            }
            let (id_suffix, launch_target) = if !aumid.is_empty() {
                (aumid.to_string(), format!("shell:AppsFolder\\{aumid}"))
            } else if !exe_path.is_empty() && Path::new(exe_path).exists() {
                (
                    if fallback_id.is_empty() { title.to_lowercase() } else { fallback_id.to_string() },
                    exe_path.to_string(),
                )
            } else {
                continue;
            };
            if !seen.insert(id_suffix.clone()) {
                continue;
            }
            let image = |key| {
                let root = Path::new(item.get("artRoot")?.as_str()?);
                let relative = item.get(key)?.as_str()?;
                crate::game_info::package_asset(root, relative)
            };

            games.push(Game {
                id: format!("xbox:{id_suffix}"),
                title: title.to_string(),
                platform: "xbox".to_string(),
                launch_target,
                launch_args: None,
                install_dir: if install_dir.is_empty() { None } else { Some(install_dir.to_string()) },
                external_id: Some(id_suffix),
                cover_url: None,
                hero_url: None,
                logo_url: None,
                local_cover_path: image("cover"),
                local_hero_path: image("hero"),
                size_bytes: None,
                last_played_ts: None,
                play_count: 0,
                is_custom: false,
                genre: None,
            });
        }
        (games, None)
    }
}

pub fn scan_all() -> ScanResult {
    let mut warnings = Vec::new();
    let (steam, w1) = scan_steam_games();
    if let Some(w) = w1 { warnings.push(w); }
    let (epic, w2) = scan_epic_games();
    if let Some(w) = w2 { warnings.push(w); }
    let (xbox, w3) = scan_xbox_games();
    if let Some(w) = w3 { warnings.push(w); }
    let gog = scan_gog_games();

    let mut all = Vec::new();
    all.extend(steam);
    all.extend(epic);
    all.extend(xbox);
    all.extend(gog);
    all.extend(scan_other_games());
    for game in &mut all {
        crate::game_info::installed_art(game);
    }
    all.sort_by(|a, b| a.title.to_lowercase().cmp(&b.title.to_lowercase()));

    ScanResult {
        nexus_direct_launch: all.iter().filter(|game| can_launch_in_nexus(game))
            .map(|game| game.id.clone()).collect(),
        games: all,
        warnings,
        steam_playtime: steam_playtime(),
    }
}

fn valid_token(s: &str) -> bool {
    !s.is_empty() && s.bytes().all(|c| c.is_ascii_alphanumeric() || b"._-!".contains(&c))
}

pub(crate) fn can_launch_in_nexus(game: &Game) -> bool {
    let target = &game.launch_target;
    match game.platform.as_str() {
        "steam" => return target.strip_prefix("steam://rungameid/").is_some_and(|id| id.parse::<u32>().is_ok()),
        "ubisoft" => return target.strip_prefix("uplay://launch/").and_then(|s| s.strip_suffix("/0"))
            .is_some_and(|id| id.parse::<u32>().is_ok()),
        "epic" if target.starts_with("com.epicgames.launcher://") => {
            return target.strip_prefix("com.epicgames.launcher://apps/").and_then(|v| v.strip_suffix("?action=launch&silent=true"))
                .is_some_and(|v| v.split("%3A").all(valid_token));
        }
        "xbox" if target.starts_with("shell:") => return target.strip_prefix(r"shell:AppsFolder\")
            .is_some_and(|v| v.contains('!') && valid_token(v)),
        "gog" | "xbox" | "epic" | "ea" | "rockstar" => {}
        _ => return false,
    }
    let Ok(path) = fs::canonicalize(target) else { return false };
    let Some(directory) = game.install_dir.as_deref().and_then(|d|fs::canonicalize(d).ok()) else {return false};
    path.starts_with(directory) && path.is_file()
        && path.extension().is_some_and(|ext| ext.eq_ignore_ascii_case("exe"))
        && path.file_name().is_some_and(|name| !name.eq_ignore_ascii_case("GalaxyClient.exe"))
}

// Only trust the ID from the UI. Re-resolve the launch route from local records.
pub(crate) fn local_launcher_game(id: &str) -> Option<Game> {
    let games = match id.split_once(':')?.0 {
        "steam" => scan_steam_games().0,
        "epic" => scan_epic_games().0,
        "xbox" => scan_xbox_games().0,
        "gog" => scan_gog_games(),
        "ea" | "rockstar" | "ubisoft" => scan_other_games(),
        _ => return None,
    };
    games.into_iter().find(|game| game.id == id && can_launch_in_nexus(game))
}

/// Sottochiavi dirette di una chiave di registro
fn reg_subkeys(key: &str) -> Vec<String> {
    let out = silent_cmd("reg").args(["query", key]).output();
    let text = out.map(|o| String::from_utf8_lossy(&o.stdout).to_string()).unwrap_or_default();
    text.lines()
        .filter(|l| l.starts_with("HKEY_"))
        .filter_map(|l| l.trim().rsplit('\\').next().map(str::to_string))
        .filter(|name| !key.ends_with(name.as_str()))
        .collect()
}

/// L'eseguibile più grande della cartella (di norma è il gioco)
fn main_exe(dir: &Path, depth: u8) -> Option<(u64, PathBuf)> {
    let mut best: Option<(u64, PathBuf)> = None;
    for entry in fs::read_dir(dir).into_iter().flatten().flatten() {
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().to_lowercase();
        if ["installer", "redist", "setup", "crash", "unins", "cleanup", "touchup", "anticheat", "_trial", "updater", "diagnostic", "repair"].iter().any(|w| name.contains(w)) {
            continue;
        }
        let found = if path.is_dir() {
            if depth == 0 { None } else { main_exe(&path, depth - 1) }
        } else if name.ends_with(".exe") {
            entry.metadata().ok().map(|m| (m.len(), path))
        } else {
            None
        };
        if let Some(f) = found {
            if best.as_ref().map_or(true, |b| f.0 > b.0) {
                best = Some(f);
            }
        }
    }
    best
}

/// Giochi di EA app, Ubisoft Connect e Rockstar, letti dal registro di Windows
pub fn scan_other_games() -> Vec<Game> {
    let sources = [
        ("ubisoft", r"HKLM\SOFTWARE\WOW6432Node\Ubisoft\Launcher\Installs", "InstallDir"),
        ("ea", r"HKLM\SOFTWARE\WOW6432Node\EA Games", "Install Dir"),
        ("rockstar", r"HKLM\SOFTWARE\WOW6432Node\Rockstar Games", "InstallFolder"),
    ];
    let mut games = Vec::new();
    for (platform, root, value) in sources {
        for sub in reg_subkeys(root) {
            let Some(raw) = find_reg_value(&format!(r"{root}\{sub}"), value) else { continue };
            let dir = raw.replace('/', "\\").trim_end_matches('\\').to_string();
            let lower = dir.to_lowercase();
            // copie comprate su Steam o Epic: compaiono già lì
            if !Path::new(&dir).is_dir() || lower.contains("steamapps") || lower.contains("epic games")
                || sub.eq_ignore_ascii_case("Launcher") || sub.contains("Social Club") {
                continue;
            }
            // Ubisoft usa numeri come chiave: il titolo è il nome della cartella
            let title = if platform == "ubisoft" {
                Path::new(&dir).file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_else(|| sub.clone())
            } else {
                sub.clone()
            };
            let launch_target = if platform == "ubisoft" {
                format!("uplay://launch/{sub}/0")
            } else {
                match main_exe(Path::new(&dir), 2) {
                    Some((_, exe)) => exe.to_string_lossy().to_string(),
                    None => continue,
                }
            };
            games.push(Game {
                id: format!("{platform}:{sub}"),
                title,
                platform: platform.to_string(),
                launch_target,
                launch_args: None,
                install_dir: Some(dir),
                external_id: Some(sub),
                cover_url: None,
                hero_url: None,
                logo_url: None,
                local_cover_path: None,
                local_hero_path: None,
                size_bytes: None,
                last_played_ts: None,
                play_count: 0,
                is_custom: false,
                genre: None,
            });
        }
    }
    games
}

#[cfg(test)]
mod console_tests {
    use super::*;
    #[test]
    fn allow_registered_games_and_reject_wrong_routes() {
        for (platform,target,expected) in [
            ("steam","steam://rungameid/123",true),
            ("steam","steam://uninstall/123",false),
            ("epic","com.epicgames.launcher://apps/Fortnite?action=launch&silent=true",true),
            ("epic","com.epicgames.launcher://apps/x%3Ay%3Az?action=launch&silent=true",true),
            ("epic","com.epicgames.launcher://apps/test?action=uninstall",false),
            ("ubisoft","uplay://launch/321/0",true),
            ("xbox",r"shell:AppsFolder\Microsoft.4297127D64EC6_8wekyb3d8bbwe!Minecraft",true),
            ("xbox",r"shell:AppsFolder\..\user!file",false)
        ] {
            let game:Game=serde_json::from_value(serde_json::json!({
                "id":"test","title":"Minecraft Launcher","platform":platform,"launchTarget":target
            })).unwrap();
            assert_eq!(can_launch_in_nexus(&game),expected,"{target}");
        }
    }
}
