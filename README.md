# Nexus Launcher

Nexus riunisce i giochi installati su Windows in una libreria utilizzabile a schermo intero con mouse, tastiera e controller. È sviluppato con Tauri, Rust, React e TypeScript.

## Installazione

Scarica il setup x64 o la portatile dalle [Release](https://github.com/Grizzi-Manuel/Launcher-unico/releases). Per la portatile estrai l'intera cartella prima di avviare il programma. La sottocartella `portable-data` separa i dati della prova da quelli installati. Dopo l'uso può contenere dati personali, quindi non condividerla.

## Console Fullscreen

Le librerie e le operazioni di installazione usano i client Windows ufficiali. Xbox e GOG si aprono come finestre native massimizzate e possono comparire nella barra delle applicazioni o in Alt+Tab. Gli store si aprono in WebView2 con profilo persistente e finestre interne. Gli accessi, i pagamenti e la completezza delle code dipendono dai singoli servizi.

| Comando | Funzione |
|---|---|
| Menu | Apre il menu rapido dalla Home |
| LB + RB + View per due secondi | Richiama il menu rapido, con combinazione configurabile |
| Ctrl + Alt + N | Torna alla Home |
| Ctrl + Alt + F12 | Recupero di emergenza tramite il watchdog indipendente |
| B o Esc | Torna indietro o annulla solo l'attesa di avvio |

La sostituzione di Explorer resta disattivata. Il menu rapido include volume, profili Wi-Fi salvati, giochi installati, download e alimentazione.

## Sviluppo e pubblicazione

Usa Windows x64 con Node.js, npm, Rust, gli strumenti C++ per Windows e WebView2. Esegui `npm ci` e `npm run tauri dev` per lo sviluppo. I test Rust sono eseguibili con `cargo test --manifest-path src-tauri/Cargo.toml --locked --lib` dopo `npm run build`. Per i test simulati usa `npm ci`, `npx playwright install chromium` e `node ui.cjs` nella cartella checks.

Per rilasciare una nuova versione sincronizza package.json, package-lock.json, Cargo.toml, Cargo.lock e tauri.conf.json. Controlla i file e aggiungi all'indice Git soltanto le modifiche destinate al pubblico. Da PowerShell 7 esegui `./scripts/publish.ps1 -Message "Descrizione della versione"` con GitHub CLI autenticata. Lo script prepara e controlla i pacchetti, crea il commit, invia main e il tag e pubblica gli allegati. Una versione già pubblicata non viene sovrascritta.

Per una nuova versione inviata su main senza un tag, GitHub Actions compila e pubblica la Release. Il workflow salta i tag già presenti. Un aggiornamento della documentazione con versione invariata non genera una nuova Release. Per eseguire soltanto la build locale usa `./scripts/build.ps1`.
