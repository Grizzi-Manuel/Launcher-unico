# Regole di Nexus Launcher

- Mantieni Console Fullscreen con i client Windows reali. Steam, Epic, EA, Ubisoft e Rockstar usano il collegamento nativo dove disponibile. Xbox e GOG usano sessioni esterne controllate. Non simulare l'integrazione riposizionando finestre sul riquadro di Nexus.
- Riserva le WebView ai negozi e ai servizi integrati. Mantieni i profili persistenti, le modali interne e il blocco dei protocolli esterni. Non ripristinare il funzionamento basato esclusivamente sui siti web della 1.0.11.
- Rispetta le preferenze di chiusura dei launcher solo quando l'utente esce volontariamente. Controlla giochi e trasferimenti, chiedi conferma per le attività in corso e richiedi prima l'uscita pulita. Mai chiudere client o giochi su crash, recupero, riavvio del watchdog o emergenza.
- Mantieni la sostituzione di Explorer disattivata per impostazione predefinita. Il watchdog deve essere un processo indipendente in grado di gestire Ctrl + Alt + F12 anche a interfaccia bloccata. Leggi il controller passivamente, senza iniezioni nei giochi.
- Prima della pubblicazione controlla segreti, percorsi locali e profili, verifica i test e sincronizza le versioni npm, Cargo e Tauri. Non includere nel repository installer, archivi, cache, dati di login o profili personali.
- Per ogni nuova versione completata crea un commit chiaro, esegui il push su main e pubblica il tag vX.Y.Z con il setup Windows x64 e la portatile ZIP come allegati di una GitHub Release. Usa la procedura in README.md. Verifica il commit del tag e gli allegati pubblicati. Non sovrascrivere una versione già rilasciata.
- Descrivi separatamente le verifiche reali, i test simulati e i limiti ancora presenti. Non dichiarare verificati acquisti, installazioni o prove fisiche non eseguite.
