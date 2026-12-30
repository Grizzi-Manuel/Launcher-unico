import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { isTauri } from "../api";
import type { StoreId } from "./EmbeddedPage";
import { DownloadProgress, SteamDownloadsPane } from "./SteamPage";

type Snapshot={source:string;partial:boolean;items:{title:string;status:string;current:number;total:number}[]};
const queueHint:Record<StoreId,string>={
  steam:"Download",epic:"Gestione download",xbox:"Coda di installazione",gog:"Download",
  ea:"Gestione download",ubisoft:"Download",rockstar:"Download e aggiornamenti"
};
export function Downloads({id,name,refresh,open}:{id:StoreId;name:string;refresh:()=>Promise<void>;open:()=>void}){
  const [snapshot,setSnapshot]=useState<Snapshot>();
  const [error,setError]=useState("");
  useEffect(()=>{
    if(id==="steam"||!isTauri())return;
    let active=true,previous=0,timer:number;
    async function read(){
      try{
        const result=await invoke<Snapshot>("download_queue",{id});
        if(!active)return;
        if(previous>result.items.length)void refresh();
        previous=result.items.length;setSnapshot(result);setError("");
      }catch(e){if(active)setError(String(e))}
      finally{if(active)timer=window.setTimeout(read,id==="xbox"?10000:4500)}
    }
    void read();
    return ()=>{active=false;clearTimeout(timer)};
  },[id,refresh]);
  return <div className="queue-page">
    <div className="queue-actions"><button className="btn-secondary" onClick={open}>Gestisci nel client</button>
    <p className="steam-help">{name} · {queueHint[id]} · Per installare, sospendere o riprendere usa il client.</p></div>
    {id==="steam" ? <SteamDownloadsPane refreshGames={refresh}/> :
    <section className="steam-downloads" aria-label={"Coda "+name}>
      <h1>Download {name}</h1>
      {!isTauri()?<p>Disponibile nell’app Windows.</p>:error?<p role="status">{error} Nuovo tentativo in corso.</p>:!snapshot?
      <p role="status">Lettura della coda…</p>:<>
        <p>{snapshot.source}</p>
        {!snapshot.items.length?<div className="queue-empty"><strong role="status">Nessun download in corso</strong>
        {snapshot.partial&&<p>Tra le attività leggibili da Nexus. Controlla il client per confermare.</p>}</div>:
        <ul>{snapshot.items.map((item,n)=><li key={n}>
          <div className="steam-download-title"><strong>{item.title}</strong><span>{item.status}</span></div>
          {item.total>0&&<DownloadProgress label="Scaricati" current={item.current} total={item.total}/>}
        </li>)}</ul>}
      </>}
    </section>}
  </div>
}
