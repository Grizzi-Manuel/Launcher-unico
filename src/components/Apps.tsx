import { useEffect, useRef } from "react";
import { api, isTauri } from "../api";
import { EmbeddedPage, reloadEmbeddedPage, type StoreId } from "./EmbeddedPage";
import { ExternalIcon, GamepadIcon, RefreshIcon } from "./Icons";

const APPS = [
  { id: "discord", name: "Discord", url: "https://discord.com/app", kind: "Chat e community",
    description: "Ritrova i tuoi server, i messaggi e i canali vocali." },
  { id: "spotify", name: "Spotify", url: "https://open.spotify.com/", kind: "Musica e podcast",
    description: "Accedi alle tue playlist e riprendi gli ascolti dal player web." },
] as const;

export type AppId = (typeof APPS)[number]["id"];

function AppGlyph({ id }: { id: AppId }) {
  return (
    <span className={`service-glyph service-${id}`} aria-hidden="true">
      {id === "discord" ? <GamepadIcon size={34} /> : <span className="audio-glyph"><i /><i /><i /><i /><i /></span>}
    </span>
  );
}

const launcherMarks: Record<StoreId, [string, string]> = {
  steam: ["S", "#82ceff"], xbox: ["X", "#7ee68d"], epic: ["EP", "#e7ebf3"],
  ea: ["EA", "#ff8c77"], ubisoft: ["U", "#80afff"], rockstar: ["R", "#ffc465"], gog: ["G", "#d0a4ff"],
};

export function AppsPage({ launchers, onLauncher, selected, onSelect, paused, notify }: {
  launchers: { id: StoreId; label: string }[];
  onLauncher: (id: StoreId) => void;
  selected: AppId | null;
  onSelect: (id: AppId | null) => void;
  paused: boolean;
  notify: (message: string, error?: boolean) => void;
}) {
  const active = APPS.find((app) => app.id === selected);
  const desktop = isTauri();
  const region = useRef<HTMLElement>(null);
  const previous = useRef(selected);

  useEffect(() => {
    if (previous.current === selected) return;
    region.current?.querySelector<HTMLElement>(`[data-service="${selected ?? previous.current}"]`)
      ?.focus({ preventScroll: true });
    previous.current = selected;
  }, [selected]);

  const openBrowser = (url: string) => {
    if (desktop) void api.openUrl(url).catch((error) => notify(String(error), true));
    else window.open(url, "_blank", "noopener,noreferrer");
  };

  if (active) {
    return (
      <section className="app-panel" aria-label={active.name} ref={region}>
        <div className="service-toolbar">
          <div className="service-navigation">
            <button type="button" className="service-back" onClick={() => onSelect(null)}>← Tutte le app</button>
            <nav className="service-switch" aria-label="Passa a un’altra app">
              {APPS.map((app) => (
                <button type="button" key={app.id} data-service={app.id}
                  aria-current={app.id === selected ? "page" : undefined} onClick={() => onSelect(app.id)}>
                  <span className={`service-dot service-${app.id}`} aria-hidden="true" /> {app.name}
                </button>
              ))}
            </nav>
          </div>
          <div className="service-tools">
            <button type="button" className="btn-icon" aria-label="Ricarica pagina" title="Ricarica pagina"
              onClick={() => void reloadEmbeddedPage(active.id).catch((error) => notify(String(error), true))}>
              <RefreshIcon size={16} />
            </button>
            <button type="button" className="btn-secondary" onClick={() => openBrowser(active.url)}>
              <ExternalIcon /> Apri nel browser
            </button>
          </div>
        </div>
        <div className="service-webview">
          {!paused && <EmbeddedPage key={active.id} page={active.id} name={active.name} notify={notify} />}
        </div>
      </section>
    );
  }

  return (
    <section className="scroll-page apps-page" aria-label="App" ref={region}>
      <div className="apps-heading"><h1>App</h1></div>
      <h2 className="apps-group">Launcher</h2>
      <nav className="launcher-list" aria-label="Launcher">
        {launchers.map(({ id, label }) => (
          <button type="button" key={id} onClick={() => onLauncher(id)}>
            <span aria-hidden="true" style={{ color: launcherMarks[id][1] }}>{launcherMarks[id][0]}</span>
            {label}
          </button>
        ))}
      </nav>
      <h2 className="apps-group">Servizi</h2>
      <div className="services-grid">
        {APPS.map((app) => (
          <article className={`service-card service-${app.id}`} key={app.id}>
            <div className="service-art"><AppGlyph id={app.id} /></div>
            <div className="service-content">
              <p className="service-kind">{app.kind}</p>
              <h2>{app.name}</h2>
              <p>{app.description}</p>
              <div className="service-actions">
                <button type="button" className="service-open" data-service={app.id}
                  onClick={() => desktop ? onSelect(app.id) : openBrowser(app.url)}>
                  Apri {app.name} <span aria-hidden="true">→</span>
                </button>
                {desktop && (
                  <button type="button" className="btn-icon" aria-label={`Apri ${app.name} nel browser`}
                    title={`Apri ${app.name} nel browser`} onClick={() => openBrowser(app.url)}>
                    <ExternalIcon />
                  </button>
                )}
              </div>
            </div>
          </article>
        ))}
      </div>
    </section>
  );
}
