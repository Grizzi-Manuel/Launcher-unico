import { useState,useEffect,useRef } from "react";
import { invoke } from "@tauri-apps/api/core";
import { padFocus } from "../padnav";
import type { StoreId } from "./EmbeddedPage";
import type { Section } from "./LauncherPage";
import { ConsoleControls } from "./NativeLauncher";
import { CloseIcon, NexusLogo } from "./Icons";
type Audio={level:number;muted:boolean};
type Info={audio:Audio|null;network:string;profiles:string[];game:string|null};
type Props={stores:{id:StoreId;label:string}[];power:()=>void;home:()=>void;onClose:()=>void;navigate:(id:StoreId,view:Section)=>void};
export function QuickMenu({stores,power,home,onClose,navigate}:Props){
  const [data,setData]=useState<Info>();
  const [section,setSection]=useState<"downloads"|"store"|"installed"|"wifi"|"clients">("downloads");
  const [confirm,setConfirm]=useState(false);
  const [note,setNote]=useState("");
  const first=useRef<HTMLButtonElement>(null);
  const [busy,setBusy]=useState(false);
  useEffect(()=>{
    let live=true;
    const read=()=>void invoke<Info>("quick_status").then(v=>{if(live)setData(v)}).catch(()=>{if(live)setNote("Stato di Windows non disponibile.")});
    padFocus(first.current);read(); const timer=setInterval(read,5000);
    return ()=>{live=false;clearInterval(timer)};
  },[]);
  const call=async(fn:()=>Promise<void>)=>{if(busy)return;setBusy(true);setNote("");try{await fn()}catch(e){setNote(String(e))}finally{setBusy(false)}};
  const audio=(action:string)=>call(async()=>{
    const result=await invoke<Audio>("quick_audio",{action});
    setData(d=>d?{...d,audio:result}:d);
  });
  const game=(action:string)=>call(async()=>{
    await invoke("game_action",{action});
    setConfirm(false);
    if(action==="resume")onClose();else setNote(action==="force"?"Richiesta la terminazione del gioco.":"Richiesta di uscita inviata.");
  });
  return <div className="modal-backdrop" onClick={onClose}>
    <section className="modal-card quick-menu" role="dialog" aria-modal="true" aria-label="Menu rapido" onClick={e=>e.stopPropagation()}>
     <header><NexusLogo size={28}/><h2>Menu rapido</h2><button className="btn-icon" aria-label="Chiudi menu" onClick={onClose}><CloseIcon/></button></header>
     <div className="quick-row">
       <button className="btn-secondary" ref={first} onClick={home}>Home</button>
       <button className="btn-secondary" onClick={power}>Alimentazione e sistema</button>
       <span className="quick-hint">A Seleziona · B Indietro</span>
     </div>
     {data?.game&&<section className="quick-game"><strong>{data.game}</strong><div className="quick-row">
       {confirm?<><span>Potresti perdere i progressi non salvati.</span><button className="btn-secondary" onClick={()=>setConfirm(false)}>Annulla</button><button className="btn-danger" onClick={()=>game("force")}>Conferma chiusura forzata</button></>:
       <><button className="btn-secondary" onClick={()=>game("resume")}>Riprendi</button><button className="btn-secondary" onClick={()=>game("close")}>Esci dal gioco</button><button className="btn-secondary" onClick={()=>setConfirm(true)}>Forza chiusura</button></>}
     </div></section>}
     <div className="quick-system">
       <section><strong>Audio {data?.audio && " · "+data.audio.level+"%"}</strong>
       {data?.audio?<div className="quick-row">
         <button aria-label="Abbassa volume" onClick={()=>audio("down")}>−</button>
         <progress max={100} value={data.audio.level} aria-label="Volume"/>
         <button aria-label="Alza volume" onClick={()=>audio("up")}>+</button>
         <button onClick={()=>audio("mute")}>{data.audio.muted?"Riattiva":"Muto"}</button>
       </div>:<p>{data?"Audio non disponibile":"Rilevamento…"}</p>}</section>
       <section><strong>Rete</strong><div className="quick-row"><span>{data?.network||"Verifica…"}</span><button onClick={()=>setSection("wifi")}>Wi-Fi</button></div></section>
     </div>
     <nav className="steam-actions" aria-label="Strumenti rapidi">
      {([["downloads","Download"],["store","Negozi"],["installed","Installati"],["clients","Client nascosti"],["wifi","Wi-Fi"]] as const).map(([v,label])=>
       <button key={v} className="filter-pill" aria-pressed={section===v} onClick={()=>{setNote("");setSection(v)}}>{label}</button>)}
     </nav>
     {section==="clients"?<ConsoleControls clientsOnly/>:section==="wifi"?<>
       <p>Reti salvate in Windows</p><div className="quick-row">
       {data?.profiles.length?data.profiles.map(p=><button className="btn-secondary" key={p} onClick={()=>call(async()=>{await invoke("quick_network",{profile:p});setNote("Connessione richiesta. Controlla lo stato di rete.")})}>{p}</button>):<span>Nessuna rete salvata disponibile.</span>}</div>
     </>:<div className="quick-links">{stores.map(s=><button className="btn-secondary" key={s.id} onClick={()=>navigate(s.id,section)}>{s.label}</button>)}
       {section==="store"&&<button className="btn-secondary" onClick={()=>navigate("gog","gog-library")}>GOG offline</button>}</div>}
     {note&&<p role="status">{note}</p>}
    </section>
  </div>
}
