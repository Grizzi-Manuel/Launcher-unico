
import { useEffect, useState } from "react";
import { api, isTauri, type SteamDownloads } from "../api";
const downloadStatus = {
  downloading: "Download",
  installing: "Operazioni su disco",
  paused: "In pausa",
  working: "In corso",
  pending: "Installazione incompleta",
};

const sizes = new Intl.NumberFormat("it-IT", { maximumFractionDigits: 1 });
function formatBytes(bytes: number) {
  if (bytes >= 1024 ** 3) return `${sizes.format(bytes / 1024 ** 3)} GB`;
  if (bytes >= 1024 ** 2) return `${sizes.format(bytes / 1024 ** 2)} MB`;
  if (bytes >= 1024) return `${sizes.format(bytes / 1024)} KB`;
  return `${bytes} B`;
}

export function DownloadProgress({ label, current, total }: { label: string; current: number; total: number }) {
  const percent = Math.floor(100 * Math.min(current, total) / total);
  return (
    <div className="steam-progress">
      <span>{label}</span>
      <progress aria-label={label} value={percent} max={100} />
      <span>{formatBytes(current)} / {formatBytes(total)} · {percent}%</span>
    </div>
  );
}

export function SteamDownloadsPane({refreshGames}:{refreshGames:()=>Promise<void>}) {
  const [snapshot, setSnapshot] = useState<SteamDownloads>();
  const [statusError, setStatusError] = useState(false);
  const desktop = isTauri();

  useEffect(() => {
    if (!desktop) return;
    let active = true;
    let timer: ReturnType<typeof setTimeout>;
    let previous: SteamDownloads | undefined;
    const poll = async () => {
      try {
        const next = await api.getSteamDownloads();
        if (!active) return;
        const currentIds = new Set(next.items.map(({ id }) => id));
        if (previous?.items.some(({ id }) => !currentIds.has(id))) {
          void refreshGames();
        }
        previous = next;
        setSnapshot(next);
        setStatusError(false);
      } catch {
        if (active) setStatusError(true);
      } finally {
        if (active) timer = setTimeout(poll, 3500);
      }
    };
    void poll();
    return () => {
      active = false;
      clearTimeout(timer);
    };
  }, [desktop, refreshGames]);

  return (
    <div className="steam-downloads">
          <h1>Download Steam</h1>
          <p>Ultimo stato registrato dal client Steam su questo PC.</p>
          {!desktop ? <p>Disponibile nell’app desktop.</p>
            : statusError ? <p role="status">Impossibile leggere i download di Steam. Nuovo tentativo in corso.</p>
            : !snapshot ? <p role="status">Lettura dei download…</p>
            : !snapshot.clientInstalled ? <p>Steam non risulta installato su questo PC.</p>
            : snapshot.items.length === 0 ? <p>Nessun download in corso</p>
            : (
              <ul>
                {snapshot.items.map((item) => (
                  <li key={item.id}>
                    <div className="steam-download-title">
                      <strong>{item.title}</strong>
                      <span>{downloadStatus[item.status]}</span>
                    </div>
                    {item.downloadTotal > 0 &&
                      <DownloadProgress label="Scaricati" current={item.downloaded} total={item.downloadTotal} />}
                    {item.stageTotal > 0 &&
                      <DownloadProgress label="Preparati su disco" current={item.staged} total={item.stageTotal} />}
                  </li>
                ))}
              </ul>
            )}
        </div>

  );
}
