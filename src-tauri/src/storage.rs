use crate::models::AppData;
use std::fs;
use std::path::PathBuf;

pub fn data_file_path() -> PathBuf {
    // Portable preview runs keep scans and playtime separate from the installed release.
    if let Some(dir) = std::env::current_exe().ok().and_then(|exe|exe.parent().map(|p|p.join("portable-data"))).filter(|dir|dir.is_dir()){
        return dir.join("data.json");
    }
    let base = dirs::config_dir()
        .or_else(dirs::data_dir)
        .unwrap_or_else(|| PathBuf::from("."));
    base.join("NexusLauncher").join("data.json")
}

pub fn load_data() -> AppData {
    let path = data_file_path();
    if let Ok(content) = fs::read_to_string(&path) {
        if let Ok(mut parsed) = serde_json::from_str::<AppData>(&content) {
            if parsed.profiles.is_empty() {
                let def = AppData::default();
                parsed.profiles = def.profiles;
                parsed.settings.active_profile_id = parsed.profiles[0].id.clone();
            }
            return parsed;
        }
        // File illeggibile: ne conserva una copia prima di ricreare i dati
        let _ = fs::copy(&path, path.with_extension("json.bak"));
    }
    let def = AppData::default();
    let _ = save_data(&def);
    def
}

pub fn save_data(data: &AppData) -> Result<(), String> {
    let path = data_file_path();
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("Impossibile creare la cartella dati: {e}"))?;
    }
    let json = serde_json::to_string_pretty(data)
        .map_err(|e| format!("Errore serializzazione dati: {e}"))?;
    // Scrittura su file temporaneo e rinomina: un blocco a meta' non corrompe i dati
    let tmp = path.with_extension("json.tmp");
    fs::write(&tmp, json)
        .and_then(|_| fs::rename(&tmp, &path))
        .map_err(|e| format!("Impossibile salvare i dati: {e}"))?;
    Ok(())
}
