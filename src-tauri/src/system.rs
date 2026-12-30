use crate::models::SystemStatus;
use crate::storage;
use std::path::Path;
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

pub fn current_exe_string() -> String {
    std::env::current_exe()
        .map(|p| p.to_string_lossy().to_string())
        .unwrap_or_default()
}

fn query_reg_value(key: &str, name: &str) -> Option<String> {
    #[cfg(not(target_os = "windows"))]
    {
        let _ = (key, name);
        return None;
    }
    #[cfg(target_os = "windows")]
    {
        let out = silent_cmd("reg")
            .args(["query", key, "/v", name])
            .output()
            .ok()?;
        if !out.status.success() {
            return None;
        }
        let text = String::from_utf8_lossy(&out.stdout);
        for line in text.lines() {
            let trimmed = line.trim();
            if trimmed.to_lowercase().starts_with(&name.to_lowercase()) {
                if let Some(idx) = trimmed.find("REG_") {
                    let after = &trimmed[idx..];
                    let parts: Vec<&str> = after.splitn(2, char::is_whitespace).collect();
                    if parts.len() == 2 {
                        return Some(parts[1].trim().to_string());
                    }
                }
            }
        }
        None
    }
}

fn is_process_running(exe_name: &str) -> bool {
    #[cfg(not(target_os = "windows"))]
    {
        let _ = exe_name;
        return false;
    }
    #[cfg(target_os = "windows")]
    {
        let filter = format!("IMAGENAME eq {exe_name}");
        let Ok(out) = silent_cmd("tasklist")
            .args(["/FI", &filter, "/NH"])
            .output()
        else {
            return false;
        };
        let txt = String::from_utf8_lossy(&out.stdout).to_lowercase();
        txt.contains(&exe_name.to_lowercase())
    }
}

fn read_hw_info() -> (Option<f64>, Option<f64>, Option<u32>, Option<bool>) {
    #[cfg(not(target_os = "windows"))]
    {
        return (None, None, None, None);
    }
    #[cfg(target_os = "windows")]
    {
        let ps = r#"
$os = Get-CimInstance Win32_OperatingSystem -ErrorAction SilentlyContinue
$bat = Get-CimInstance Win32_Battery -ErrorAction SilentlyContinue | Select-Object -First 1
$obj = [PSCustomObject]@{
  totalGb = if ($os) { [math]::Round($os.TotalVisibleMemorySize / 1MB, 1) } else { $null }
  freeGb = if ($os) { [math]::Round($os.FreePhysicalMemory / 1MB, 1) } else { $null }
  batPct = if ($bat) { [int]$bat.EstimatedChargeRemaining } else { $null }
  batChg = if ($bat) { [bool]($bat.BatteryStatus -eq 2 -or $bat.BatteryStatus -eq 6 -or $bat.BatteryStatus -eq 7 -or $bat.BatteryStatus -eq 8) } else { $null }
}
$obj | ConvertTo-Json -Compress
"#;
        let Ok(out) = silent_cmd("powershell")
            .args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-Command", ps])
            .output()
        else {
            return (None, None, None, None);
        };
        let raw = String::from_utf8_lossy(&out.stdout).trim().to_string();
        let Ok(v) = serde_json::from_str::<serde_json::Value>(&raw) else {
            return (None, None, None, None);
        };
        (
            v.get("totalGb").and_then(|x| x.as_f64()),
            v.get("freeGb").and_then(|x| x.as_f64()),
            v.get("batPct").and_then(|x| x.as_u64()).map(|x| x as u32),
            v.get("batChg").and_then(|x| x.as_bool()),
        )
    }
}

pub fn get_status() -> SystemStatus {
    let exe = current_exe_string();
    let autostart_val = query_reg_value(
        r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run",
        "NexusLauncher",
    );
    let autostart_enabled = autostart_val
        .as_deref()
        .map(|v| !v.is_empty())
        .unwrap_or(false);

    let shell_val = query_reg_value(
        r"HKCU\Software\Microsoft\Windows NT\CurrentVersion\Winlogon",
        "Shell",
    )
    .unwrap_or_else(|| "explorer.exe".to_string());

    let shell_is_nexus = nexus_shell();
    let (total_ram_gb, free_ram_gb, battery_percent, battery_charging) = read_hw_info();

    SystemStatus {
        autostart_enabled,
        shell_is_nexus,
        current_shell: shell_val,
        exe_path: exe,
        steam_running: is_process_running("steam.exe"),
        epic_running: is_process_running("EpicGamesLauncher.exe"),
        os_name: std::env::consts::OS.to_string(),
        data_file_path: storage::data_file_path().to_string_lossy().to_string(),
        is_windows: cfg!(target_os = "windows"),
        total_ram_gb,
        free_ram_gb,
        battery_percent,
        battery_charging,
    }
}

pub fn set_autostart(enabled: bool) -> Result<(), String> {
    #[cfg(not(target_os = "windows"))]
    {
        let _ = enabled;
        return Err("L'avvio automatico è supportato solo su Windows.".to_string());
    }
    #[cfg(target_os = "windows")]
    {
        if enabled {
            let exe = current_exe_string();
            let quoted = format!("\"{exe}\"");
            let status = silent_cmd("reg")
                .args([
                    "add",
                    r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run",
                    "/v",
                    "NexusLauncher",
                    "/t",
                    "REG_SZ",
                    "/d",
                    &quoted,
                    "/f",
                ])
                .status()
                .map_err(|e| format!("Errore registro Windows: {e}"))?;
            if !status.success() {
                return Err("Impossibile impostare l'avvio automatico.".to_string());
            }
        } else {
            let _ = silent_cmd("reg")
                .args([
                    "delete",
                    r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run",
                    "/v",
                    "NexusLauncher",
                    "/f",
                ])
                .status();
        }
        Ok(())
    }
}

pub(crate) fn nexus_shell() -> bool {
    query_reg_value(r"HKCU\Software\Microsoft\Windows NT\CurrentVersion\Winlogon","Shell")
        .is_some_and(|s| Path::new(s.trim_matches('"')).file_name().is_some_and(|n| n.eq_ignore_ascii_case("nexus-launcher.exe")))
}

pub fn set_shell_mode(enable_nexus: bool) -> Result<(), String> {
    #[cfg(not(target_os = "windows"))]
    {
        let _ = enable_nexus;
        return Err("La sostituzione della shell è disponibile solo su Windows.".to_string());
    }
    #[cfg(target_os = "windows")]
    {
        if enable_nexus {
            return Err("Sostituzione della shell disattivata.".into());
        } else {
            if !nexus_shell() { return Err("La shell attiva non appartiene a Nexus.".into()); }
            let status = silent_cmd("reg")
                .args([
                    "delete",
                    r"HKCU\Software\Microsoft\Windows NT\CurrentVersion\Winlogon",
                    "/v",
                    "Shell",
                    "/f",
                ])
                .status().map_err(|e|e.to_string())?;
            if !status.success(){return Err("Impossibile ripristinare Explorer.".into());}
        }
        Ok(())
    }
}

pub fn launch_desktop() -> Result<(), String> {
    #[cfg(target_os = "windows")]
    {
        Command::new("explorer.exe")
            .spawn()
            .map_err(|e| format!("Impossibile avviare explorer.exe: {e}"))?;
        Ok(())
    }
    #[cfg(not(target_os = "windows"))]
    {
        Err("Funzione disponibile solo su Windows.".to_string())
    }
}

pub fn power_action(action: &str) -> Result<(), String> {
    #[cfg(not(target_os = "windows"))]
    {
        return Err(format!("Azione '{action}' disponibile solo su Windows."));
    }
    #[cfg(target_os = "windows")]
    {
        match action {
            "shutdown" => {
                silent_cmd("shutdown").args(["/s", "/t", "0"]).spawn().map_err(|e| e.to_string())?;
            }
            "restart" => {
                silent_cmd("shutdown").args(["/r", "/t", "0"]).spawn().map_err(|e| e.to_string())?;
            }
            "sleep" => {
                silent_cmd("rundll32.exe")
                    .args(["powrprof.dll,SetSuspendState", "0,1,0"])
                    .spawn()
                    .map_err(|e| e.to_string())?;
            }
            "lock" => {
                silent_cmd("rundll32.exe")
                    .args(["user32.dll,LockWorkStation"])
                    .spawn()
                    .map_err(|e| e.to_string())?;
            }
            "taskmgr" => {
                Command::new("taskmgr.exe").spawn().map_err(|e| e.to_string())?;
            }
            other => return Err(format!("Azione non riconosciuta: {other}")),
        }
        Ok(())
    }
}

pub fn launch_game(
    target: &str,
    _platform: &str,
    install_dir: Option<&str>,
    launch_args: Option<&str>,
) -> Result<(), String> {
    let trimmed = target.trim();
    if trimmed.is_empty() || trimmed.contains('\0') || trimmed.contains('\n') || trimmed.contains('\r') {
        return Err("Percorso o URI di avvio non valido.".to_string());
    }

    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;

        if trimmed.starts_with("shell:AppsFolder\\") || trimmed.starts_with("steam://")
            || trimmed.starts_with("com.epicgames.launcher://")
            || trimmed.starts_with("goggalaxy://") || trimmed.starts_with("uplay://") {
            return open_registered(trimmed);
        }

        let path = Path::new(trimmed);
        if !path.is_file() {
            return Err(format!("File eseguibile non trovato: {trimmed}"));
        }
        let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("").to_lowercase();
        if ext == "lnk" || ext == "url" {
            Command::new("explorer.exe")
                .arg(trimmed)
                .spawn()
                .map_err(|e| format!("Errore avvio collegamento: {e}"))?;
            return Ok(());
        }
        if ext == "bat" || ext == "cmd" {
            let mut cmd = silent_cmd(trimmed);
            if let Some(parent) = path.parent().filter(|dir| dir.is_dir()) {
                cmd.current_dir(parent);
            }
            cmd.spawn().map_err(|e| format!("Errore avvio script: {e}"))?;
            return Ok(());
        }
        let mut cmd = Command::new(path);
        if let Some(dir) = install_dir
            .map(Path::new)
            .filter(|dir| dir.is_dir())
            .or_else(|| path.parent().filter(|dir| dir.is_dir()))
        {
            cmd.current_dir(dir);
        }
        if let Some(args) = launch_args.filter(|a| !a.trim().is_empty()) {
            cmd.raw_arg(args.trim());
        }
        cmd.spawn().map_err(|e| format!("Errore avvio eseguibile: {e}"))?;
        Ok(())
    }

    #[cfg(not(target_os = "windows"))]
    {
        let _ = (install_dir, launch_args);
        Command::new("xdg-open")
            .arg(trimmed)
            .spawn()
            .map_err(|e| format!("Errore avvio: {e}"))?;
        Ok(())
    }
}

#[cfg(windows)]
pub(crate) fn open_registered(target: &str) -> Result<(),String> {
    use windows_sys::Win32::UI::{Shell::ShellExecuteW, WindowsAndMessaging::SW_SHOWNORMAL};
    let text: Vec<u16> = target.encode_utf16().chain([0]).collect();
    let result = unsafe { ShellExecuteW(std::ptr::null_mut(), std::ptr::null(),text.as_ptr(),
        std::ptr::null(),std::ptr::null(),SW_SHOWNORMAL) } as isize;
    if result > 32 { Ok(()) } else { Err(format!("Windows non può aprire il client o il gioco (codice {result}). Verifica l’installazione.")) }
}

pub fn open_url(url: &str) -> Result<(), String> {
    let trimmed = url.trim();
    if !(trimmed.starts_with("https://")
        || trimmed.starts_with("http://")
        || trimmed.starts_with("steam://")
        || trimmed.starts_with("com.epicgames.launcher://")
        || trimmed.starts_with("goggalaxy://")
        || trimmed.starts_with("ms-windows-store://")
        || trimmed.starts_with("uplay://")
        || trimmed.starts_with("origin2://"))
    {
        return Err("URL non consentito.".to_string());
    }
    if trimmed.contains('\0') || trimmed.contains('\n') || trimmed.contains('\r') {
        return Err("URL non valido.".to_string());
    }
    #[cfg(target_os = "windows")]
    {
        silent_cmd("rundll32.exe")
            .args(["url.dll,FileProtocolHandler", trimmed])
            .spawn()
            .map_err(|e| format!("Impossibile aprire il link: {e}"))?;
        Ok(())
    }
    #[cfg(target_os = "macos")]
    {
        Command::new("open").arg(trimmed).spawn().map_err(|e| e.to_string())?;
        Ok(())
    }
    #[cfg(all(not(target_os = "windows"), not(target_os = "macos")))]
    {
        Command::new("xdg-open").arg(trimmed).spawn().map_err(|e| e.to_string())?;
        Ok(())
    }
}

pub fn open_folder(path: &str) -> Result<(), String> {
    let p = Path::new(path);
    if !p.exists() {
        return Err("La cartella non esiste più.".to_string());
    }
    #[cfg(target_os = "windows")]
    {
        Command::new("explorer.exe")
            .arg(path)
            .spawn()
            .map_err(|e| format!("Impossibile aprire la cartella: {e}"))?;
        Ok(())
    }
    #[cfg(not(target_os = "windows"))]
    {
        Command::new("xdg-open").arg(path).spawn().map_err(|e| e.to_string())?;
        Ok(())
    }
}

pub fn pick_file(title: &str, filter: &str) -> Result<Option<String>, String> {
    #[cfg(not(target_os = "windows"))]
    {
        let _ = (title, filter);
        return Err("Selettore file nativo configurato per Windows.".to_string());
    }
    #[cfg(target_os = "windows")]
    {
        let safe_title = title.replace('\'', "");
        let safe_filter = filter.replace('\'', "");
        let ps = format!(
            "[Console]::OutputEncoding = [System.Text.Encoding]::UTF8; \
             Add-Type -AssemblyName System.Windows.Forms; \
             $dlg = New-Object System.Windows.Forms.OpenFileDialog; \
             $dlg.Title = '{safe_title}'; \
             $dlg.Filter = '{safe_filter}'; \
             if ($dlg.ShowDialog() -eq 'OK') {{ Write-Output $dlg.FileName }}"
        );
        let out = silent_cmd("powershell")
            .args(["-NoProfile", "-STA", "-ExecutionPolicy", "Bypass", "-Command", &ps])
            .output()
            .map_err(|e| format!("Errore apertura finestra file: {e}"))?;
        let selected = String::from_utf8_lossy(&out.stdout).trim().to_string();
        if selected.is_empty() {
            Ok(None)
        } else {
            Ok(Some(selected))
        }
    }
}

pub fn shortcut_target(value: &str) -> Option<std::path::PathBuf> {
    let path = Path::new(value);
    if !path.is_absolute() || !path.is_file() {
        return None;
    }
    if !path.extension().is_some_and(|ext| ext.eq_ignore_ascii_case("lnk")) {
        return Some(path.to_path_buf());
    }
    #[cfg(windows)]
    {
        // Il percorso è passato come variabile d'ambiente, mai interpolato nello script.
        let out = silent_cmd("powershell")
            .env("NEXUS_SHORTCUT_PATH", value)
            .args(["-NoProfile", "-NonInteractive", "-Command",
                "[Console]::OutputEncoding=[Text.Encoding]::UTF8; (New-Object -ComObject WScript.Shell).CreateShortcut($env:NEXUS_SHORTCUT_PATH).TargetPath"])
            .output().ok()?;
        let target = String::from_utf8_lossy(&out.stdout);
        let target = Path::new(target.trim());
        return (out.status.success() && target.is_absolute() && target.is_file())
            .then(|| target.to_path_buf());
    }
    #[cfg(not(windows))]
    None
}
