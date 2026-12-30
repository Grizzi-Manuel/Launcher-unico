use crate::scanners::{detect_steam_root, steam_libraries, vdf_values};
use serde::Serialize;
use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

const UPDATE_RUNNING: u32 = 256;
const UPDATE_PAUSED: u32 = 512;
const UPDATE_STARTED: u32 = 1024;
const DISK_WORK: u32 = 131_072 | 262_144 | 524_288 | 2_097_152 | 4_194_304;
const DOWNLOADING: u32 = 1_048_576;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct SteamDownloads {
    client_installed: bool,
    items: Vec<SteamDownload>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct SteamDownload {
    id: u32,
    title: String,
    status: &'static str,
    downloaded: u64,
    download_total: u64,
    staged: u64,
    stage_total: u64,
}

fn read_download(id: u32, manifest: &str, has_temporary_files: bool) -> Option<SteamDownload> {
    let mut download = SteamDownload {
        id,
        title: String::new(),
        status: "",
        downloaded: 0,
        download_total: 0,
        staged: 0,
        stage_total: 0,
    };
    let mut flags = 0;
    vdf_values(manifest, |parents, field, value| {
        if parents != ["AppState"] {
            return;
        }
        match field.to_ascii_lowercase().as_str() {
            "name" => download.title = value.to_owned(),
            "stateflags" => flags = value.parse().unwrap_or_default(),
            "bytestodownload" => download.download_total = value.parse().unwrap_or_default(),
            "bytesdownloaded" => download.downloaded = value.parse().unwrap_or_default(),
            "bytestostage" => download.stage_total = value.parse().unwrap_or_default(),
            "bytesstaged" => download.staged = value.parse().unwrap_or_default(),
            _ => {}
        }
    });
    if download.title.is_empty() {
        return None;
    }

    download.status = if flags & UPDATE_PAUSED != 0 {
        "paused"
    } else if flags & DOWNLOADING != 0 {
        "downloading"
    } else if flags & DISK_WORK != 0 {
        "installing"
    } else if flags & UPDATE_RUNNING != 0 {
        "working"
    } else if flags & UPDATE_STARTED != 0 || has_temporary_files {
        "pending"
    } else {
        return None;
    };
    Some(download)
}

fn collect_downloads(root: &Path) -> Vec<SteamDownload> {
    let mut downloads = BTreeMap::new();
    for library in steam_libraries(root) {
        let steamapps = library.join("steamapps");
        let Ok(entries) = fs::read_dir(&steamapps) else { continue };
        for entry in entries.flatten() {
            let filename = entry.file_name();
            let Some(id) = filename.to_str()
                .and_then(|name| name.strip_prefix("appmanifest_"))
                .and_then(|name| name.strip_suffix(".acf"))
                .and_then(|id| id.parse::<u32>().ok()) else { continue };
            let Ok(manifest) = fs::read_to_string(entry.path()) else { continue };
            let temporary_files = steamapps.join("downloading").join(id.to_string()).is_dir();
            if let Some(download) = read_download(id, &manifest, temporary_files) {
                downloads.entry(id).or_insert(download);
            }
        }
    }
    downloads.into_values().collect()
}

pub(crate) fn snapshot() -> Result<SteamDownloads, String> {
    let root = detect_steam_root();
    Ok(SteamDownloads {
        client_installed: root.as_ref().is_some_and(|path| path.join("steam.exe").is_file()),
        items: root.as_deref().map(collect_downloads).unwrap_or_default(),
    })
}

pub(crate) fn has_work()->Result<bool,String> {
    Ok(snapshot()?.items.iter().any(|d|matches!(d.status,"working"|"downloading"|"installing")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reports_download_and_installation_separately() {
        let manifest = |flags: u32| {
            format!(r#""AppState" {{ "name" "Gioco" "StateFlags" "{flags}"
                "BytesDownloaded" "512" "BytesToDownload" "1024"
                "BytesStaged" "0" "BytesToStage" "4096" }}"#)
        };
        assert!(read_download(123, &manifest(4), false).is_none());
        let download = read_download(123, &manifest(DOWNLOADING), true).unwrap();
        assert_eq!((download.status, download.downloaded, download.download_total), ("downloading", 512, 1024));
        let install = read_download(123, &manifest(2_097_152), true).unwrap();
        assert_eq!((install.status, install.staged, install.stage_total), ("installing", 0, 4096));
        assert_eq!(read_download(123, &manifest(UPDATE_PAUSED), true).unwrap().status, "paused");
    }
}
