export type Platform = "steam" | "epic" | "xbox" | "gog" | "custom";

export interface Game {
  id: string;
  title: string;
  platform: Platform | string;
  launchTarget: string;
  launchArgs?: string | null;
  installDir?: string | null;
  externalId?: string | null;
  coverUrl?: string | null;
  heroUrl?: string | null;
  logoUrl?: string | null;
  localCoverPath?: string | null;
  localHeroPath?: string | null;
  sizeBytes?: number | null;
  lastPlayedTs?: number | null;
  playCount: number;
  isCustom: boolean;
  nexusDirectLaunch?: boolean;
  genre?: string | null;
}

export interface PlayStat {
  lastPlayedTs?: number | null;
  playCount: number;
}

export interface Profile {
  id: string;
  name: string;
  avatarColor: string;
  avatarLetter: string;
  hidden: string[];
  playStats: Record<string, PlayStat>;
}

export interface RssFeedConfig {
  id: string;
  name: string;
  url: string;
  enabled: boolean;
}

export interface ArtworkOverride {
  localPath?: string | null;
  coverUrl?: string | null;
  heroUrl?: string | null;
  logoUrl?: string | null;
  steamAppId?: string | null;
}

export interface AppSettings {
  accentColor: string;
  soundEnabled: boolean;
  fullscreen: boolean;
  showHidden: boolean;
  autoFetchArtwork: boolean;
  activeProfileId: string;
  defaultTab: string;
  backgroundBlur: number;
  rssFeeds: RssFeedConfig[];
  autoCloseLaunchers: boolean;
  closeOnlyNexusStarted: boolean;
}

export interface AppData {
  profiles: Profile[];
  customGames: Game[];
  artworkCache: Record<string, ArtworkOverride>;
  settings: AppSettings;
}

export interface ScanResult {
  games: Game[];
  warnings: string[];
  steamPlaytime?: Record<string, number>;
  nexusDirectLaunch?: string[];
}

export interface InstallSize {
  bytes: number;
  partial: boolean;
}

export interface NewsItem {
  id: string;
  title: string;
  summary: string;
  link: string;
  image?: string | null;
  source: string;
  pubDate: string;
}

export interface SystemStatus {
  autostartEnabled: boolean;
  shellIsNexus: boolean;
  currentShell: string;
  exePath: string;
  steamRunning: boolean;
  epicRunning: boolean;
  osName: string;
  dataFilePath: string;
  isWindows: boolean;
  totalRamGb?: number | null;
  freeRamGb?: number | null;
  batteryPercent?: number | null;
  batteryCharging?: boolean | null;
}

export type TabId =
  | "all"
  | "steam"
  | "ea"
  | "ubisoft"
  | "rockstar"
  | "xbox"
  | "epic"
  | "gog"
  | "news"
  | "settings"
  | "apps";
