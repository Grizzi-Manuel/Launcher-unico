import { ConsoleControls } from "./NativeLauncher";
import React, { useState } from "react";
import type {
  Game,
  NewsItem,
  Profile,
  SystemStatus,
} from "../types";
import {
  CloseIcon,
  ExternalIcon,
  EyeOffIcon,
  FolderIcon,
  ImageIcon,
  PlatformBadge,
  PlayIcon,
  PlusIcon,
} from "./Icons";

function formatDateTs(ts?: number | null): string {
  if (!ts) return "Mai avviato";
  const d = new Date(ts * 1000);
  return d.toLocaleDateString("it-IT", {
    day: "2-digit",
    month: "short",
    year: "numeric",
  });
}

/* ---------- Game Details Modal ---------- */
export const GameDetailsModal: React.FC<{
  game: Game;
  playtime: string;
  installSize: string;
  heroSrc: string | null;
  isHidden: boolean;
  onClose: () => void;
  onLaunch: () => void;
  onToggleHidden: () => void;
  onOpenFolder: () => void;
  onPickArtwork: () => void;
  onAutoArtwork: () => void;
  onUninstallSteam?: () => void;
  onRemoveCustom?: () => void;
}> = ({
  game,
  playtime,
  installSize,
  heroSrc,
  isHidden,
  onClose,
  onLaunch,
  onToggleHidden,
  onOpenFolder,
  onPickArtwork,
  onAutoArtwork,
  onUninstallSteam,
  onRemoveCustom,
}) => (
  <div className="modal-backdrop" onClick={onClose}>
    <div className="modal-card modal-lg" onClick={(e) => e.stopPropagation()}>
      <div
        className="modal-hero"
        style={
          heroSrc
            ? { backgroundImage: `linear-gradient(to top, #0c111d 6%, rgba(12,17,29,0.28) 100%), url("${heroSrc}")` }
            : undefined
        }
      >
        <button className="modal-close" onClick={onClose} aria-label="Chiudi">
          <CloseIcon />
        </button>
        <div className="modal-hero-info">
          <PlatformBadge platform={game.platform} />
          <h2>{game.title}</h2>
          <div className="meta-strip">
            <span>Ultimo avvio: <strong>{formatDateTs(game.lastPlayedTs)}</strong></span>
            <span>Ore di gioco: <strong>{playtime}</strong></span>
            <span>Dimensione installata: <strong>{installSize}</strong></span>
          </div>
        </div>
      </div>

      <div className="modal-body">
        <div className="action-row">
          <button className="btn-primary" onClick={onLaunch}>
            <PlayIcon size={17} /> Avvia ora
          </button>
          <button className="btn-secondary" onClick={onToggleHidden}>
            <EyeOffIcon size={17} /> {isHidden ? "Mostra in libreria" : "Nascondi"}
          </button>
          {game.installDir && (
            <button className="btn-secondary" onClick={onOpenFolder}>
              <FolderIcon size={17} /> Apri cartella
            </button>
          )}
          <button className="btn-secondary" onClick={onPickArtwork}>
            <ImageIcon size={17} /> Cambia copertina
          </button>
          <button className="btn-secondary" onClick={onAutoArtwork}>
            Cerca artwork HD
          </button>
          {onUninstallSteam && (
            <button className="btn-danger" onClick={onUninstallSteam}>
              Disinstalla (Steam)
            </button>
          )}
          {onRemoveCustom && (
            <button className="btn-danger" onClick={onRemoveCustom}>
              Rimuovi da Nexus
            </button>
          )}
        </div>

        <div className="detail-path-box">
          <div><span className="muted">Target avvio:</span> <code>{game.launchTarget}</code></div>
          {game.installDir && (
            <div><span className="muted">Cartella installazione:</span> <code>{game.installDir}</code></div>
          )}
        </div>
      </div>
    </div>
  </div>
);

/* ---------- News Article Reader Modal ---------- */
export const NewsReaderModal: React.FC<{
  item: NewsItem;
  onClose: () => void;
  onOpenExternal: () => void;
}> = ({ item, onClose, onOpenExternal }) => (
  <div className="modal-backdrop" onClick={onClose}>
    <div className="modal-card modal-md" onClick={(e) => e.stopPropagation()}>
      {item.image && (
        <div
          className="modal-hero modal-hero-sm"
          style={{
            backgroundImage: `linear-gradient(to top, #0c111d 8%, rgba(12,17,29,0.2) 100%), url("${item.image}")`,
          }}
        >
          <button className="modal-close" onClick={onClose} aria-label="Chiudi">
            <CloseIcon />
          </button>
          <div className="modal-hero-info">
            <span className="platform-badge">{item.source}</span>
          </div>
        </div>
      )}
      <div className="modal-body">
        {!item.image && (
          <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center", marginBottom: 12 }}>
            <span className="platform-badge">{item.source}</span>
            <button className="btn-icon" onClick={onClose}><CloseIcon /></button>
          </div>
        )}
        <h2 className="article-title">{item.title}</h2>
        <p className="muted" style={{ marginBottom: 16 }}>{item.pubDate}</p>
        <p className="article-summary">{item.summary || "Apri l'articolo completo nel browser per leggere il testo integrale."}</p>
        <div className="action-row" style={{ marginTop: 24 }}>
          {item.link && (
            <button className="btn-primary" onClick={onOpenExternal}>
              <ExternalIcon /> Leggi articolo completo
            </button>
          )}
          <button className="btn-secondary" onClick={onClose}>Chiudi</button>
        </div>
      </div>
    </div>
  </div>
);

/* ---------- Power Menu Modal ---------- */
export const PowerModal: React.FC<{
  systemStatus: SystemStatus | null;
  onClose: () => void;
  onAction: (action: "exit" | "minimize" | "desktop" | "lock" | "sleep" | "restart" | "shutdown" | "taskmgr") => void;
}> = ({ systemStatus, onClose, onAction }) => {
  const [confirm, setConfirm] = useState<null | "sleep" | "restart" | "shutdown">(null);

  return (
    <div className="modal-backdrop" onClick={onClose}>
      <div className="modal-card modal-sm" onClick={(e) => e.stopPropagation()}>
        <div className="modal-body">
          <div className="modal-header-row">
            <h2>Sistema &amp; Alimentazione</h2>
            <button className="btn-icon" onClick={onClose}><CloseIcon /></button>
          </div>

          {confirm ? (
            <div className="confirm-box">
              <p>
                Confermi di voler eseguire:{" "}
                <strong>
                  {confirm === "shutdown" ? "Spegnimento del PC" : confirm === "restart" ? "Riavvio del PC" : "Sospensione del PC"}
                </strong>
                ?
              </p>
              <div className="action-row" style={{ marginTop: 18 }}>
                <button className="btn-danger" onClick={() => onAction(confirm)}>Conferma</button>
                <button className="btn-secondary" onClick={() => setConfirm(null)}>Annulla</button>
              </div>
            </div>
          ) : (
            <div className="power-grid">
              <button className="power-tile" onClick={() => onAction("exit")}>
                <strong>Chiudi Nexus</strong>
                <span>Esci dall'applicazione</span>
              </button>
              <button className="power-tile" onClick={() => onAction("minimize")}>
                <strong>Riduci a icona</strong>
                <span>Mostra le altre finestre</span>
              </button>
              <button className="power-tile" onClick={() => onAction("desktop")}>
                <strong>Apri Desktop Windows</strong>
                <span>Avvia explorer.exe</span>
              </button>
              <button className="power-tile" onClick={() => onAction("taskmgr")}>
                <strong>Gestione Attività</strong>
                <span>Apri Task Manager</span>
              </button>
              <button className="power-tile" onClick={() => onAction("lock")}>
                <strong>Blocca schermo</strong>
                <span>Win + L</span>
              </button>
              <button className="power-tile" onClick={() => setConfirm("sleep")}>
                <strong>Sospendi</strong>
                <span>Modalità riposo</span>
              </button>
              <button className="power-tile" onClick={() => setConfirm("restart")}>
                <strong>Riavvia PC</strong>
                <span>Riavvio di Windows</span>
              </button>
              <button className="power-tile danger" onClick={() => setConfirm("shutdown")}>
                <strong>Spegni PC</strong>
                <span>Arresto completo</span>
              </button>
            </div>
          )}

          {!confirm && <ConsoleControls clientsOnly/>}
          {systemStatus && (
            <p className="muted" style={{ marginTop: 16, fontSize: 12 }}>
              Shell attuale: {systemStatus.currentShell}
            </p>
          )}
        </div>
      </div>
    </div>
  );
};

/* ---------- Exit Confirmation Modal ---------- */
export const ExitConfirmModal: React.FC<{
  activeGame: string | null;
  activeDownloads: string[];
  warnings: string[];
  busy: boolean;
  onChoice: (choice: "force" | "keep" | "cancel") => void;
}> = ({ activeGame, activeDownloads, warnings, busy, onChoice }) => {
  return (
    <div className="modal-backdrop" onClick={() => !busy && onChoice("cancel")}>
      <div className="modal-card modal-sm" onClick={(e) => e.stopPropagation()}>
        <div className="modal-body">
          <div className="modal-header-row">
            <h2>Attività in corso</h2>
            <button
              className="btn-icon"
              disabled={busy}
              onClick={() => onChoice("cancel")}
              aria-label="Annulla"
            >
              <CloseIcon />
            </button>
          </div>
          <div className="confirm-box">
            <p>Prima di chiudere Nexus sono state rilevate attività che potrebbero essere interrotte:</p>
            <ul style={{ margin: "12px 0 0", paddingLeft: 20, lineHeight: 1.6 }}>
              {activeGame && (
                <li>
                  Gioco attivo: <strong>{activeGame}</strong>
                </li>
              )}
              {activeDownloads.length > 0 && (
                <li>
                  Download o installazione attiva: <strong>{activeDownloads.join(", ")}</strong>
                </li>
              )}
              {warnings.map((w, i) => (
                <li key={i}>{w}</li>
              ))}
            </ul>
            <div className="action-row" style={{ marginTop: 18, flexWrap: "wrap" }}>
              <button className="btn-danger" disabled={busy} onClick={() => onChoice("force")}>
                {busy ? "Chiusura in corso…" : "Chiudi comunque"}
              </button>
              <button className="btn-secondary" disabled={busy} onClick={() => onChoice("keep")}>
                Lascia aperto
              </button>
              <button className="btn-secondary" disabled={busy} onClick={() => onChoice("cancel")}>
                Annulla
              </button>
            </div>
          </div>
        </div>
      </div>
    </div>
  );
};

/* ---------- Add Custom Game Modal ---------- */
export const AddGameModal: React.FC<{
  onClose: () => void;
  onPickExe: () => Promise<string | null>;
  onPickImage: () => Promise<string | null>;
  onSave: (title: string, exePath: string, args: string, coverPath: string | null) => Promise<void>;
}> = ({ onClose, onPickExe, onPickImage, onSave }) => {
  const [title, setTitle] = useState("");
  const [exePath, setExePath] = useState("");
  const [args, setArgs] = useState("");
  const [coverPath, setCoverPath] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");

  const run = async (label: string, action: () => Promise<void>) => {
    setBusy(true);
    setError("");
    try {
      await action();
    } catch (reason) {
      setError(`${label}: ${String(reason)}`);
    } finally {
      setBusy(false);
    }
  };

  return (
    <div className="modal-backdrop" onClick={onClose}>
      <div className="modal-card modal-sm" onClick={(e) => e.stopPropagation()}>
        <div className="modal-body">
          <div className="modal-header-row">
            <h2>Aggiungi gioco locale</h2>
            <button className="btn-icon" onClick={onClose}><CloseIcon /></button>
          </div>
          <label className="field-label">File eseguibile (.exe, .lnk, .bat)</label>
          <div className="inline-pick">
            <input
              className="text-input"
              value={exePath}
              onChange={(e) => setExePath(e.target.value)}
              placeholder="C:\Games\MioGioco\Game.exe"
            />
            <button className="btn-secondary" disabled={busy} onClick={() => void run("Selezione del gioco", async () => {
              const file = await onPickExe();
              if (!file) return;
              setExePath(file);
              setTitle((current) => current.trim() ? current : file.split(/[\\/]/).pop()?.replace(/\.(exe|lnk|bat)$/i, "") ?? "");
            })}>Sfoglia…</button>
          </div>

          <label className="field-label">Titolo</label>
          <input
            className="text-input"
            value={title}
            onChange={(e) => setTitle(e.target.value)}
            placeholder="Nome del gioco"
          />

          <label className="field-label">Argomenti opzionali</label>
          <input
            className="text-input"
            value={args}
            onChange={(e) => setArgs(e.target.value)}
            placeholder="-fullscreen -skipintro"
          />

          <label className="field-label">Copertina personalizzata (opzionale)</label>
          <div className="inline-pick">
            <input className="text-input" value={coverPath ?? ""} readOnly placeholder="Ricerca automatica online se vuota" />
            <button className="btn-secondary" disabled={busy} onClick={() => void run("Selezione della copertina", async () => {
              const file = await onPickImage();
              if (file) setCoverPath(file);
            })}>Scegli…</button>
          </div>

          {error && <p className="dialog-error" role="alert">{error}</p>}
          <div className="action-row" style={{ marginTop: 22 }}>
            <button
              className="btn-primary"
              disabled={busy || !title.trim() || !exePath.trim()}
              onClick={() => void run("Salvataggio del gioco", () => onSave(title.trim(), exePath.trim(), args.trim(), coverPath))}
            >
              <PlusIcon /> Aggiungi alla libreria
            </button>
            <button className="btn-secondary" onClick={onClose}>Annulla</button>
          </div>
        </div>
      </div>
    </div>
  );
};

/* ---------- Profile Switcher / Creator Modal ---------- */
export const ProfileModal: React.FC<{
  profiles: Profile[];
  activeId: string;
  onSelect: (id: string) => void;
  onCreate: (name: string, color: string) => void;
  onClose: () => void;
}> = ({ profiles, activeId, onSelect, onCreate, onClose }) => {
  const [name, setName] = useState("");
  const colors = ["#38bdf8", "#818cf8", "#34d399", "#fb7185", "#fbbf24", "#c084fc"];
  const [color, setColor] = useState(colors[1]);

  return (
    <div className="modal-backdrop" onClick={onClose}>
      <div className="modal-card modal-sm" onClick={(e) => e.stopPropagation()}>
        <div className="modal-body">
          <div className="modal-header-row">
            <h2>Profili Giocatore</h2>
            <button className="btn-icon" onClick={onClose}><CloseIcon /></button>
          </div>

          <div className="profile-list">
            {profiles.map((p) => (
              <button
                key={p.id}
                className={`profile-row ${p.id === activeId ? "active" : ""}`}
                onClick={() => {
                  onSelect(p.id);
                  onClose();
                }}
              >
                <span className="avatar" style={{ background: p.avatarColor }}>{p.avatarLetter}</span>
                <span>{p.name}</span>
              </button>
            ))}
          </div>

          <hr className="divider" />
          <label className="field-label">Nuovo profilo</label>
          <input
            className="text-input"
            value={name}
            onChange={(e) => setName(e.target.value)}
            placeholder="Es. Marco, Salotto, Ospiti…"
          />
          <div className="color-dots">
            {colors.map((c) => (
              <button
                key={c}
                type="button"
                className={`color-dot ${c === color ? "selected" : ""}`}
                style={{ background: c }}
                onClick={() => setColor(c)}
              />
            ))}
          </div>
          <div className="action-row" style={{ marginTop: 18 }}>
            <button
              className="btn-primary"
              disabled={!name.trim()}
              onClick={() => {
                onCreate(name.trim(), color);
                setName("");
              }}
            >
              Crea profilo
            </button>
          </div>
        </div>
      </div>
    </div>
  );
};
