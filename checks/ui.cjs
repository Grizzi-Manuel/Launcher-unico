const assert = require("node:assert/strict");
const { chromium } = require("playwright");
const { createServer } = require("node:http");
const { readFile } = require("node:fs/promises");
const path = require("node:path");

const dist = path.resolve(__dirname, "../dist");
const server = createServer(async (req, res) => {
  try {
    const url = new URL(req.url, "http://localhost");
    if (url.pathname === "/test-cover.gif") {
      res.setHeader("Content-Type", "image/gif");
      res.end(Buffer.from("R0lGODlhAQABAIAAAAAAAP///yH5BAEAAAAALAAAAAABAAEAAAIBRAA7", "base64"));
      return;
    }
    const name = url.pathname === "/" ? "index.html" : url.pathname.slice(1);
    const file = path.join(dist, name);
    const mime = { ".html": "text/html", ".js": "text/javascript", ".css": "text/css" };
    res.setHeader("Content-Type", mime[path.extname(file)] || "application/octet-stream");
    res.end(await readFile(file));
  } catch {
    res.writeHead(404).end();
  }
});

async function main() {
  await new Promise((resolve) => server.listen(0, "127.0.0.1", resolve));
  const browser = await chromium.launch();
  try {
    const page = await browser.newPage({ viewport: { width: 1280, height: 720 } });
    page.setDefaultTimeout(6000);
    const errors = [];
    page.on("pageerror", (error) => errors.push(error.message));
    await page.addInitScript(() => {
      if (new URLSearchParams(location.search).get("legacy") === "accounts") {
        localStorage.setItem("linked", JSON.stringify({ steam: false, xbox: false, epic: false, gog: false, ea: false, ubisoft: false, rockstar: false }));
      }
      const mockGame = (id, title, platform, extra) => ({
        id, title, platform, launchTarget: "C:\\Games\\game.exe", playCount: 0,
        isCustom: platform === "custom", ...extra,
      });
      const photoCases = new URLSearchParams(location.search).has("missing");
      window.calls = [];
      window.coverReaders = 0;
      window.maxCoverReaders = 0;
      window.fake={id:"XInput Gamepad",buttons:Array.from({length:18},()=>({pressed:false})),axes:[0,0,0,0]};
      Object.defineProperty(navigator,'getGamepads',{value:()=>[window.fake]});
      window.handlers=new Map();
      window.listeners={};
      window.__TAURI_EVENT_PLUGIN_INTERNALS__={unregisterListener:()=>{}};
      window.__TAURI_INTERNALS__ = { transformCallback:(fn)=>{const i=window.handlers.size+1;window.handlers.set(i,fn);return i},unregisterCallback:()=>{},invoke: async (command, args) => {
        window.calls.push({ command, args });
        const large = new URLSearchParams(location.search).get("library") === "large";
        switch(command) {
          case "plugin:event|listen": window.listeners[args.event]=window.handlers.get(args.handler);return args.handler;
          case "quick_status":return {audio:{level:44,muted:false},network:"Online · Ethernet",game:null,profiles:["Rete di casa"]};
          case "quick_audio":return {level:49,muted:false};
          case "download_queue":return {source:"Coda simulata",partial:true,items:window.simItem?[{title:"Prova",current:512,total:1024,status:"Installazione"}]:[]};
          case "guard_ready":return true;
          case "get_steam_downloads":return {clientInstalled:true,items:[]};
          case "native_background":return ["epic"];
          case "native_panel":setTimeout(()=>window.listeners["native-state"]({payload:{phase:"attached",token:args.token,child:true,hwnd:10,pid:1,dpi:96}}),120);return;
          case "load_app_data": return JSON.parse(localStorage.getItem("testData") || "null") || {
            profiles: [{ id: "default", name: "Giocatore 1", avatarColor: "#38bdf8", avatarLetter: "G", favorites: ["steam:42"], hidden: ["steam:43"], playStats: {} }],
            customGames: [mockGame("custom:1", "Gioco locale", "custom", { localCoverPath: "C:\\Games\\cover.gif" })],
            artworkCache: photoCases ? {
              "steam:2828020": { coverUrl: "/obsolete-header.jpg" },
            } : {},
            settings: { accentColor: "#38bdf8", soundEnabled: false, fullscreen: false, showHidden: false, autoFetchArtwork: photoCases, activeProfileId: "default", defaultTab: new URLSearchParams(location.search).get("legacy") ?? "all", backgroundBlur: 14, rssFeeds: [] },
          };
          case "scan_all_games": return {
            nexusDirectLaunch:[],games: photoCases ? [
              mockGame("steam:2828020", "Citystate Metropolis", "steam", { coverUrl: "/legacy-header.jpg", heroUrl: "/legacy-hero.jpg", externalId: "2828020" }),
              mockGame("xbox:forza", "Forza Horizon 6", "xbox"),
              mockGame("epic:Fortnite", "Fortnite", "epic", { externalId: "Fortnite" }),
              mockGame("custom:no-image", "Gioco senza scheda", "ea"),
            ] : [mockGame("steam:42", "Gioco Steam", "steam"), mockGame("steam:43", "Gioco nascosto", "steam"),
              ...(large ? Array.from({ length: 180 }, (_, i) =>
                mockGame(`steam:${100 + i}`, `Titolo ${i.toString().padStart(3, "0")}`, "steam", {
                  localCoverPath: `C:\\Games\\cover-${i}.gif`,
                })) : [])],
            warnings: [],
            steamPlaytime: photoCases ? { "steam:2828020": 7320 } : {},
          };
          case "read_local_image_data_url":
            window.coverReaders++;
            window.maxCoverReaders = Math.max(window.coverReaders, window.maxCoverReaders);
            await new Promise((resolve) => setTimeout(resolve, large ? 95 : 3));
            window.coverReaders--;
            return "data:image/gif;base64,R0lGODlhAQABAIAAAAAAAP///yH5BAEAAAAALAAAAAABAAEAAAIBRAA7";
          case "pick_image_file": return "C:\\Games\\manual.gif";
          case "get_recorded_playtime": return photoCases ? { "xbox:forza": 3660 } : {};
          case "get_install_size": return { bytes: 42 * 1024 ** 3, partial: args.game.id === "xbox:forza" };
          case "get_steam_playtime": return photoCases ? { "steam:2828020": 7320 } : {};
          case "resolve_artwork":
            return ["Citystate Metropolis", "Forza Horizon 6", "Fortnite"].includes(args.title)
              ? { coverUrl: "/test-cover.gif", heroUrl: "/test-cover.gif" } : null;
          case "pick_executable_file": throw new Error("Selettore non disponibile");
          case "save_app_data": localStorage.setItem("testData", JSON.stringify(args.data)); return;
          case "show_embedded_page":
            if (window.failNextEmbedded) {
              window.failNextEmbedded = false;
              throw new Error("Pagina momentaneamente indisponibile");
            }
            return;
          case "check_exit_activity":
            return {shouldPrompt:true,activeGame:"Gioco Steam",activeDownloads:["Epic"],warnings:[],targets:[]};
          case "get_system_status": return { osName: "Windows", isWindows: true };
          case "fetch_news_feeds": return [];
        }
      } };
    });
    const url = `http://127.0.0.1:${server.address().port}`;
    await page.goto(url);
    const card=page.locator('.game-card[title="Gioco Steam"]');
    await card.waitFor();
    if(!(await card.getAttribute("class")).includes("focused"))await card.click();
    assert.equal((await page.locator('.play-btn').innerText()).trim(),'Gioca');
    await page.locator('.play-btn').click();
    await page.locator('.console-transition').waitFor();
    await page.waitForFunction(()=>window.calls.some(c=>c.command==="launch_game"));
    await page.evaluate(()=>window.fake.buttons[1].pressed=true);
    await page.locator('.console-transition').waitFor({state:'detached'});
    await page.evaluate(()=>window.fake.buttons[1].pressed=false);
    const trace=await page.evaluate(()=>window.calls.filter(c=>['launch_game','cancel_launch','native_close','system_power_action'].includes(c.command)));
    assert.deepEqual(trace.map(c=>c.command),['launch_game','cancel_launch']);
    assert.equal(trace[0].args.token,trace[1].args.token);
    console.log("B simulato: annullata solo l'attesa, nessun comando di chiusura.");
    const button=(name)=>page.getByRole('button',{name,exact:true});
    // Il polling avviene a ogni fotogramma. Non perdere una pressione sui PC sotto carico.
    const press = n => page.evaluate(async index => {
      const frame = () => new Promise(resolve => requestAnimationFrame(resolve));
      for (const pressed of [true, false]) {
        window.fake.buttons[index].pressed = pressed;
        await frame();
        await frame();
        await frame();
      }
    }, n);
    await press(9);await page.locator('.quick-menu').waitFor();
    await page.screenshot({path:__dirname+"/quick-t2.png"});
    await press(15);
    assert.ok(await page.evaluate(()=>document.activeElement.textContent.includes("Alimentazione")));
    await press(1);await page.locator('.quick-menu').waitFor({state:'detached'});
    await page.evaluate(()=>window.listeners["console-quick"]({payload:null}));await page.locator(".quick-menu").waitFor();
    await button("Alza volume").click();await page.getByText("Audio · 49%").waitFor();
    await page.locator('.quick-menu nav').getByText("Wi-Fi").click();
    await button("Rete di casa").waitFor();await press(1);
    console.log("Menu rapido: Menu, destra, B, combo, volume e reti salvate");
    const tabs = page.locator(".nav-tabs button");
    assert.deepEqual(await tabs.allTextContents(), ["Tutti", "App", "Notizie", "Impostazioni"]);
    await press(5);
    await page.locator(".launcher-list").waitFor();
    await press(4);
    await page.locator(".library-stage").waitFor();
    await page.locator(".btn-icon.power").click();
    assert.deepEqual(await page.locator(".dock-actions button").allTextContents(),
      ["Chiudi Nexus", "Sospendi", "Riavvia", "Spegni"]);
    for (const label of ["Sospendi", "Riavvia", "Spegni"]) {
      await button(label).click();
      await button("Conferma").waitFor();
      assert.equal(await page.evaluate(() => document.activeElement.textContent), "Annulla");
      await button("Annulla").click();
      await button(label).waitFor();
    }
    await button("Chiudi Nexus").click();
    await page.locator(".exit-card").waitFor();
    assert.deepEqual(await page.locator(".exit-card button").allTextContents(),
      ["Chiudi comunque", "Lascia aperto", "Annulla"]);
    await button("Annulla").click();
    await page.locator(".exit-card").waitFor({state:"detached"});
    await page.evaluate(() => window.listeners["exit-requested"]({payload:null}));
    await page.locator(".exit-card").waitFor();
    await page.keyboard.press("Escape");
    await page.locator(".exit-card").waitFor({state:"detached"});
    assert.equal(await page.evaluate(() => window.calls.filter(c =>
      ["exit_app", "native_close", "system_power_action"].includes(c.command)).length), 0);
    console.log("Dock e annullamento dell'uscita verificati con API simulate.");
    const nav=page.getByRole('navigation',{name:'Launcher',exact:true});
    for(const id of ['Steam','Epic','EA','Ubisoft','Rockstar','Game Pass','GOG']){
      await button("App").click();
      await nav.getByRole('button',{name:id,exact:true}).click();
      await page.locator('.native-launcher[data-phase=attached]').waitFor();
      await page.getByRole('button',{name:'Installati',exact:true}).click();
      const section=page.locator('.steam-downloads');
      await section.waitFor();
      if(id==="Steam"){
        assert.equal(await section.getByText('Gioca').count(),1);
        await page.getByText('Download Nexus',{exact:true}).click();
        await page.getByText('Nessun download in corso',{exact:true}).waitFor();
      }else await page.getByText('Nessun gioco di questo launcher rilevato.').waitFor();
      await page.getByText("Download Nexus",{exact:true}).click();await page.getByText("Nessun download in corso",{exact:true}).waitFor();
      if(id==="GOG"){
        await page.evaluate(()=>{window.simItem=true});
        await button("Installati").click();await button("Download Nexus").click();
        await page.locator('progress[value="50"]').waitFor();console.log("Avanzamento 50% simulato");
        await page.evaluate(()=>{window.simItem=false});
      }
      await page.getByRole("button",{name:"Tutti",exact:true}).click();
    }
    await page.getByRole("button",{name:"Impostazioni",exact:true}).click();
    await page.getByText("Protezione attiva").waitFor();
    await page.getByText("View + Menu",{exact:true}).click();
    assert.equal(await page.evaluate(()=>localStorage.getItem('console-combo')),'view-menu');
    assert.equal(await page.getByText("Shell disattivata",{exact:true}).isDisabled(),true);
    await page.getByText("Chiudi Epic Games",{exact:true}).click();
    await page.getByText(/Conferma se inattivo/).click();
    assert.equal(await page.evaluate(()=>window.calls.filter(c=>c.command==='native_close').length),1);
    console.log("7 launcher simulati, avvio manuale, download vuoti, combo, protezione shell e chiusura client verificati.");
    await page.evaluate(() => window.listeners["exit-requested"]({payload:null}));
    await button("Lascia aperto").click();
    await page.locator(".exit-card[aria-busy=true]").waitFor();
    assert.deepEqual(await page.locator(".exit-card button").allTextContents(),
      ["Chiudi comunque", "Lascia aperto", "Annulla"]);
    assert.equal(await page.locator(".exit-card button:disabled").count(), 3);
    assert.deepEqual(await page.evaluate(() => window.calls.find(c => c.command === "exit_app").args),
      { closeLaunchers:false, onlyNexusStarted:true, forceClose:false });
    assert.deepEqual(errors,[]);
  }finally{await browser.close()}
}
main().catch(e=>{console.error(e);process.exitCode=1}).finally(()=>server.close());

