import { NativeLauncher } from "./NativeLauncher";
import { useState } from "react";
import type { Game } from "../types";
import { EmbeddedPage, type StoreId } from "./EmbeddedPage";

import { Downloads } from "./Downloads";
export type Section="client" | "store" | "installed" | "gog-library" | "downloads";
type Props = {
  initial?:Section;
  back: () => void;
  launcher: StoreId;
  name: string;
  games: Game[];
  paused: boolean;
  notify: (message: string, error?: boolean) => void;
  refreshGames: () => Promise<void>;
  launchLocal: (id: string) => Promise<void>;
};

export function LocalLauncherGames({ games, refreshGames, launchLocal }: Pick<Props, "games" | "refreshGames" | "launchLocal">) {
  return (
    <section className="steam-downloads" aria-label="Giochi installati">
      <h1>Giochi rilevati su questo PC</h1>
      {games.length === 0 ? <p>Nessun gioco di questo launcher rilevato.</p> : (
        <ul>
          {games.map((game) => (
            <li key={game.id} className="local-launcher-game">
              <strong>{game.title}</strong>
              
                <button type="button" className="btn-secondary" onClick={() => void launchLocal(game.id)}>Gioca</button>
              
            </li>
          ))}
        </ul>
      )}
      <button type="button" className="btn-secondary" onClick={() => void refreshGames()}>Aggiorna elenco</button>
    </section>
  );
}

export function LauncherPage({ initial="client", back, launcher, name, games, paused, notify, refreshGames, launchLocal }: Props) {
  const [view, setView] = useState<Section>(initial);
  return (
    <section className="steam-page" aria-label={`Gestione ${name}`}>
      <nav className="steam-actions" aria-label={`Sezioni ${name}`}>
        <button type="button" className="filter-pill" aria-pressed={view === "client"} onClick={() => setView("client")}>Libreria</button>
        <button type="button" className="filter-pill" aria-pressed={view === "store"} onClick={() => setView("store")}>Negozio</button>
        <button type="button" className="filter-pill" aria-pressed={view === "installed"} onClick={() => setView("installed")}>Installati</button>
        <button type="button" className="filter-pill" aria-pressed={view==="downloads"} onClick={()=>setView("downloads")}>Download Nexus</button>
        {launcher === "gog" && <button type="button" className="filter-pill" aria-pressed={view === "gog-library"} onClick={() => setView("gog-library")}>Installer offline</button>}
      </nav>
      {view==="downloads" ? <Downloads id={launcher} name={name} refresh={refreshGames} open={()=>setView("client")} /> : view === "client" ? (!paused && <NativeLauncher id={launcher} name={name} back={back} />) : view === "installed" ? <LocalLauncherGames games={games} refreshGames={refreshGames} launchLocal={launchLocal} /> : (
        <>
          {view === "gog-library" && <p className="steam-help">Gli installer offline vengono salvati in Download / Nexus GOG. Da questa schermata puoi scaricare i file. L’installazione è un passaggio separato.</p>}
          {!paused && <EmbeddedPage key={view} page={view === "gog-library" ? view : launcher} name={name} notify={notify} />}
        </>
      )}
    </section>
  );
}
