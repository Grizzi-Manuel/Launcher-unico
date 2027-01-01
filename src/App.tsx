import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { ConsoleControls, Transition, syncCombo } from "./components/NativeLauncher";
import { api, isTauri, type ExitCheck } from "./api";
import type { StoreId } from "./components/EmbeddedPage";
import { Backdrop, MAIN_TABS, MainNavigation } from "./components/Spatial";
import { AppsPage, type AppId } from "./components/Apps";
import { QuickMenu } from "./components/QuickMenu";
import type { Section } from "./components/LauncherPage";
import { LauncherPage } from "./components/LauncherPage";
import { playSound } from "./sound";
import { padFocus, padFocused, padMove, type Dir } from "./padnav";
import type {
  AppData,
  Game,
  InstallSize,
  NewsItem,
  SystemStatus,
  TabId,
} from "./types";
import {
  GamepadIcon,
  InfoIcon,
  NexusLogo,
  PlatformBadge,
  PlayIcon,
  PlusIcon,
  PowerIcon,
  RefreshIcon,
} from "./components/Icons";
import {
  AddGameModal,
  ExitConfirmModal,
  GameDetailsModal,
  ModalPresence,
  NewsReaderModal,
  PowerModal,
  ProfileModal,
} from "./components/Modals";

const DEFAULT_DATA: AppData = {
  profiles: [
    {
      id: "default",
      name: "Giocatore 1",
      avatarColor: "#38bdf8",
      avatarLetter: "G",
      hidden: [],
      playStats: {},
    },
  ],
  customGames: [],
  artworkCache: {},
  settings: {
    accentColor: "#38bdf8",
    soundEnabled: true,
    fullscreen: true,
    showHidden: false,
    autoFetchArtwork: true,
    activeProfileId: "default",
    defaultTab: "all",
    backgroundBlur: 14,
    rssFeeds: [
      { id: "everyeye", name: "Everyeye.it", url: "https://www.everyeye.it/rss/videogiochi.xml", enabled: true },
      { id: "multiplayer", name: "Multiplayer.it", url: "https://multiplayer.it/feed/rss/notizie/", enabled: true },
      { id: "ign-it", name: "IGN Italia", url: "https://it.ign.com/feed.xml", enabled: true },
      { id: "spaziogames", name: "SpazioGames", url: "https://www.spaziogames.it/feed", enabled: true },
      { id: "eurogamer-it", name: "Eurogamer.it", url: "https://www.eurogamer.it/feed", enabled: false },
    ],
    autoCloseLaunchers: true,
    closeOnlyNexusStarted: true,
  },
};

const STORE_TABS: { id: StoreId; label: string }[] = [
  { id: "steam", label: "Steam" },
  { id: "xbox", label: "Game Pass" },
  { id: "epic", label: "Epic" },
  { id: "ea", label: "EA" },
  { id: "ubisoft", label: "Ubisoft" },
  { id: "rockstar", label: "Rockstar" },
  { id: "gog", label: "GOG" },
];

const TABS: TabId[] = MAIN_TABS.map(tab => tab.id);

const ACCENTS = ["#38bdf8", "#818cf8", "#34d399", "#fb7185", "#f59e0b", "#c084fc"];

function formatSize(bytes: number): string {
  const gb = bytes / 1024 ** 3;
  if (gb >= 1) return `${gb.toLocaleString("it-IT", { maximumFractionDigits: 1 })} GB`;
  if (bytes >= 1024 ** 2) return `${Math.round(bytes / 1024 ** 2)} MB`;
  return `${Math.round(bytes / 1024)} KB`;
}

function formatPlaytime(seconds?: number): string {
  if (seconds == null) return "—";
  const minutes = Math.floor(seconds / 60);
  if (!minutes && seconds > 0) return "< 1 min";
  const hours = Math.floor(minutes / 60);
  return hours ? `${hours} h ${minutes % 60} min` : `${minutes} min`;
}

function formatLastPlayed(ts?: number | null): string {
  if (!ts) return "Mai avviato";
  return new Date(ts * 1000).toLocaleDateString("it-IT", {
    day: "2-digit",
    month: "short",
  });
}

export default function App() {
  const [appData, setAppData] = useState<AppData>(DEFAULT_DATA);
  const [games, setGames] = useState<Game[]>([]);
  const [steamPlaytime, setSteamPlaytime] = useState<Record<string, number>>({});
  const [recordedPlaytime, setRecordedPlaytime] = useState<Record<string, number>>({});
  const [installSizes, setInstallSizes] = useState<Record<string, InstallSize | null>>({});
  const [activeTab, setActiveTab] = useState<TabId>("all");
  const [selectedApp, setSelectedApp] = useState<AppId | null>(null);
  const [focusedIdx, setFocusedIdx] = useState(0);
  const [scanning, setScanning] = useState(false);
  const [localArtMap, setLocalArtMap] = useState<Record<string, string>>({});
  const [brokenUrls, setBrokenUrls] = useState<Record<string, boolean>>({});
  const [systemStatus, setSystemStatus] = useState<SystemStatus | null>(null);
  const [gamepadName, setGamepadName] = useState<string | null>(null);
  const [clock, setClock] = useState(() =>
    new Date().toLocaleTimeString("it-IT", { hour: "2-digit", minute: "2-digit" })
  );
  const [toast, setToast] = useState<{ msg: string; error?: boolean } | null>(null);

  const [newsItems, setNewsItems] = useState<NewsItem[]>([]);
  const [newsSource, setNewsSource] = useState<string>("Tutte");
  const [newsLoading, setNewsLoading] = useState(false);
  const [activeArticle, setActiveArticle] = useState<NewsItem | null>(null);

  // Settings helper inputs
  const [newFeedName, setNewFeedName] = useState("");
  const [newFeedUrl, setNewFeedUrl] = useState("");

  // Modals
  const [detailsGame, setDetailsGame] = useState<Game | null>(null);
  const [quick,setQuick]=useState<"menu"|null>(null);
  const [route,setRoute]=useState<{id:StoreId;view:Section;stamp:number}|null>(null);
  const [powerOpen, setPowerOpen] = useState(false);
  const [addGameOpen, setAddGameOpen] = useState(false);
  const [profileOpen, setProfileOpen] = useState(false);
  const [exitPrompt, setExitPrompt] = useState<ExitCheck | null>(null);
  const [exitBusy, setExitBusy] = useState(false);

  const carouselRef = useRef<HTMLDivElement>(null);
  const toastTimer = useRef<number>();
  const appDataRef = useRef(appData);
  const saveQueue = useRef(Promise.resolve());
  const scanInProgress = useRef(false);
  const localArtRef = useRef(localArtMap);
  localArtRef.current = localArtMap;
  const pendingLocalArt = useRef(new Map<string, { needed?: () => boolean; onUnavailable?: () => void }>());
  const unavailableLocalArt = useRef(new Set<string>());
  const localReadQueue = useRef(Promise.resolve());
  const exitInFlight = useRef(false);
  const requestExitRef = useRef<() => Promise<void>>(async () => {});
  const pendingArtwork = useRef(new Map<string, (() => boolean) | undefined>());
  const attemptedArtwork = useRef(new Set<string>());
  const artworkQueue = useRef(Promise.resolve());
  const sizeQueue = useRef(Promise.resolve());
  const cachedSizes = useRef(installSizes);
  cachedSizes.current = installSizes;
  const [invalidHeroes, setInvalidHeroes] = useState<Record<string, boolean>>({});
  const newsRequest = useRef(0);
  // Stato del controller: deve sopravvivere ai riavvii dell'effetto di polling
  const padButtonsRef = useRef<boolean[]>([]);
  const padAxisTimeRef = useRef(0);

  const notify = useCallback((msg: string, error = false) => {
    window.clearTimeout(toastTimer.current);
    setToast({ msg, error });
    toastTimer.current = window.setTimeout(() => setToast(null), 4200);
  }, []);
  useEffect(() => () => window.clearTimeout(toastTimer.current), []);

  const persist = useCallback(
    async (next: AppData) => {
      appDataRef.current = next;
      setAppData(next);
      if (!isTauri()) return true;
      const save = saveQueue.current.then(() => api.saveAppData(next));
      saveQueue.current = save.catch(() => {});
      try {
        await save;
        return true;
      } catch (err) {
        notify(`Errore salvataggio: ${String(err)}`, true);
        return false;
      }
    },
    [notify]
  );

  const activeProfile = useMemo(
    () =>
      appData.profiles.find((p) => p.id === appData.settings.activeProfileId) ??
      appData.profiles[0],
    [appData]
  );

  useEffect(() => {
    if (!isTauri()) return;
    let active = true;
    let timer: number;
    setRecordedPlaytime({});
    const refresh = async () => {
      try {
        const time = await api.getRecordedPlaytime(activeProfile.id);
        if (active) setRecordedPlaytime(time);
      } catch {
        // Riprova alla prossima lettura.
      } finally {
        if (active) timer = window.setTimeout(refresh, 8000);
      }
    };
    void refresh();
    return () => { active = false; window.clearTimeout(timer); };
  }, [activeProfile.id]);

  useEffect(() => {
    if (!isTauri()) return;
    let active = true;
    let lastRefresh = 0;
    const refresh = () => {
      if (Date.now() - lastRefresh < 12000) return;
      lastRefresh = Date.now();
      void api.getSteamPlaytime().then((time) => {
        if (active && time) setSteamPlaytime(time);
      }).catch(() => {});
    };
    window.addEventListener("focus", refresh);
    return () => { active = false; window.removeEventListener("focus", refresh); };
  }, []);

  const sfx = useCallback(
    (kind: "move" | "select" | "back" | "tab" | "launch") => {
      playSound(kind, appDataRef.current.settings.soundEnabled);
    },
    []
  );

  useEffect(() => {
    const off = () => document.body.classList.remove("pad");
    window.addEventListener("mousedown", off);
    return () => window.removeEventListener("mousedown", off);
  }, []);

  // Theme vars
  useEffect(() => {
    document.documentElement.style.setProperty("--accent", appData.settings.accentColor);
  }, [appData.settings.accentColor]);

  // Clock
  useEffect(() => {
    const id = window.setInterval(() => {
      setClock(new Date().toLocaleTimeString("it-IT", { hour: "2-digit", minute: "2-digit" }));
    }, 10000);
    return () => window.clearInterval(id);
  }, []);

  // Merge scan results with profile play stats
  const enrichedGames = useMemo(() => {
    const stats = activeProfile?.playStats ?? {};
    return [...games, ...appData.customGames]
      .map((g) => {
      const st = stats[g.id];
      const mergedTs = Math.max(g.lastPlayedTs ?? 0, st?.lastPlayedTs ?? 0) || null;
      return {
        ...g,
        lastPlayedTs: mergedTs,
        playCount: st?.playCount ?? g.playCount ?? 0,
      };
    });
  }, [games, appData.customGames, activeProfile]);

  const resolveCover = useCallback(
    (g: Game, exclude?: string): string | null => {
      const cached = appData.artworkCache[g.id];
      const path = cached?.localPath || g.localCoverPath;
      const local = path && !brokenUrls[path] && localArtMap[path] !== exclude ? localArtMap[path] : undefined;
      if (local && (cached?.localPath || g.isCustom || !g.coverUrl || /(?:library_)?header\.jpg$/i.test(path ?? ""))) return local;
      if (cached?.coverUrl && cached.coverUrl !== exclude && !brokenUrls[cached.coverUrl]) return cached.coverUrl;
      if (g.coverUrl && g.coverUrl !== exclude && !brokenUrls[g.coverUrl]) return g.coverUrl;
      return local ?? null;
    },
    [appData.artworkCache, brokenUrls, localArtMap]
  );

  const resolveHero = useCallback(
    (g: Game | null): string | null => {
      if (!g) return null;
      const cached = appData.artworkCache[g.id];
      const path = cached?.localPath || g.localHeroPath;
      const local = path && !brokenUrls[path] && !invalidHeroes[path] ? localArtMap[path] : undefined;
      if (local) return local;
      if (cached?.heroUrl && !brokenUrls[cached.heroUrl] && !invalidHeroes[cached.heroUrl]) return cached.heroUrl;
      if (g.heroUrl && !brokenUrls[g.heroUrl] && !invalidHeroes[g.heroUrl]) return g.heroUrl;
      return null;
    },
    [appData.artworkCache, brokenUrls, invalidHeroes, localArtMap]
  );

  const cacheLocalArtwork = useCallback((path: string, dataUrl: string) => {
    setLocalArtMap((previous) => {
      const next = { ...previous };
      delete next[path];
      next[path] = dataUrl;
      const paths = Object.keys(next);
      let total = paths.reduce((size, key) => size + next[key].length, 0);
      for (const key of paths) {
        if (total <= 24 * 1024 * 1024 || key === path) break;
        total -= next[key].length;
        delete next[key];
      }
      return next;
    });
  }, []);

  const loadLocalFallback = useCallback((path?: string | null, needed?: () => boolean, onUnavailable?: () => void) => {
    if (!isTauri() || !path || unavailableLocalArt.current.has(path)) {
      onUnavailable?.();
      return;
    }
    if (localArtRef.current[path]) return;
    const queued = pendingLocalArt.current.get(path);
    if (queued) {
      if (queued.needed) queued.needed = needed;
      if (onUnavailable) queued.onUnavailable = onUnavailable;
      return;
    }
    const request = { needed, onUnavailable };
    pendingLocalArt.current.set(path, request);
    localReadQueue.current = localReadQueue.current.then(async () => {
      try {
        if (!request.needed || request.needed()) {
          cacheLocalArtwork(path, await api.readLocalImageDataUrl(path));
        }
      } catch {
        unavailableLocalArt.current.add(path);
        request.onUnavailable?.();
      } finally {
        pendingLocalArt.current.delete(path);
      }
    });
  }, [cacheLocalArtwork]);

  const requestArtwork = useCallback((game: Game, needed?: () => boolean) => {
    const id = game.id;
    if (!isTauri() || !appDataRef.current.settings.autoFetchArtwork || attemptedArtwork.current.has(id)) return;
    if (pendingArtwork.current.has(id)) {
      if (pendingArtwork.current.get(id)) pendingArtwork.current.set(id, needed);
      return;
    }
    pendingArtwork.current.set(id, needed);
    artworkQueue.current = artworkQueue.current.then(async () => {
      try {
        const stillNeeded = pendingArtwork.current.get(id);
        if (!appDataRef.current.settings.autoFetchArtwork || (stillNeeded && !stillNeeded())) return;
        const previous = appDataRef.current.artworkCache[id];
        attemptedArtwork.current.add(id);
        const art = await api.resolveArtwork(game);
        if (!art?.coverUrl) return;
        const current = appDataRef.current;
        if (current.artworkCache[id] !== previous || (game.isCustom && !current.customGames.some((custom) => custom.id === id))) return;
        await persist({
          ...current,
          artworkCache: { ...current.artworkCache, [id]: { ...art, localPath: previous?.localPath } },
        });
      } catch {
        // La prossima scansione consente un nuovo tentativo.
      } finally {
        pendingArtwork.current.delete(id);
      }
    });
  }, [persist]);

  const ensureCover = (game: Game, needed?: () => boolean, failedImage?: string) => {
    const manual = appData.artworkCache[game.id]?.localPath;
    const path = manual || game.localCoverPath;
    if (path && (manual || !game.coverUrl || /(?:library_)?header\.jpg$/i.test(path))
      && !failedImage?.startsWith("data:") && !brokenUrls[path] && !localArtMap[path] && !unavailableLocalArt.current.has(path)) {
      loadLocalFallback(path, needed, () => {
        if (!resolveCover(game, failedImage)) requestArtwork(game, needed);
      });
      return;
    }
    if (resolveCover(game, failedImage)) return;
    if (path && !failedImage?.startsWith("data:") && !brokenUrls[path]) {
      loadLocalFallback(path, needed, () => requestArtwork(game, needed));
    } else {
      requestArtwork(game, needed);
    }
  };
  const ensureCoverRef = useRef(ensureCover);
  ensureCoverRef.current = ensureCover;

  const runScan = useCallback(
    async () => {
      if (scanInProgress.current) return;
      if (!isTauri()) {
        notify("Apri Nexus Launcher come app desktop Tauri per scansionare i giochi installati.", true);
        return;
      }
      scanInProgress.current = true;
      unavailableLocalArt.current.clear();
      attemptedArtwork.current.clear();
      setScanning(true);
      try {
        const res = await api.scanAllGames();
        const direct = new Set(res.nexusDirectLaunch);
        setGames(res.games.map((game) => ({ ...game, nexusDirectLaunch: direct.has(game.id) })));
        setSteamPlaytime(res.steamPlaytime ?? {});
        setInstallSizes({});
        setInvalidHeroes({});
        const total = res.games.length + appDataRef.current.customGames.length;
        const warnings = res.warnings;
        notify(`Libreria aggiornata: ${total} giochi trovati. ${warnings.join(" ")}`.trim(), warnings.length > 0);
        setBrokenUrls({});
      } catch (err) {
        notify(`Errore scansione: ${String(err)}`, true);
      } finally {
        setScanning(false);
        scanInProgress.current = false;
      }
    },
    [notify]
  );

  const refreshSystemStatus = useCallback(async () => {
    if (!isTauri()) return;
    try {
      const st = await api.getSystemStatus();
      setSystemStatus(st);
    } catch {
      // ignore
    }
  }, []);

  // Initial boot
  useEffect(() => {
    let mounted = true;
    (async () => {
      if (!isTauri()) return;
      try {
        const loaded = await api.loadAppData();
        if (!mounted) return;
        appDataRef.current = loaded;
        setAppData(loaded);
        if (loaded.settings.defaultTab) {
          const preferredTab = loaded.settings.defaultTab as TabId;
          const known = TABS.includes(preferredTab) || STORE_TABS.some(tab => tab.id === preferredTab);
          setActiveTab(known ? preferredTab : "all");
        }
        await Promise.all([runScan(), refreshSystemStatus()]);
      } catch (err) {
        notify(`Errore inizializzazione: ${String(err)}`, true);
      }
    })();
    return () => {
      mounted = false;
    };
  }, [notify, refreshSystemStatus, runScan]);

  // Load News lazily
  const loadNews = useCallback(async () => {
    if (!isTauri()) return;
    const request = ++newsRequest.current;
    setNewsLoading(true);
    try {
      const items = await api.fetchNewsFeeds(appDataRef.current.settings.rssFeeds);
      if (request !== newsRequest.current) return;
      setNewsItems(items);
      setNewsSource((source) => items.some((item) => item.source === source) ? source : "Tutte");
    } catch (err) {
      if (request === newsRequest.current) notify(`Errore caricamento Notizie: ${String(err)}`, true);
    } finally {
      if (request === newsRequest.current) setNewsLoading(false);
    }
  }, [notify]);

  useEffect(() => {
    if (activeTab === "news") void loadNews();
  }, [activeTab, appData.settings.rssFeeds, loadNews]);

  useEffect(() => {
    if (activeTab === "settings") void refreshSystemStatus();
  }, [activeTab, refreshSystemStatus]);

  // Filtered library list
  const visibleGames = useMemo(() => {
    const hiddenSet = new Set(activeProfile?.hidden ?? []);
    const list = enrichedGames.filter((g) => appData.settings.showHidden || !hiddenSet.has(g.id));
    // Sort: recently played first, then alphabetical
    return list.sort((a, b) => {
      const ta = a.lastPlayedTs ?? 0;
      const tb = b.lastPlayedTs ?? 0;
      if (ta !== tb) return tb - ta;
      return a.title.localeCompare(b.title, "it");
    });
  }, [activeProfile, appData.settings.showHidden, enrichedGames]);

  const isLibraryTab = activeTab === "all";
  const storeTab = STORE_TABS.find((tab) => tab.id === activeTab);
  const mainTab = storeTab ? "apps" : activeTab;
  const storeGames = storeTab ? visibleGames.filter((game) => !game.isCustom && game.platform === storeTab.id) : [];
  const launchLocal = async (id: string) => {
    const game = storeGames.find(g=>g.id===id);
    if(game) await launchGame(game);
  };
  const [starting,setStarting]=useState<Game|null>(null);
  const pendingLaunch=useRef(0);
  const cancelLaunch=useCallback(()=>{
    if(!pendingLaunch.current)return;
    void invoke("cancel_launch",{token:pendingLaunch.current});
    pendingLaunch.current=0;
    setStarting(null);
  },[]);
  const returnHome=useCallback(()=>{
    cancelLaunch();
    setQuick(null);setRoute(null);
    setDetailsGame(null); setActiveArticle(null); setPowerOpen(false); setAddGameOpen(false); setProfileOpen(false);
    setActiveTab("all");
    requestAnimationFrame(()=>{if(!document.querySelector(".modal-backdrop"))document.querySelector<HTMLElement>(".play-btn")?.focus({preventScroll:true})});
  },[cancelLaunch]);
  useEffect(()=>{
    if(!isTauri())return;
    syncCombo();
    const beat=()=>{void invoke("console_heartbeat")};
    beat();
    window.addEventListener("nexus-ping",beat);
    const listeners=[
      listen("console-home",returnHome),listen("console-quick",()=>{returnHome();setQuick("menu")}),listen("console-cancel",cancelLaunch),
      listen("exit-requested", () => { void requestExitRef.current(); }),
      listen<number>("game-ready",event=>{
        if(event.payload===pendingLaunch.current){pendingLaunch.current=0;setStarting(null);}
      }),
      listen<number>("game-timeout",event=>{
        if(event.payload===pendingLaunch.current){
          pendingLaunch.current=0;setStarting(null);
          notify("Attesa terminata. Controlla se il client richiede l’accesso o un aggiornamento.",true);
        }
      }),
    ];
    return ()=>{window.removeEventListener("nexus-ping",beat);listeners.forEach(off=>void off.then(fn=>fn()))};
  },[returnHome,cancelLaunch,notify]);

  useEffect(() => {
    if (focusedIdx >= visibleGames.length) {
      setFocusedIdx(Math.max(0, visibleGames.length - 1));
    }
  }, [focusedIdx, visibleGames.length]);

  const focusedGame = isLibraryTab ? visibleGames[focusedIdx] ?? null : null;
  const heroBg = resolveHero(focusedGame);
  const inspectedGame = detailsGame ?? focusedGame;
  const rejectHero = (broken: boolean) => {
    if (!heroBg || !focusedGame) return;
    const manual = appData.artworkCache[focusedGame.id]?.localPath;
    const key = heroBg.startsWith("data:")
      ? [manual, focusedGame.localHeroPath, focusedGame.localCoverPath]
          .find(path => path && localArtMap[path] === heroBg)
      : heroBg;
    if (key) {
      const mark = broken ? setBrokenUrls : setInvalidHeroes;
      mark(previous => ({ ...previous, [key]: true }));
    }
  };

  useEffect(() => {
    if (!isTauri() || !inspectedGame || inspectedGame.sizeBytes || cachedSizes.current[inspectedGame.id] !== undefined) return;
    let active = true;
    const game = inspectedGame;
    const timer = window.setTimeout(() => {
      sizeQueue.current = sizeQueue.current.then(async () => {
        if (!active || cachedSizes.current[game.id] !== undefined) return;
        const size = await api.getInstallSize(game).catch(() => null);
        setInstallSizes((previous) => ({ ...previous, [game.id]: size ?? null }));
      });
    }, 330);
    return () => { active = false; window.clearTimeout(timer); };
  }, [inspectedGame]);

  const gameSize = (game: Game) => {
    if (game.sizeBytes) return formatSize(game.sizeBytes);
    const result = installSizes[game.id];
    if (!result) return result === null || !isTauri() ? "—" : "Calcolo…";
    return `${result.partial ? "≥ " : ""}${formatSize(result.bytes)}`;
  };
  const gameTime = (game: Game) => formatPlaytime(steamPlaytime[game.id] ?? recordedPlaytime[game.id]);

  useEffect(() => {
    const carousel = carouselRef.current;
    if (!carousel || !isTauri()) return;
    const nearby = new Set<Element>();
    const byId = new Map(visibleGames.map((game) => [game.id, game]));
    const observer = new IntersectionObserver((entries) => {
      for (const entry of entries) {
        if (entry.isIntersecting) {
          nearby.add(entry.target);
          const game = byId.get((entry.target as HTMLElement).dataset.gameId ?? "");
          if (game) ensureCoverRef.current(game, () => nearby.has(entry.target));
        } else {
          nearby.delete(entry.target);
        }
      }
    }, { root: carousel, rootMargin: "0px 180px" });
    carousel.querySelectorAll("[data-game-id]").forEach((card) => observer.observe(card));
    return () => {
      observer.disconnect();
      nearby.clear();
    };
  }, [appData.settings.autoFetchArtwork, isLibraryTab, visibleGames]);

  useEffect(() => {
    if (!focusedGame) return;
    const path = appData.artworkCache[focusedGame.id]?.localPath || focusedGame.localHeroPath;
    if (path) loadLocalFallback(path);
    if (heroBg) return;
    let active = true;
    const timer = window.setTimeout(() => requestArtwork(focusedGame, () => active), 400);
    return () => { active = false; window.clearTimeout(timer); };
  }, [appData.artworkCache, focusedGame, heroBg, loadLocalFallback, requestArtwork]);

  // Scroll active card into view
  useEffect(() => {
    const behavior = window.matchMedia("(prefers-reduced-motion: reduce)").matches ? "auto" : "smooth";
    const card = carouselRef.current?.querySelector<HTMLElement>(".game-card.focused");
    if (document.activeElement?.classList.contains("game-card")) card?.focus({ preventScroll: true });
    card?.scrollIntoView({ block: "nearest", inline: "nearest", behavior });
  }, [focusedGame?.id, focusedIdx]);

  const launchGame = useCallback(
    async (game: Game) => {
      if(pendingLaunch.current) return;
      sfx("launch");
      if (!isTauri()) {
        notify(`Modalità anteprima web: avvio reale disponibile nell'app Windows (${game.title}).`);
        return;
      }
      const token=Date.now();
      pendingLaunch.current=token;
      setStarting(game);
      setActiveTab("all");
      try {
        await new Promise<void>(resolve=>requestAnimationFrame(()=>requestAnimationFrame(()=>resolve())));
        if(pendingLaunch.current!==token)return;
        await api.launchGame(game, activeProfile.id, token);
        if (game.launchTarget.startsWith("steam://install/")) return;

        // Record play stat
        const nowTs = Math.floor(Date.now() / 1000);
        const nextProfiles = appDataRef.current.profiles.map((p) => {
          if (p.id !== activeProfile.id) return p;
          const prev = p.playStats[game.id] ?? { playCount: 0, lastPlayedTs: null };
          return {
            ...p,
            playStats: {
              ...p.playStats,
              [game.id]: { ...prev, lastPlayedTs: nowTs },
            },
          };
        });
        await persist({ ...appDataRef.current, profiles: nextProfiles });
      } catch (err) {
        if(pendingLaunch.current===token){pendingLaunch.current=0;setStarting(null);}
        notify(`Errore avvio ${game.title}: ${String(err)}`, true);
      }
    },
    [activeProfile?.id, notify, persist, sfx]
  );

  const toggleHidden = useCallback(
    async (game: Game) => {
      const nextProfiles = appDataRef.current.profiles.map((p) => {
        if (p.id !== activeProfile.id) return p;
        const exists = p.hidden.includes(game.id);
        return {
          ...p,
          hidden: exists ? p.hidden.filter((id) => id !== game.id) : [...p.hidden, game.id],
        };
      });
      await persist({ ...appDataRef.current, profiles: nextProfiles });
      setDetailsGame(null);
    },
    [activeProfile?.id, persist]
  );

  // Keyboard & Gamepad navigation
  const anyModalOpen = !!(quick || starting || detailsGame || activeArticle || powerOpen || addGameOpen || profileOpen || exitPrompt);

  const openTab = (tab: TabId) => {
    sfx("tab");
    setRoute(null);
    setSelectedApp(null);
    setActiveTab(tab);
    setFocusedIdx(0);
  };

  const goBack = useCallback(() => {
    if(document.querySelector(".store-dialog"))return;
    if (exitPrompt) {
      if (!exitBusy) setExitPrompt(null);
      return;
    }
    const cancelPower = document.querySelector<HTMLButtonElement>(".modal-backdrop .dock-cancel");
    if (cancelPower) {
      cancelPower.click();
      return;
    }
    if(quick){setQuick(null);return;}
    if(starting){cancelLaunch();return;}
    if (activeTab === "all" && !anyModalOpen) return;
    sfx("back");
    if (anyModalOpen) {
      setDetailsGame(null);
      setActiveArticle(null);
      setPowerOpen(false);
      setAddGameOpen(false);
      setProfileOpen(false);
    } else if (storeTab && !route) {
      setActiveTab("apps");
    } else if (activeTab === "apps" && selectedApp) {
      setSelectedApp(null);
    } else {
      setActiveTab("all");
    }
  }, [quick, activeTab, anyModalOpen, selectedApp, sfx, starting, cancelLaunch, exitPrompt, exitBusy, storeTab, route]);

  const switchTabByDelta = useCallback(
    (delta: number) => {
      sfx("tab");
      setRoute(null);
      setSelectedApp(null);
      (document.activeElement as HTMLElement | null)?.blur();
      const idx = TABS.indexOf(mainTab);
      setActiveTab(TABS[(idx + delta + TABS.length) % TABS.length]);
      setFocusedIdx(0);
    },
    [sfx, mainTab]
  );

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      const target = e.target as HTMLElement | null;
      const inInput = target?.closest("input, textarea, select, [contenteditable='true']");

      if(e.key==="Escape" && document.querySelector(".store-dialog")){e.preventDefault();return;}
      if (e.key === "Escape") {
        goBack();
        return;
      }

      if (inInput || e.ctrlKey || e.altKey || e.metaKey) return;

      if (e.key.startsWith("Arrow")) {
        const dir = e.key.slice(5).toLowerCase() as Dir;
        const library = isLibraryTab && visibleGames.length > 0 && !anyModalOpen;
        const inRow = library && !padFocused();
        e.preventDefault();
        if (inRow && (dir === "left" || dir === "right")) {
          sfx("move");
          setFocusedIdx(i => Math.max(0, Math.min(visibleGames.length - 1, i + (dir === "right" ? 1 : -1))));
        } else if (inRow && dir === "up") {
          padFocus(document.querySelector<HTMLElement>(".play-btn"));
        } else if (library && dir === "down" && target?.closest(".hero-actions, .carousel-header")) {
          padFocus(carouselRef.current?.querySelector<HTMLElement>(".game-card.focused"));
        } else if (!inRow) {
          padMove(dir);
        }
        return;
      }

      if (anyModalOpen) return;

      if (e.key === "q" || e.key === "Q" || e.key === "[") {
        switchTabByDelta(-1);
      } else if (e.key === "e" || e.key === "E" || e.key === "]") {
        switchTabByDelta(1);
      } else if (isLibraryTab && visibleGames.length > 0) {
        if (e.key === "Enter" && !target?.closest("button, a, select, video")) {
          e.preventDefault(); // evita anche il click sul pulsante che ha il focus
          if (e.repeat) return;
          if (focusedGame) void launchGame(focusedGame);
        } else if (e.key === "x" || e.key === "X" || e.key === "i" || e.key === "I") {
          sfx("select");
          setDetailsGame(focusedGame);
        }
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [anyModalOpen, focusedGame, goBack, isLibraryTab, launchGame, sfx, switchTabByDelta, visibleGames.length]);

  // Native Gamepad polling loop (XInput / DualSense / Switch Pro)
  useEffect(() => {
    let raf = 0;
    const prevButtons = padButtonsRef.current;

    const onConn = (ev: GamepadEvent) => setGamepadName(ev.gamepad.id.slice(0, 26));
    const onDisc = () => {
      prevButtons.length = 0;
      setGamepadName(null);
    };
    window.addEventListener("gamepadconnected", onConn);
    window.addEventListener("gamepaddisconnected", onDisc);

    const poll = (now: number) => {
      const pads = navigator.getGamepads?.() ?? [];
      const pad = pads.find(Boolean);
      // Ignora il pad mentre Nexus e' in secondo piano (es. durante un gioco)
      if (pad && (!document.hasFocus() || (window as any).__cursor)) {
        pad.buttons.forEach((b, i) => {
          prevButtons[i] = b.pressed;
        });
      } else if (pad) {
        if (!gamepadName) setGamepadName(pad.id.slice(0, 26));
        const pressed = (idx: number) => !!pad.buttons[idx]?.pressed;
        const justPressed = (idx: number) => pressed(idx) && !prevButtons[idx];

        const storeDialog=!!document.querySelector(".store-dialog");
        const chord = storeDialog || [4,5,8,9,10,11].filter(pressed).length >= 2;
        if (!chord && !anyModalOpen && justPressed(4)) switchTabByDelta(-1); // LB
        if (!chord && !anyModalOpen && justPressed(5)) switchTabByDelta(1); // RB
        if (!chord && !anyModalOpen && justPressed(9)) {
          sfx("tab");
          setQuick("menu");
        }
        const ax = pad.axes[0] ?? 0;
        const ay = pad.axes[1] ?? 0;
        const tick = now - padAxisTimeRef.current > 220;
        const dir: Dir | null =
          justPressed(12) || (ay < -0.55 && tick) ? "up"
          : justPressed(13) || (ay > 0.55 && tick) ? "down"
          : justPressed(14) || (ax < -0.55 && tick) ? "left"
          : justPressed(15) || (ax > 0.55 && tick) ? "right"
          : null;
        const focused = padFocused();
        const inCarousel = !storeDialog && !anyModalOpen && isLibraryTab && !focused && visibleGames.length > 0;

        if (justPressed(1)) { // B -> chiude, poi torna ai giochi
          focused?.blur();
          goBack();
        }

        if (dir) {
          padAxisTimeRef.current = now;
          sfx("move");
          if (inCarousel) {
            if (dir === "left") setFocusedIdx((i) => Math.max(0, i - 1));
            else if (dir === "right") setFocusedIdx((i) => Math.min(visibleGames.length - 1, i + 1));
            else if (dir === "up") padFocus(document.querySelector<HTMLElement>(".play-btn"));
          } else if (!anyModalOpen && isLibraryTab && visibleGames.length > 0 &&
              dir === "down" && focused?.closest(".hero-actions, .carousel-header")) {
            focused.blur(); // torna alla fila dei giochi
          } else {
            padMove(dir);
          }
        }

        if (justPressed(0)) { // A -> conferma
          if (inCarousel && focusedGame) void launchGame(focusedGame);
          else if (focused) focused.click();
          else padMove("down");
        }
        if (inCarousel && justPressed(2)) { // X -> Dettagli
          sfx("select");
          setDetailsGame(focusedGame);
        }

        // Levetta destra: scorre pagine e finestre
        const ry = pad.axes[3] ?? 0;
        if (Math.abs(ry) > 0.3) {
          document.querySelector(anyModalOpen ? ".modal-card" : ".scroll-page")?.scrollBy(0, ry * 18);
        }

        pad.buttons.forEach((b, i) => {
          prevButtons[i] = b.pressed;
        });
      }
      raf = requestAnimationFrame(poll);
    };
    raf = requestAnimationFrame(poll);
    return () => {
      cancelAnimationFrame(raf);
      window.removeEventListener("gamepadconnected", onConn);
      window.removeEventListener("gamepaddisconnected", onDisc);
    };
  }, [anyModalOpen, focusedGame, gamepadName, goBack, isLibraryTab, launchGame, sfx, switchTabByDelta, visibleGames.length]);

  // News filters
  const newsSources = useMemo(
    () => ["Tutte", ...Array.from(new Set(newsItems.map((n) => n.source)))],
    [newsItems]
  );
  const filteredNews = useMemo(
    () => (newsSource === "Tutte" ? newsItems : newsItems.filter((n) => n.source === newsSource)),
    [newsItems, newsSource]
  );

  const requestExit = useCallback(async () => {
    if (exitInFlight.current) return;
    if (!isTauri()) {
      notify("Azione di sistema 'exit' disponibile solo nell'app Windows compilata.");
      return;
    }
    const settings = appDataRef.current.settings;
    const autoClose = settings.autoCloseLaunchers ?? true;
    const onlyNexus = settings.closeOnlyNexusStarted ?? true;
    if (!autoClose) {
      exitInFlight.current = true;
      try {
        await api.exitApp({ closeLaunchers: false, onlyNexusStarted: onlyNexus, forceClose: false });
      } catch (err) {
        exitInFlight.current = false;
        notify(`Errore chiusura Nexus: ${String(err)}`, true);
      }
      return;
    }
    try {
      const check = await api.checkExitActivity(onlyNexus);
      if (check.shouldPrompt) {
        setPowerOpen(false);
        setExitPrompt(check);
        return;
      }
      exitInFlight.current = true;
      setExitBusy(true);
      await api.exitApp({ closeLaunchers: true, onlyNexusStarted: onlyNexus, forceClose: false });
    } catch (err) {
      exitInFlight.current = false;
      setExitBusy(false);
      notify(`Errore chiusura Nexus: ${String(err)}`, true);
    }
  }, [notify]);
  requestExitRef.current = requestExit;

  const handleExitChoice = useCallback(async (choice: "force" | "keep" | "cancel") => {
    if (exitBusy) return;
    if (choice === "cancel") {
      setExitPrompt(null);
      return;
    }
    const onlyNexus = appDataRef.current.settings.closeOnlyNexusStarted ?? true;
    exitInFlight.current = true;
    setExitBusy(true);
    try {
      await api.exitApp({
        closeLaunchers: choice === "force",
        onlyNexusStarted: onlyNexus,
        forceClose: choice === "force",
      });
    } catch (err) {
      exitInFlight.current = false;
      setExitBusy(false);
      setExitPrompt(null);
      notify(`Errore chiusura Nexus: ${String(err)}`, true);
    }
  }, [exitBusy, notify]);

  const handlePowerAction = async (
    action: "exit" | "minimize" | "desktop" | "lock" | "sleep" | "restart" | "shutdown" | "taskmgr"
  ) => {
    setPowerOpen(false);
    if (!isTauri()) {
      notify(`Azione di sistema '${action}' disponibile solo nell'app Windows compilata.`);
      return;
    }
    try {
      if (action === "exit") return await requestExit();
      if (action === "minimize") return await api.minimizeWindow();
      if (action === "desktop") {
        await api.launchWindowsDesktop();
        notify("Desktop di Windows (explorer.exe) avviato.");
        return;
      }
      await api.systemPowerAction(action);
    } catch (err) {
      notify(`Errore comando di sistema: ${String(err)}`, true);
    }
  };

  const handleAddCustomGame = async (
    title: string,
    exePath: string,
    args: string,
    coverPath: string | null
  ) => {
    const id = `custom:${Date.now()}`;
    const newGame: Game = {
      id,
      title,
      platform: "custom",
      launchTarget: exePath,
      launchArgs: args || null,
      installDir: exePath.slice(0, Math.max(exePath.lastIndexOf("\\"), exePath.lastIndexOf("/")) + 1) || null,
      externalId: null,
      coverUrl: null,
      heroUrl: null,
      logoUrl: null,
      localCoverPath: coverPath,
      localHeroPath: coverPath,
      sizeBytes: null,
      lastPlayedTs: null,
      playCount: 0,
      isCustom: true,
      genre: null,
    };
    const nextData: AppData = {
      ...appDataRef.current,
      customGames: [...appDataRef.current.customGames, newGame],
    };
    await persist(nextData);
    setAddGameOpen(false);
  };

  const handlePickArtworkForGame = async (game: Game) => {
    if (!isTauri()) return;
    try {
      const path = await api.pickImageFile();
      if (!path) return;
      const dataUrl = await api.readLocalImageDataUrl(path);
      unavailableLocalArt.current.delete(path);
      setBrokenUrls((previous) => {
        if (!previous[path]) return previous;
        const next = { ...previous };
        delete next[path];
        return next;
      });
      cacheLocalArtwork(path, dataUrl);
      const current = appDataRef.current;
      let saved: boolean;
      if (game.isCustom) {
        const nextCustom = current.customGames.map((c) =>
          c.id === game.id ? { ...c, localCoverPath: path, localHeroPath: path } : c
        );
        saved = await persist({ ...current, customGames: nextCustom });
      } else {
        saved = await persist({
          ...current,
          artworkCache: { ...current.artworkCache, [game.id]: { ...current.artworkCache[game.id], localPath: path } },
        });
      }
      if (saved) notify("Copertina aggiornata.");
    } catch (err) {
      notify(`Errore immagine: ${String(err)}`, true);
    }
  };

  const handleAutoArtworkForGame = async (game: Game) => {
    if (!isTauri()) return;
    try {
      const art = await api.resolveArtwork(game);
      if (!art) {
        notify("Nessuna copertina HD trovata su Steam per questo titolo.", true);
        return;
      }
      const current = appDataRef.current;
      if (game.isCustom && !current.customGames.some((custom) => custom.id === game.id)) return;
      const saved = await persist({
        ...current,
        customGames: game.isCustom
          ? current.customGames.map((custom) => custom.id === game.id ? { ...custom, localCoverPath: null, localHeroPath: null } : custom)
          : current.customGames,
        artworkCache: { ...current.artworkCache, [game.id]: art },
      });
      if (saved) notify("Artwork HD aggiornato.");
    } catch (err) {
      notify(`Errore ricerca artwork: ${String(err)}`, true);
    }
  };

  const handleRemoveCustom = async (game: Game) => {
    const current = appDataRef.current;
    const artworkCache = { ...current.artworkCache };
    delete artworkCache[game.id];
    const profiles = current.profiles.map((profile) => {
      const playStats = { ...profile.playStats };
      delete playStats[game.id];
      return {
        ...profile, playStats,
        hidden: profile.hidden.filter((id) => id !== game.id),
      };
    });
    await persist({
      ...current, profiles, artworkCache,
      customGames: current.customGames.filter((c) => c.id !== game.id),
    });
    setDetailsGame(null);
  };

  const handleAddFeed = async () => {
    let url: URL | undefined;
    try { url = new URL(newFeedUrl.trim()); } catch { /* Input incompleto */ }
    if (!newFeedName.trim() || !url || !["http:", "https:"].includes(url.protocol)) {
      notify("Inserisci un nome e un URL RSS valido (https://…).", true);
      return;
    }
    const nextFeeds = [
      ...appDataRef.current.settings.rssFeeds,
      {
        id: `feed-${Date.now()}`,
        name: newFeedName.trim(),
        url: url.href,
        enabled: true,
      },
    ];
    const saved = await persist({
      ...appDataRef.current,
      settings: { ...appDataRef.current.settings, rssFeeds: nextFeeds },
    });
    setNewFeedName("");
    setNewFeedUrl("");
    if (saved) notify("Feed RSS aggiunto.");
  };

  return (
    <div className="app-shell">
      <Backdrop hero={heroBg} cover={focusedGame && resolveCover(focusedGame)} onReject={rejectHero} />

      <header className="topbar">
        <div className="topbar-inner">
          <div className="brand"><NexusLogo size={36} /><span>NEXUS</span></div>
          <MainNavigation active={mainTab} onSelect={openTab} />
          <div className="top-right">
            <button type="button" className="btn-icon" title="Menu rapido · Menu sul controller" aria-label="Menu rapido" onClick={()=>setQuick("menu")}><svg width="19" height="19" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round"><path d="M3 6h4m4 0h10M3 12h10m4 0h4M3 18h4m4 0h10"/><circle cx="9" cy="6" r="2"/><circle cx="15" cy="12" r="2"/><circle cx="9" cy="18" r="2"/></svg></button>
            <button type="button" className="avatar-btn" title={activeProfile.name} aria-label={`Profilo: ${activeProfile.name}`}
              onClick={() => setProfileOpen(true)}>
              <span className="avatar" style={{ background: activeProfile.avatarColor }} aria-hidden="true">
                {activeProfile.avatarLetter}
              </span>
              <span className="avatar-name">{activeProfile.name}</span>
            </button>
            <button type="button" className="btn-icon power" title="Alimentazione & Sistema"
              aria-label="Alimentazione & Sistema" onClick={() => setPowerOpen(true)}>
              <PowerIcon size={16} />
            </button>
            <div className="toolbar-status">
              {gamepadName && (
                <span className="status-chip online" title={gamepadName} aria-label={`Controller: ${gamepadName}`}>
                  <GamepadIcon size={15} />
                </span>
              )}
              {systemStatus?.batteryPercent != null && (
                <span className="status-chip" title={systemStatus.batteryCharging ? "Batteria in carica" : "Batteria"}>
                  {systemStatus.batteryPercent}%
                </span>
              )}
              <span className="clock-text">{clock}</span>
            </div>
          </div>
        </div>
      </header>

      {/* MAIN AREA */}
      <main key={activeTab} className="main-area">
        {/* LIBRARY TABS */}
        {isLibraryTab && (
          <section className="library-stage">
            {visibleGames.length === 0 ? (
              <div className="empty-state">
                <h3>
                  {scanning
                    ? "Scansione dei giochi installati…"
                    : "Nessun gioco trovato"}
                </h3>
                <p>
                  {isTauri()
                    ? "Nexus scansiona automaticamente Steam, Xbox / Game Pass, Epic Games e GOG. Puoi anche aggiungere qualsiasi file .exe manualmente."
                    : "Apri l’app desktop di Nexus Launcher per scansionare i giochi installati."}
                </p>
                <div className="action-row">
                  <button className="btn-primary" onClick={() => runScan()} disabled={scanning}>
                    <RefreshIcon size={16} /> Scansiona PC
                  </button>
                  <button className="btn-secondary" onClick={() => setAddGameOpen(true)}>
                    <PlusIcon size={16} /> Aggiungi gioco (.exe)
                  </button>
                </div>
              </div>
            ) : (
              <>
                {focusedGame && (
                  <div className="hero-spotlight">
                    <div className="hero-copy" key={focusedGame.id}>
                      <PlatformBadge platform={focusedGame.platform} />
                      <h1 className="hero-title" title={focusedGame.title}>{focusedGame.title}</h1>
                      <div className="info-cards">
                        <div><small>Ultimo avvio</small><strong>{formatLastPlayed(focusedGame.lastPlayedTs)}</strong></div>
                        <div><small>Ore di gioco</small><strong>{gameTime(focusedGame)}</strong></div>
                        <div><small>Dimensione installata</small><strong>{gameSize(focusedGame)}</strong></div>
                      </div>
                    </div>
                    <div className="hero-actions">
                      <button className="btn-primary play-btn" onClick={() => launchGame(focusedGame)}>
                        <PlayIcon size={22} /> Gioca
                      </button>
                      <button className="btn-secondary round-btn" aria-label="Dettagli" title="Dettagli" onClick={() => setDetailsGame(focusedGame)}>
                        <InfoIcon size={21} />
                      </button>
                    </div>
                  </div>
                )}
                <div className="carousel-header">
                  <h2>Libreria <span>{visibleGames.length}</span></h2>
                  <div className="toolbar-actions">
                    <button className="btn-icon" title="Aggiorna libreria" aria-label="Aggiorna libreria"
                      onClick={() => void runScan()} disabled={scanning}>
                      <RefreshIcon size={17} className={scanning ? "spin" : undefined} />
                    </button>
                    <button className="btn-icon" title="Aggiungi gioco" aria-label="Aggiungi gioco"
                      onClick={() => setAddGameOpen(true)}>
                      <PlusIcon size={19} />
                    </button>
                  </div>
                </div>
                <div className="carousel-strip" ref={carouselRef}>
                  {visibleGames.map((g, idx) => {
                    const cover = resolveCover(g);
                    const customPath = appData.artworkCache[g.id]?.localPath;
                    return (
                      <button
                        key={g.id}
                        title={g.title}
                        data-game-id={g.id}
                        tabIndex={idx === focusedIdx ? 0 : -1}
                        aria-current={idx === focusedIdx ? "true" : undefined}
                        style={{ animationDelay: `${Math.min(idx, 9) * 38}ms` }}
                        className={`game-card ${idx === focusedIdx ? "focused" : ""}`}
                        onClick={() => {
                          if (idx === focusedIdx) launchGame(g);
                          else { sfx("move"); setFocusedIdx(idx); }
                        }}
                      >
                        {cover ? (
                          <img
                            src={cover}
                            alt={g.title}
                            loading="lazy"
                            decoding="async"
                            onError={() => {
                              const path = customPath || g.localCoverPath;
                              if (cover.startsWith("data:")) {
                                if (path) setBrokenUrls((prev) => ({ ...prev, [path]: true }));
                              } else {
                                setBrokenUrls((prev) => ({ ...prev, [cover]: true }));
                              }
                              ensureCover(g, undefined, cover);
                            }}
                          />
                        ) : (
                          <div className="game-card-fallback"><strong>{g.title}</strong></div>
                        )}
                      </button>
                    );
                  })}
                </div>

              </>
            )}
          </section>
        )}

        {/* STORE TAB */}

        {activeTab === "apps" && (
          <AppsPage launchers={STORE_TABS} onLauncher={openTab} selected={selectedApp} onSelect={setSelectedApp} paused={anyModalOpen} notify={notify} />
        )}
        {storeTab && (
          <LauncherPage back={returnHome} key={storeTab.id+route?.stamp} initial={route?.id===storeTab.id?route.view:"client"} launcher={storeTab.id} name={storeTab.label} games={storeGames}
            paused={anyModalOpen} notify={notify} refreshGames={runScan} launchLocal={launchLocal} />
        )}

        {/* NEWS TAB */}
        {activeTab === "news" && (
          <section className="scroll-page">
            <div className="page-header">
              <h1>Notizie</h1>
              <button className="btn-secondary" onClick={loadNews} disabled={newsLoading}>
                <RefreshIcon size={16} className={newsLoading ? "spin" : undefined} /> Aggiorna feed
              </button>
            </div>
            <div className="pill-bar">
              {newsSources.map((src) => (
                <button
                  key={src}
                  className={`filter-pill ${newsSource === src ? "active" : ""}`}
                  onClick={() => setNewsSource(src)}
                >
                  {src}
                </button>
              ))}
            </div>
            {newsLoading ? (
              <div className="modal-loading"><div className="spinner" /><p>Lettura feed RSS…</p></div>
            ) : filteredNews.length === 0 ? (
              <p className="muted">Nessuna notizia disponibile.</p>
            ) : (
              <div className="card-grid">
                {filteredNews.map((n) => (
                  <button key={n.id} className="news-card" onClick={() => setActiveArticle(n)}>
                    {n.image && (
                      <div className="news-card-img">
                        <img src={n.image} alt={n.title} loading="lazy" />
                      </div>
                    )}
                    <div className="news-card-body">
                      <span className="news-source-tag">{n.source}</span>
                      <div className="news-card-title">{n.title}</div>
                      <p className="news-card-summary">{n.summary}</p>
                    </div>
                  </button>
                ))}
              </div>
            )}
          </section>
        )}

        {/* SETTINGS TAB */}
        {activeTab === "settings" && (
          <section className="scroll-page">
            <div className="page-header">
              <h1>Impostazioni</h1>
              <button className="btn-secondary" onClick={refreshSystemStatus}>
                <RefreshIcon size={16} /> Aggiorna stato
              </button>
            </div>

            <div className="settings-grid">
              {/* Appearance & UX */}
              <div className="settings-card">
                <h3>Aspetto &amp; Audio</h3>
                <div className="setting-row">
                  <div>
                    Colore accento
                    <small>Evidenziazione focus, schede e pulsanti</small>
                  </div>
                  <div className="color-dots" style={{ marginTop: 0 }}>
                    {ACCENTS.map((c) => (
                      <button
                        key={c}
                        aria-label={`Colore ${c}`}
                        aria-pressed={appData.settings.accentColor === c}
                        className={`color-dot ${appData.settings.accentColor === c ? "selected" : ""}`}
                        style={{ background: c, width: 24, height: 24 }}
                        onClick={() =>
                          persist({ ...appData, settings: { ...appData.settings, accentColor: c } })
                        }
                      />
                    ))}
                  </div>
                </div>
                <div className="setting-row">
                  <div>
                    Effetti sonori UI
                    <small>Suoni delicati durante la navigazione</small>
                  </div>
                  <button
                    className={`toggle-btn ${appData.settings.soundEnabled ? "on" : ""}`}
                    onClick={() =>
                      persist({
                        ...appData,
                        settings: { ...appData.settings, soundEnabled: !appData.settings.soundEnabled },
                      })
                    }
                  >
                    {appData.settings.soundEnabled ? "ATTIVI" : "SPENTI"}
                  </button>
                </div>
                <div className="setting-row">
                  <div>
                    Mostra giochi nascosti
                    <small>Visualizza anche i titoli nascosti dal profilo</small>
                  </div>
                  <button
                    className={`toggle-btn ${appData.settings.showHidden ? "on" : ""}`}
                    onClick={() =>
                      persist({
                        ...appData,
                        settings: { ...appData.settings, showHidden: !appData.settings.showHidden },
                      })
                    }
                  >
                    {appData.settings.showHidden ? "SI" : "NO"}
                  </button>
                </div>
                <div className="setting-row">
                  <div>
                    Copertine HD automatiche
                    <small>Recupera artwork da Steam per Epic/Xbox/GOG</small>
                  </div>
                  <button
                    className={`toggle-btn ${appData.settings.autoFetchArtwork ? "on" : ""}`}
                    onClick={() =>
                      persist({
                        ...appData,
                        settings: { ...appData.settings, autoFetchArtwork: !appData.settings.autoFetchArtwork },
                      })
                    }
                  >
                    {appData.settings.autoFetchArtwork ? "ATTIVO" : "SPENTO"}
                  </button>
                </div>
                <div className="setting-row">
                  <div>
                    Chiudi automaticamente i launcher alla chiusura di Nexus
                    <small>Chiude in modo pulito i client supportati quando esci volontariamente da Nexus</small>
                  </div>
                  <button
                    className={`toggle-btn ${(appData.settings.autoCloseLaunchers ?? true) ? "on" : ""}`}
                    onClick={() =>
                      persist({
                        ...appData,
                        settings: {
                          ...appData.settings,
                          autoCloseLaunchers: !(appData.settings.autoCloseLaunchers ?? true),
                        },
                      })
                    }
                  >
                    {(appData.settings.autoCloseLaunchers ?? true) ? "ATTIVO" : "SPENTO"}
                  </button>
                </div>
                {(appData.settings.autoCloseLaunchers ?? true) && (
                  <div className="setting-row">
                    <div>
                      Ambito chiusura automatica launcher
                      <small>
                        {(appData.settings.closeOnlyNexusStarted ?? true)
                          ? "Chiude solo i launcher avviati da Nexus"
                          : "Chiude tutti i launcher supportati aperti"}
                      </small>
                    </div>
                    <div className="scope-options">
                      <button
                        className={`toggle-btn ${(appData.settings.closeOnlyNexusStarted ?? true) ? "on" : ""}`}
                        onClick={() =>
                          persist({
                            ...appData,
                            settings: { ...appData.settings, closeOnlyNexusStarted: true },
                          })
                        }
                      >
                        Solo quelli avviati da Nexus
                      </button>
                      <button
                        className={`toggle-btn ${!(appData.settings.closeOnlyNexusStarted ?? true) ? "on" : ""}`}
                        onClick={() =>
                          persist({
                            ...appData,
                            settings: { ...appData.settings, closeOnlyNexusStarted: false },
                          })
                        }
                      >
                        Tutti i launcher supportati aperti
                      </button>
                    </div>
                  </div>
                )}
                <div className="action-row">
                  <button className="btn-secondary" onClick={async () => {
                    if (!isTauri()) return;
                    try {
                      const fs = await api.toggleFullscreen();
                      notify(fs ? "Schermo intero attivo" : "Modalità finestra attiva");
                    } catch (error) {
                      notify(String(error), true);
                    }
                  }}>
                    Attiva / Disattiva Schermo Intero
                  </button>
                </div>
              </div>

              <ConsoleControls/>
              {/* Windows Autostart & Shell Mode */}
              <div className="settings-card">
                <h3>Integrazione Windows</h3>
                <div className="setting-row">
                  <div>
                    Avvia Console Fullscreen con Windows
                    <small>All’accesso Nexus copre il desktop. Explorer resta disponibile.</small>
                  </div>
                  <button
                    className={`toggle-btn ${systemStatus?.autostartEnabled ? "on" : ""}`}
                    onClick={async () => {
                      if (!isTauri() || !systemStatus) return;
                      try {
                        await api.setAutostart(!systemStatus.autostartEnabled);
                        await refreshSystemStatus();
                        notify("Avvio automatico aggiornato.");
                      } catch (err) {
                        notify(String(err), true);
                      }
                    }}
                  >
                    {systemStatus?.autostartEnabled ? "ATTIVO" : "DISATTIVO"}
                  </button>
                </div>

                <div className="warning-banner">
                  <strong>Shell Windows</strong> · Sostituzione di Explorer disattivata.
                </div>

                <div className="action-row">
                  <button
                    disabled={!systemStatus?.shellIsNexus}
                    className={systemStatus?.shellIsNexus ? "btn-primary" : "btn-secondary"}
                    onClick={async () => {
                      if (!isTauri() || !systemStatus) return;
                      try {
                        await api.setShellMode(false);
                        await refreshSystemStatus();
                        notify("Desktop Windows ripristinato.");
                      } catch (err) {
                        notify(String(err), true);
                      }
                    }}
                  >
                    {systemStatus?.shellIsNexus ? "Ripristina explorer.exe" : "Shell disattivata"}
                  </button>
                  <button className="btn-secondary" onClick={() => handlePowerAction("desktop")}>
                    Apri Desktop Windows
                  </button>
                </div>

                {systemStatus && (
                  <div className="detail-path-box" style={{ marginTop: 4 }}>
                    <div>Steam: <strong>{systemStatus.steamRunning ? "In esecuzione" : "Chiuso"}</strong> · Epic: <strong>{systemStatus.epicRunning ? "In esecuzione" : "Chiuso"}</strong></div>
                    {systemStatus.totalRamGb != null && (
                      <div>RAM libera: <strong>{systemStatus.freeRamGb} GB / {systemStatus.totalRamGb} GB</strong></div>
                    )}
                    <div>File dati: <code>{systemStatus.dataFilePath}</code></div>
                  </div>
                )}
              </div>

              {/* RSS Feeds */}
              <div className="settings-card">
                <h3>Fonti Notizie (RSS)</h3>
                <div className="feed-list">
                  {appData.settings.rssFeeds.map((f) => (
                    <div key={f.id} className="feed-row">
                      <span>{f.name}</span>
                      <div style={{ display: "flex", gap: 6 }}>
                        <button
                          className={`toggle-btn ${f.enabled ? "on" : ""}`}
                          onClick={() => {
                            const nextFeeds = appData.settings.rssFeeds.map((x) =>
                              x.id === f.id ? { ...x, enabled: !x.enabled } : x
                            );
                            persist({
                              ...appData,
                              settings: { ...appData.settings, rssFeeds: nextFeeds },
                            });
                          }}
                        >
                          {f.enabled ? "ON" : "OFF"}
                        </button>
                        <button
                          className="toggle-btn"
                          onClick={() => {
                            const nextFeeds = appData.settings.rssFeeds.filter((x) => x.id !== f.id);
                            persist({
                              ...appData,
                              settings: { ...appData.settings, rssFeeds: nextFeeds },
                            });
                          }}
                        >
                          ×
                        </button>
                      </div>
                    </div>
                  ))}
                </div>
                <input
                  className="text-input"
                  value={newFeedName}
                  onChange={(e) => setNewFeedName(e.target.value)}
                  placeholder="Nome testata (es. TGCom24 Gaming)"
                />
                <input
                  className="text-input"
                  value={newFeedUrl}
                  onChange={(e) => setNewFeedUrl(e.target.value)}
                  placeholder="https://.../rss.xml"
                />
                <button className="btn-secondary" onClick={handleAddFeed}>
                  <PlusIcon size={16} /> Aggiungi feed RSS
                </button>
              </div>
            </div>
          </section>
        )}
      </main>

      {/* BOTTOM CONTROLLER LEGEND */}
      <footer className="bottom-bar">
        <div className="legend-group">
          <span className="legend-item"><span className="key-cap">L3</span><span className="key-cap">R3</span> Cursore</span>
          <span className="legend-item"><span className="key-cap">← →</span> Naviga</span>
          <span className="legend-item"><span className="key-cap">A</span> / <span className="key-cap">Invio</span> {isLibraryTab ? "Avvia" : "Seleziona"}</span>
          {isLibraryTab && <span className="legend-item"><span className="key-cap">X</span> Dettagli</span>}
          <span className="legend-item"><span className="key-cap">LB</span><span className="key-cap">RB</span> / <span className="key-cap">Q</span><span className="key-cap">E</span> Schede</span>
          <span className="legend-item"><span className="key-cap">B</span> / <span className="key-cap">Esc</span> Indietro</span>
        </div>
      </footer>

      {starting && !exitPrompt && (
        <Transition title={starting.title} art={resolveHero(starting) || resolveCover(starting)} onCancel={cancelLaunch} />
      )}
      {/* MODALS */}
      {quick && !exitPrompt && (
        <QuickMenu stores={STORE_TABS} onClose={() => setQuick(null)} home={returnHome}
          power={() => { setQuick(null); setPowerOpen(true); }}
          navigate={(id, view) => {
            setQuick(null);
            setRoute({ id, view, stamp: Date.now() });
            setActiveTab(id);
          }}
        />
      )}
      <ModalPresence>
        {detailsGame && (
          <GameDetailsModal
            game={detailsGame}
            playtime={gameTime(detailsGame)}
            installSize={gameSize(detailsGame)}
            heroSrc={resolveHero(detailsGame)}
            isHidden={activeProfile.hidden.includes(detailsGame.id)}
            onClose={() => setDetailsGame(null)}
            onLaunch={() => {
              setDetailsGame(null);
              launchGame(detailsGame);
            }}
            onToggleHidden={() => toggleHidden(detailsGame)}
            onOpenFolder={() => {
              if (detailsGame.installDir && isTauri()) {
                api.openFolder(detailsGame.installDir).catch((e) => notify(String(e), true));
              }
            }}
            onPickArtwork={() => handlePickArtworkForGame(detailsGame)}
            onAutoArtwork={() => handleAutoArtworkForGame(detailsGame)}
            onRemoveCustom={detailsGame.isCustom ? () => handleRemoveCustom(detailsGame) : undefined}
          />
        )}

        {activeArticle && (
          <NewsReaderModal
            item={activeArticle}
            onClose={() => setActiveArticle(null)}
            onOpenExternal={() => api.openUrl(activeArticle.link).catch((e) => notify(String(e), true))}
          />
        )}

        {powerOpen && (
          <PowerModal
            onClose={() => setPowerOpen(false)}
            onAction={handlePowerAction}
          />
        )}

        {addGameOpen && (
          <AddGameModal
            onClose={() => setAddGameOpen(false)}
            onPickExe={() => (isTauri() ? api.pickExecutableFile() : Promise.resolve(null))}
            onPickImage={() => (isTauri() ? api.pickImageFile() : Promise.resolve(null))}
            onSave={handleAddCustomGame}
          />
        )}

        {profileOpen && (
          <ProfileModal
            profiles={appData.profiles}
            activeId={activeProfile.id}
            onSelect={async (id) => {
              await persist({
                ...appData,
                settings: { ...appData.settings, activeProfileId: id },
              });
            }}
            onCreate={async (name, color) => {
              const p = {
                id: `p-${Date.now()}`,
                name,
                avatarColor: color,
                avatarLetter: name.charAt(0).toUpperCase(),
                hidden: [],
                playStats: {},
              };
              await persist({
                ...appData,
                profiles: [...appData.profiles, p],
                settings: { ...appData.settings, activeProfileId: p.id },
              });
            }}
            onClose={() => setProfileOpen(false)}
          />
        )}

        {exitPrompt && (
          <ExitConfirmModal
            activeGame={exitPrompt.activeGame}
            activeDownloads={exitPrompt.activeDownloads}
            warnings={exitPrompt.warnings}
            busy={exitBusy}
            onChoice={handleExitChoice}
          />
        )}
      </ModalPresence>

      {toast && (
        <div className={`toast ${toast.error ? "error" : ""}`} role={toast.error ? "alert" : "status"}>
          {toast.msg}
        </div>
      )}
    </div>
  );
}
