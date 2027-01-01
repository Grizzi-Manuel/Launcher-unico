import React, { useLayoutEffect, useRef, useState } from "react";
import type {
  Game,
  NewsItem,
  Profile,
} from "../types";
import {
  CloseIcon,
  ExternalIcon,
  EyeOffIcon,
  FolderIcon,
  ImageIcon,
  PlatformBadge,
  PlayIcon,
  PowerIcon,
  RefreshIcon,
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

// La chiusura logica è immediata. Durante l'uscita resta solo la vista, inerte
// e fuori dalla ricerca di padRoot, senza ritardare il comando richiesto.
export function ModalPresence({ children }: { children: React.ReactNode }) {
  const active = React.useMemo(() => React.Children.toArray(children).pop(), [children]);
  const [last, setLast] = useState(active);
  const host = useRef<HTMLDivElement>(null);
  const key = React.isValidElement(active) ? active.key : null;

  useLayoutEffect(() => {
    if (active) {
      setLast(active);
      return;
    }
    if (!host.current) return;
    host.current.inert = true;
    const reduced = window.matchMedia("(prefers-reduced-motion: reduce)").matches;
    const timer = window.setTimeout(() => setLast(undefined), reduced ? 0 : 210);
    return () => window.clearTimeout(timer);
  }, [active]);

  useLayoutEffect(() => {
    const node = host.current;
    if (!node || key === null) return;
    node.inert = false;
    const trigger = document.activeElement as HTMLElement | null;
    const first = node.querySelector<HTMLElement>("[data-initial]") ?? node.querySelector<HTMLElement>("button:enabled");
    first?.focus({ preventScroll: true });
    return () => {
      if (trigger?.isConnected && !node.contains(trigger)) trigger.focus({ preventScroll: true });
    };
  }, [key]);

  if (!active && !last) return null;
  return (
    <div ref={host} className={active ? "modal-backdrop spatial-modal" : "spatial-modal is-leaving"}
      onKeyDown={event => {
        if (event.key !== "Tab") return;
        const buttons = event.currentTarget.querySelectorAll<HTMLElement>("button:enabled, input:enabled");
        const first = buttons[0], last = buttons[buttons.length - 1];
        if (event.target === (event.shiftKey ? first : last)) {
          event.preventDefault();
          (event.shiftKey ? last : first)?.focus();
        }
      }}>
      {active || last}
    </div>
  );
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
  <div className="modal-surface" onClick={onClose}>
    <div className="modal-card modal-lg" role="dialog" aria-modal="true" aria-label={game.title} onClick={(e) => e.stopPropagation()}>
      <div
        className="modal-hero"
        style={
          heroSrc
            ? { backgroundImage: `linear-gradient(to top, var(--panel-solid) 6%, rgba(12,17,29,0.28) 100%), url("${heroSrc}")` }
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
  <div className="modal-surface" onClick={onClose}>
    <div className="modal-card modal-md" role="dialog" aria-modal="true" aria-label={item.title} onClick={(e) => e.stopPropagation()}>
      {item.image && (
        <div
          className="modal-hero modal-hero-sm"
          style={{
            backgroundImage: `linear-gradient(to top, var(--panel-solid) 8%, rgba(12,17,29,0.2) 100%), url("${item.image}")`,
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
            <button className="btn-icon" aria-label="Chiudi" onClick={onClose}><CloseIcon /></button>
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
const powerOptions = [
  { id: "sleep", label: "Sospendi", question: "Sospendere il PC?" },
  { id: "restart", label: "Riavvia", question: "Riavviare il PC?" },
  { id: "shutdown", label: "Spegni", question: "Spegnere il PC?" },
] as const;
type PowerOption = typeof powerOptions[number];

function PowerGlyph({ action }: { action: PowerOption["id"] | "exit" }) {
  if (action === "shutdown") return <PowerIcon size={24} />;
  if (action === "restart") return <RefreshIcon size={24} />;
  return (
    <svg aria-hidden="true" width="25" height="25" viewBox="0 0 24 24" fill="none"
      stroke="currentColor" strokeWidth="1.8" strokeLinecap="round" strokeLinejoin="round">
      {action === "sleep"
        ? <path d="M20.9 13A9 9 0 0 1 11 3.1a9 9 0 1 0 9.9 9.9Z" />
        : <path d="M10 4H5a2 2 0 0 0-2 2v12a2 2 0 0 0 2 2h5M9 12h12m-5-5 5 5-5 5" />}
    </svg>
  );
}

export const PowerModal: React.FC<{
  onClose: () => void;
  onAction: (action: "exit" | "minimize" | "desktop" | "lock" | "sleep" | "restart" | "shutdown" | "taskmgr") => void;
}> = ({ onClose, onAction }) => {
  const [confirm, setConfirm] = useState<PowerOption | null>(null);
  const previous = useRef<PowerOption | null>(null);
  const dock = useRef<HTMLDivElement>(null);

  useLayoutEffect(() => {
    if (!confirm && !previous.current) return;
    const selector = confirm ? ".dock-cancel" : `[data-action="${previous.current?.id}"]`;
    dock.current?.querySelector<HTMLButtonElement>(selector)?.focus({ preventScroll: true });
    previous.current = confirm;
  }, [confirm]);

  return (
    <div className="modal-surface power-surface" onClick={onClose}>
      <div className="modal-card power-dock" ref={dock} role="dialog" aria-modal="true"
        aria-label="Sistema & Alimentazione" data-confirm={!!confirm} onClick={e => e.stopPropagation()}>
        {confirm ? (
          <div className="dock-confirm" key="confirm">
            <strong role="status"><PowerGlyph action={confirm.id} />{confirm.question}</strong>
            <button type="button" className="btn-danger" onClick={() => onAction(confirm.id)}>Conferma</button>
            <button type="button" className="btn-secondary dock-cancel" onClick={() => setConfirm(null)}>Annulla</button>
          </div>
        ) : (
          <div className="dock-actions" key="actions">
            <button type="button" className="dock-exit" data-action="exit" onClick={() => onAction("exit")}>
              <PowerGlyph action="exit" />Chiudi Nexus
            </button>
            {powerOptions.map(option => (
              <button type="button" key={option.id} data-action={option.id} onClick={() => setConfirm(option)}>
                <PowerGlyph action={option.id} />{option.label}
              </button>
            ))}
          </div>
        )}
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
    <div className="modal-surface" onClick={() => !busy && onChoice("cancel")}>
      <div className="modal-card modal-sm exit-card" role="dialog" aria-modal="true" aria-label="Attività in corso" aria-busy={busy} onClick={(e) => e.stopPropagation()}>
        <div className="modal-body">
          <div className="modal-header-row">
            <h2>Attività in corso</h2>
            {busy && <span role="status">Chiusura in corso…</span>}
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
                Chiudi comunque
              </button>
              <button className="btn-secondary" disabled={busy} onClick={() => onChoice("keep")}>
                Lascia aperto
              </button>
              <button className="btn-secondary" data-initial disabled={busy} onClick={() => onChoice("cancel")}>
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
    <div className="modal-surface" onClick={onClose}>
      <div className="modal-card modal-sm" role="dialog" aria-modal="true" aria-label="Aggiungi gioco locale" onClick={(e) => e.stopPropagation()}>
        <div className="modal-body">
          <div className="modal-header-row">
            <h2>Aggiungi gioco locale</h2>
            <button className="btn-icon" aria-label="Chiudi" onClick={onClose}><CloseIcon /></button>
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
    <div className="modal-surface" onClick={onClose}>
      <div className="modal-card modal-sm" role="dialog" aria-modal="true" aria-label="Profili giocatore" onClick={(e) => e.stopPropagation()}>
        <div className="modal-body">
          <div className="modal-header-row">
            <h2>Profili Giocatore</h2>
            <button className="btn-icon" aria-label="Chiudi" onClick={onClose}><CloseIcon /></button>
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
                aria-label={`Colore ${c}`} aria-pressed={c === color}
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
