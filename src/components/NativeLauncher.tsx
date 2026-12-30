import { useEffect, useRef, useState } from "react";
import { createPortal } from "react-dom";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { isTauri } from "../api";
import { NexusLogo } from "./Icons";
import type { StoreId } from "./EmbeddedPage";

const combos = [
  ["shoulders-view", "LB + RB + View"], ["view-menu","View + Menu"],
  ["sticks-menu","L3 + R3 + Menu"], ["off", "Solo tastiera"],
] as const;
const selected = () => combos.find(([key]) => localStorage.getItem("console-combo") === key) ?? combos[0];
export function syncCombo() {
  if (isTauri()) void invoke("configure_combo", {combo: selected()[0]});
}
const labels:Record<string,string> = {steam:"Steam", xbox:"Xbox", epic:"Epic Games", ea:"EA App", rockstar:"Rockstar", gog:"GOG Galaxy", ubisoft:"Ubisoft Connect"};

export function ConsoleControls({clientsOnly=false}:{clientsOnly?:boolean}) {
  const [combo, setCombo] = useState(selected);
  const [ready,setReady] = useState(false);
  const [clients,setClients] = useState<string[]>([]);
  const [confirm,setConfirm] = useState("");
  const [busy,setBusy]=useState(false);
  const [status,setStatus] = useState("");
  useEffect(()=>{
    if (!isTauri()) return;
    let live=true;
    const poll=()=>{
      void invoke<boolean>("guard_ready").then(value=>{if(live)setReady(value)});
      void invoke<string[]>("native_background").then(list=>{if(live)setClients(list)}).catch(()=>{if(live)setStatus("Un client non risponde.")});
    };
    poll();
    const timer=setInterval(poll,3000);
    return ()=>{live=false;clearInterval(timer)};
  },[]);
  return <section className="settings-card console-controls">
    {!clientsOnly && <>
    <h3>Console Fullscreen</h3>
    <div className="setting-row"><div>Recupero di emergenza
      <small>Ctrl + Alt + F12 apre Gestione attività anche se Nexus non risponde.</small>
    </div><span className="guard-state" data-ready={ready}>{ready ? "Protezione attiva" : "In attesa del processo"}</span></div>
    <div className="setting-row"><div>Menu rapido<small>Tieni premuta la combinazione per 2 secondi. Ctrl + Alt + N torna alla Home.</small></div></div>
    <div className="action-row">{combos.map(option=><button type="button" className="filter-pill" key={option[0]} aria-pressed={combo===option} onClick={()=>{
      localStorage.setItem("console-combo",option[0]);setCombo(option);syncCombo();
    }}>{option[1]}</button>)}</div>
    </>}
    <div className="setting-row"><div>Client nascosti<small>Chiudi solo quelli senza giochi o aggiornamenti attivi. Per Xbox e GOG conferma che la coda sia ferma. Dopo i controlli Nexus terminerà i processi residui.</small></div></div>
    {clients.length===0 && <p className="steam-help">Nessun client nascosto da gestire.</p>}
    <div className="action-row">{clients.map(id=><button key={id} disabled={busy} type="button" className="btn-secondary" onClick={async()=>{
      if(confirm!==id){setConfirm(id);return;}
      setBusy(true);setStatus("Controllo attività e chiusura di "+labels[id]+"…");
      try {const response=await invoke<string>("native_close",{id});setStatus(response);setClients(current=>current.filter(key=>key!==id));} catch(e){setStatus(String(e))}
      setBusy(false);setConfirm("");
    }}>{confirm===id ? "Conferma se inattivo · " : "Chiudi "}{labels[id]}</button>)}
    {confirm&&<button className="btn-secondary" onClick={()=>setConfirm("")}>Annulla</button>}</div>
    {status&&<p role="status">{status}</p>}
  </section>;
}

export function Transition({title,art,onCancel,subtitle}:{title:string;art?:string|null;onCancel:()=>void;subtitle?:string}) {
  return createPortal(<div className="modal-backdrop console-transition" role="dialog" aria-modal="true" aria-label="Avvio in corso">
    {art && <img className="console-art" src={art} alt="" />}
    <div className="console-center">
      <div className="console-wordmark"><NexusLogo size={32}/> NEXUS</div>
      <h1>{title}</h1>
      <div className="console-track" aria-hidden="true"><i/></div>
      <p role="status">{subtitle || "Avvio in corso…"}</p>
      <button type="button" className="btn-secondary" onClick={onCancel}><b>B</b> Annulla</button>
      <small>Interrompe solo l’attesa. I download proseguono.</small>
    </div>
  </div>,document.body);
}

type PanelState = {token:number;phase:"opening"|"attached"|"controlled"|"error";detail:string;hwnd:number;dpi:number;pid:number;child:boolean};
let sequence=Date.now();
export function NativeLauncher({id,name,back}:{id:StoreId;name:string;back:()=>void}) {
  const box=useRef<HTMLDivElement>(null);
  const [state,setState]=useState<PanelState>();
  const [attempt,setAttempt]=useState(0);
  const controlled=id==="xbox" || id==="gog";
  useEffect(()=>{
    const el=box.current;
    if(!el)return;
    const token=++sequence;
    let active=true,started=false,previous="";
    setState(undefined);
    const error=(message:unknown)=>{if(active)setState({phase:"error",detail:String(message),token,hwnd:0,pid:0,dpi:0,child:false})};
    if(!isTauri()){error("Il client è disponibile nell’app Windows.");return;}
    const place=()=>{
      if(!active)return;
      const r=el.getBoundingClientRect(), d=window.devicePixelRatio || 1;
      const bounds={x:Math.round(r.left*d),y:Math.round(r.top*d),width:Math.round(r.width*d),height:Math.round(r.height*d)};
      const key=JSON.stringify(bounds);
      if(r.width<10||r.height<10||previous===key)return;
      previous=key;
      void invoke(started?"native_resize":"native_panel",{id,token,bounds}).catch(error);
      started=true;
    };
    const observer=new ResizeObserver(place);
    const off=listen<PanelState>("native-state",ev=>{
      if(!active||ev.payload.token!==token)return;
      setState(ev.payload);
    });
    let timer:number|undefined;
    void off.then(()=>{
      if(!active)return;
      observer.observe(el);
      window.addEventListener("resize",place);
      timer=window.setInterval(place,850);
      requestAnimationFrame(()=>requestAnimationFrame(place));
    }).catch(error);
    return ()=>{
      active=false;observer.disconnect();window.removeEventListener("resize",place);
      clearInterval(timer);void off.then(fn=>fn());
      if(started)void invoke("native_hide",{token});
    };
  },[id,attempt,controlled]);
  const opening=!state || state.phase==="opening";
  return <>
    <div className={controlled && !opening && state.phase!=="error" ? "native-strip console-dedicated" : "native-strip"}>
      <button className="btn-secondary" onClick={back}>‹ Torna a Nexus</button>
      <span>{labels[id]} · {state?.phase==="error"?"Connessione interrotta":controlled?"App originale · Ctrl + Alt + N per tornare":"Client nativo"}</span>
      <span className="return-keys">Home · Ctrl + Alt + N {selected()[0]!=="off"&&" · Menu rapido · "+selected()[1]+" (2 s)"}</span>
    </div>
    <div className={"native-launcher"+(controlled?" full-client":"")} data-phase={state?.phase??"opening"} data-child={state?.child} data-hwnd={state?.hwnd} data-dpi={state?.dpi} data-pid={state?.pid} ref={box}>
      {opening&&<Transition title={labels[id]??name} subtitle={state?.detail || (controlled ? "Avvio in corso…  ·  Ctrl + Alt + N per tornare" : undefined)} onCancel={back}/>}
      {state?.phase==="error"&&<section className="service-error"><h2>{labels[id]}</h2><p role="alert">{state.detail}</p>
        <button className="btn-secondary" onClick={()=>setAttempt(a=>a+1)}>Riprova</button>
      </section>}
    {controlled&&state?.phase==="controlled"&&<section className="service-error"><NexusLogo size={44}/><h2>{labels[id]} in esecuzione</h2><p>Premi Ctrl + Alt + N per tornare a Nexus.</p><button className="btn-secondary" onClick={back}>Torna alla Home</button></section>}
    </div>
  </>;
}

