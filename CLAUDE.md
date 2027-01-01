\# Istruzioni Claude Code - Nexus Launcher



\- Leggi e rispetta sempre tutte le regole in `AGENTS.md` (architettura, chiusura volontaria launcher, watchdog, sicurezza repository e release).

\- Dopo ogni modifica completata: esegui `cargo test` in `src-tauri` e il check/build frontend definito in `package.json`. Se passano, controlla `git status` e `git diff --stat`, fai `git add` solo sui sorgenti puliti, `git commit` descrittivo e `git push` su `main` (mai `--force`).

\- Rispetta `.gitignore`: mai committare binari, `target/`, `node\_modules/`, `dist/`, `.env`, profili WebView2, log, token o dati personali.

\- Non modificare la versione in `package.json`, `Cargo.toml` o `tauri.conf.json` finché il rilascio non è pronto e testato: `.github/workflows/release.yml` pubblica automaticamente la GitHub Release al push su `main`.

