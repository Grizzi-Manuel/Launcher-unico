import { invoke } from "@tauri-apps/api/core";
import type {
  AppData,
  ArtworkOverride,
  Game,
  InstallSize,
  NewsItem,
  RssFeedConfig,
  ScanResult,
  SystemStatus,
} from "./types";

export const isTauri = (): boolean =>
  typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;

export const api = {
  loadAppData: () => invoke<AppData>("load_app_data"),
  saveAppData: (data: AppData) => invoke<void>("save_app_data", { data }),
  scanAllGames: () => invoke<ScanResult>("scan_all_games"),
  resolveArtwork: ({ title, platform, externalId }: Pick<Game, "title" | "platform" | "externalId">) =>
    invoke<ArtworkOverride | null>("resolve_artwork", { title, platform, externalId: externalId ?? null }),
  readLocalImageDataUrl: (path: string) =>
    invoke<string>("read_local_image_data_url", { path }),
  launchGame: (game: Game, profileId: string, token: number) => invoke<void>("launch_game", { game, profileId, token }),
  getInstallSize: (game: Game) => invoke<InstallSize | null>("get_install_size", { game }),
  getRecordedPlaytime: (profileId: string) => invoke<Record<string, number>>("get_recorded_playtime", { profileId }),
  getSteamPlaytime: () => invoke<Record<string, number>>("get_steam_playtime"),
  getSteamDownloads: () => invoke<SteamDownloads>("get_steam_downloads"),
  openUrl: (url: string) => invoke<void>("open_url", { url }),
  openFolder: (path: string) => invoke<void>("open_folder", { path }),
  pickExecutableFile: () => invoke<string | null>("pick_executable_file"),
  pickImageFile: () => invoke<string | null>("pick_image_file"),
  fetchNewsFeeds: (feeds: RssFeedConfig[]) =>
    invoke<NewsItem[]>("fetch_news_feeds", { feeds }),
  getSystemStatus: () => invoke<SystemStatus>("get_system_status"),
  setAutostart: (enabled: boolean) =>
    invoke<void>("set_autostart", { enabled }),
  setShellMode: (enableNexus: boolean) =>
    invoke<void>("set_shell_mode", { enableNexus }),
  launchWindowsDesktop: () => invoke<void>("launch_windows_desktop"),
  systemPowerAction: (action: string) =>
    invoke<void>("system_power_action", { action }),
  toggleFullscreen: () => invoke<boolean>("toggle_fullscreen"),
  minimizeWindow: () => invoke<void>("minimize_window"),
  checkExitActivity: (onlyNexusStarted: boolean) =>
    invoke<ExitCheck>("check_exit_activity", { onlyNexusStarted }),
  exitApp: (options?: {
    closeLaunchers?: boolean;
    onlyNexusStarted?: boolean;
    forceClose?: boolean;
  }) =>
    invoke<void>("exit_app", {
      closeLaunchers: options?.closeLaunchers ?? false,
      onlyNexusStarted: options?.onlyNexusStarted ?? true,
      forceClose: options?.forceClose ?? false,
    }),
};

export type ExitCheck = {
  shouldPrompt: boolean;
  activeGame: string | null;
  activeDownloads: string[];
  targets: string[];
  warnings: string[];
};

export type SteamDownloads = {
  clientInstalled: boolean;
  items: SteamDownload[];
};

type SteamDownload = {
  id: number;
  title: string;
  status: "downloading" | "installing" | "paused" | "working" | "pending";
  downloaded: number;
  downloadTotal: number;
  staged: number;
  stageTotal: number;
};
