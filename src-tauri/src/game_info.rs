use crate::models::Game;
use serde::Serialize;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct InstallSize {
    bytes: u64,
    partial: bool,
}

fn is_link(meta: &fs::Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        // Anche le junction di Windows sono reparse point.
        meta.file_attributes() & 0x400 != 0
    }
    #[cfg(not(windows))]
    meta.file_type().is_symlink()
}

pub fn package_asset(root: &Path, relative: &str) -> Option<String> {
    let path = Path::new(relative);
    if path.components().any(|part| !matches!(part, std::path::Component::Normal(_))) {
        return None;
    }
    let target = root.join(path);
    if target.is_file() {
        return Some(target.to_string_lossy().into_owned());
    }
    let stem = target.file_stem()?.to_str()?;
    let ext = target.extension()?.to_str()?;
    // I pacchetti Windows possono installare solo la variante qualificata per scala.
    fs::read_dir(target.parent()?).ok()?.flatten().filter_map(|entry| {
        let name = entry.file_name();
        let name = name.to_str()?;
        let scale = name.strip_prefix(stem)?.strip_prefix(".scale-")?
            .strip_suffix(&format!(".{ext}"))?.parse::<u32>().ok()?;
        entry.path().is_file().then(|| (scale, entry.path()))
    }).max_by_key(|(scale, _)| *scale).map(|(_, path)| path.to_string_lossy().into_owned())
}

pub fn installed_art(game: &mut Game) {
    if game.platform == "steam" { return; }
    let Some(root) = game.install_dir.as_deref().map(Path::new) else { return };
    for folder in ["", "Assets", "Content", "Content/Assets", "__Installer"] {
        let base = root.join(folder);
        for (names, result) in [
            (&["keyart", "cover", "boxart", "wide310x150logo", "storelogo"][..], &mut game.local_cover_path),
            (&["library_hero", "hero", "keyart", "splashscreen"][..], &mut game.local_hero_path),
        ] {
            if result.is_some() { continue; }
            *result = names.iter().find_map(|name| {
                ["jpg", "png", "webp"].iter().find_map(|ext| {
                    package_asset(&base, &format!("{name}.{ext}"))
                })
            });
        }
    }
}

pub fn install_size(game: &Game) -> Option<InstallSize> {
    if let Some(bytes) = game.size_bytes.filter(|bytes| *bytes > 0) {
        return Some(InstallSize { bytes, partial: false });
    }
    if game.is_custom {
        let exe = crate::system::shortcut_target(&game.launch_target)?;
        let meta = fs::symlink_metadata(&exe).ok()?;
        if !meta.is_file() || is_link(&meta) { return None; }
        let root = exe.parent()?;
        if exe.file_name().is_some_and(|name| name.eq_ignore_ascii_case("explorer.exe")) {
            return None;
        }
        // Se la voce è un file sciolto, non sommare altre applicazioni della cartella.
        let standalone = root.components().count() < 3 || is_common_folder(root)
            || fs::read_dir(root).ok()?.flatten().filter(|entry| {
                entry.path().extension().is_some_and(|ext| ext.eq_ignore_ascii_case("exe"))
            }).take(2).count() > 1;
        return if standalone {
            Some(InstallSize { bytes: meta.len(), partial: true })
        } else {
            directory_size(root)
        };
    }
    directory_size(Path::new(game.install_dir.as_deref()?))
}

pub fn is_common_folder(path: &Path) -> bool {
    let name = path.file_name().and_then(|part| part.to_str()).unwrap_or_default();
    ["Desktop", "Downloads", "Documents", "Program Files", "Program Files (x86)",
        "Windows", "WindowsApps", "Temp", "XboxGames", "Games", "common", "Versions"]
        .iter().any(|folder| name.eq_ignore_ascii_case(folder))
}

fn directory_size(root: &Path) -> Option<InstallSize> {
    let meta = fs::symlink_metadata(root).ok()?;
    if !root.is_absolute() || root.parent().is_none() || is_common_folder(root)
        || !meta.is_dir() || is_link(&meta) { return None; }
    let deadline = Instant::now() + Duration::from_secs(8);
    let mut pending = vec![PathBuf::from(root)];
    let mut bytes = 0u64;
    let mut partial = false;
    'walk: while let Some(dir) = pending.pop() {
        let Ok(entries) = fs::read_dir(&dir) else { partial = true; continue };
        for entry in entries {
            if Instant::now() >= deadline { partial = true; break 'walk; }
            let Ok(entry) = entry else { partial = true; continue };
            let Ok(meta) = entry.metadata() else { partial = true; continue };
            if is_link(&meta) { partial = true; continue; }
            if meta.is_dir() {
                pending.push(entry.path());
            } else if meta.is_file() {
                bytes = bytes.saturating_add(meta.len());
            }
        }
    }
    (bytes > 0 || !partial).then_some(InstallSize { bytes, partial })
}
