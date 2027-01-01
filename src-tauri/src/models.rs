use serde::{Deserialize, Serialize};
use std::collections::HashMap;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Game {
    pub id: String,
    pub title: String,
    pub platform: String,
    pub launch_target: String,
    #[serde(default)]
    pub launch_args: Option<String>,
    #[serde(default)]
    pub install_dir: Option<String>,
    #[serde(default)]
    pub external_id: Option<String>,
    #[serde(default)]
    pub cover_url: Option<String>,
    #[serde(default)]
    pub hero_url: Option<String>,
    #[serde(default)]
    pub logo_url: Option<String>,
    #[serde(default)]
    pub local_cover_path: Option<String>,
    #[serde(default)]
    pub local_hero_path: Option<String>,
    #[serde(default)]
    pub size_bytes: Option<u64>,
    #[serde(default)]
    pub last_played_ts: Option<i64>,
    #[serde(default)]
    pub play_count: u32,
    #[serde(default)]
    pub is_custom: bool,
    #[serde(default)]
    pub genre: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct PlayStat {
    #[serde(default)]
    pub last_played_ts: Option<i64>,
    #[serde(default)]
    pub play_count: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Profile {
    pub id: String,
    pub name: String,
    pub avatar_color: String,
    pub avatar_letter: String,
    // Conserva i dati delle installazioni precedenti durante i salvataggi del profilo.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub favorites: Vec<String>,
    #[serde(default)]
    pub hidden: Vec<String>,
    #[serde(default)]
    pub play_stats: HashMap<String, PlayStat>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RssFeedConfig {
    pub id: String,
    pub name: String,
    pub url: String,
    pub enabled: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct ArtworkOverride {
    #[serde(default)]
    pub local_path: Option<String>,
    #[serde(default)]
    pub cover_url: Option<String>,
    #[serde(default)]
    pub hero_url: Option<String>,
    #[serde(default)]
    pub logo_url: Option<String>,
    #[serde(default)]
    pub steam_app_id: Option<String>,
}

pub fn default_true() -> bool { true }

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppSettings {
    pub accent_color: String,
    pub sound_enabled: bool,
    pub fullscreen: bool,
    pub show_hidden: bool,
    pub auto_fetch_artwork: bool,
    pub active_profile_id: String,
    pub default_tab: String,
    pub background_blur: u32,
    pub rss_feeds: Vec<RssFeedConfig>,
    #[serde(default = "default_true")]
    pub auto_close_launchers: bool,
    #[serde(default = "default_true")]
    pub close_only_nexus_started: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppData {
    pub profiles: Vec<Profile>,
    #[serde(default)]
    pub custom_games: Vec<Game>,
    #[serde(default)]
    pub artwork_cache: HashMap<String, ArtworkOverride>,
    pub settings: AppSettings,
}

impl Default for AppData {
    fn default() -> Self {
        let default_profile = Profile {
            id: "default".to_string(),
            name: "Giocatore 1".to_string(),
            avatar_color: "#38bdf8".to_string(),
            avatar_letter: "G".to_string(),
            favorites: Vec::new(),
            hidden: Vec::new(),
            play_stats: HashMap::new(),
        };

        let rss_feeds = vec![
            RssFeedConfig {
                id: "everyeye".to_string(),
                name: "Everyeye.it".to_string(),
                url: "https://www.everyeye.it/rss/videogiochi.xml".to_string(),
                enabled: true,
            },
            RssFeedConfig {
                id: "multiplayer".to_string(),
                name: "Multiplayer.it".to_string(),
                url: "https://multiplayer.it/feed/rss/notizie/".to_string(),
                enabled: true,
            },
            RssFeedConfig {
                id: "ign-it".to_string(),
                name: "IGN Italia".to_string(),
                url: "https://it.ign.com/feed.xml".to_string(),
                enabled: true,
            },
            RssFeedConfig {
                id: "spaziogames".to_string(),
                name: "SpazioGames".to_string(),
                url: "https://www.spaziogames.it/feed".to_string(),
                enabled: true,
            },
            RssFeedConfig {
                id: "eurogamer-it".to_string(),
                name: "Eurogamer.it".to_string(),
                url: "https://www.eurogamer.it/feed".to_string(),
                enabled: false,
            },
        ];

        Self {
            profiles: vec![default_profile],
            custom_games: Vec::new(),
            artwork_cache: HashMap::new(),
            settings: AppSettings {
                accent_color: "#38bdf8".to_string(),
                sound_enabled: true,
                fullscreen: true,
                show_hidden: false,
                auto_fetch_artwork: true,
                active_profile_id: "default".to_string(),
                default_tab: "all".to_string(),
                background_blur: 14,
                rss_feeds,
                auto_close_launchers: true,
                close_only_nexus_started: true,
            },
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ScanResult {
    pub games: Vec<Game>,
    pub warnings: Vec<String>,
    #[serde(default)]
    pub steam_playtime: HashMap<String, u64>,
    pub nexus_direct_launch: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NewsItem {
    pub id: String,
    pub title: String,
    pub summary: String,
    pub link: String,
    #[serde(default)]
    pub image: Option<String>,
    pub source: String,
    pub pub_date: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SystemStatus {
    pub autostart_enabled: bool,
    pub shell_is_nexus: bool,
    pub current_shell: String,
    pub exe_path: String,
    pub steam_running: bool,
    pub epic_running: bool,
    pub os_name: String,
    pub data_file_path: String,
    pub is_windows: bool,
    #[serde(default)]
    pub total_ram_gb: Option<f64>,
    #[serde(default)]
    pub free_ram_gb: Option<f64>,
    #[serde(default)]
    pub battery_percent: Option<u32>,
    #[serde(default)]
    pub battery_charging: Option<bool>,
}
