import { useEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { isTauri } from "../api";

export type StoreId = "steam" | "epic" | "gog" | "xbox" | "ea" | "ubisoft" | "rockstar";
// Le chiamate vanno in fila: "nascondi" non deve superare un "mostra" ancora in corso
let queue: Promise<unknown> = Promise.resolve();
function enqueue(job: () => Promise<unknown>) {
  queue = queue.then(job, job);
  return queue;
}

export function reloadEmbeddedPage(page: "discord" | "spotify") {
  return enqueue(() => invoke("reload_embedded_page", { page }));
}

export function EmbeddedPage({ page, name, notify }: {
  page: StoreId | "steam-library" | "gog-library" | "discord" | "spotify";
  name: string;
  notify: (message: string, error?: boolean) => void;
}) {
  const box = useRef<HTMLDivElement>(null);
  const [status, setStatus] = useState<"opening" | "open" | "failed">("opening");
  const [attempt, setAttempt] = useState(0);
  const [dialog,setDialog]=useState<"dialog"|"dialog-error"|"dialog-ready"|null>(null);
  const [host,setHost]=useState("");
  const popup=useRef<HTMLDivElement>(null);
  const dialogOpen=!!dialog;
  useEffect(()=>{
    if(dialog!=="dialog")return;
    const timeout=setTimeout(()=>setDialog("dialog-error"),35000);
    return ()=>clearTimeout(timeout);
  },[dialog]);
  const action=(action:string,bounds?:number[])=>invoke("store_dialog",{page,action,bounds:bounds??null}).catch(err=>setNotice(String(err)));
  useEffect(()=>{
    const el=popup.current;
    if(!el||!dialogOpen)return;
    const place=()=>{
      const r=el.getBoundingClientRect(),d=window.devicePixelRatio||1;
      if(r.width>0&&r.height>0)void action("place",[r.left,r.top,r.width,r.height].map(n=>Math.round(n*d)));
    };
    const observer=new ResizeObserver(place);
    el.parentElement?.querySelector("button")?.focus({preventScroll:true});
    observer.observe(el);place();
    window.addEventListener("resize",place);

    return ()=>{observer.disconnect();window.removeEventListener("resize",place)};
  },[dialogOpen,page]);
  useEffect(()=>{
    if(status!=="opening")return;
    const timeout=setTimeout(()=>{setStatus("failed");setNotice("Il negozio non ha risposto in tempo.")},35000);
    return ()=>clearTimeout(timeout)
  },[status,attempt]);
  const [notice, setNotice] = useState("");
  useEffect(() => {
    const element = box.current;
    if (!isTauri() || !element) return;
    let active = true;
    let pending = false;
    let failed = false;
    let bounds = "";
    let unlisten: (() => void) | undefined;
    let listening = false;
    const place = () => {
      if (pending || failed || !listening) return;
      pending = true;
      void enqueue(async () => {
        pending = false;
        if (!active || failed) return;
        const rect = element.getBoundingClientRect();
        const x = Math.round(rect.left);
        const y = Math.round(rect.top);
        const width = Math.round(rect.right) - x;
        const height = Math.round(rect.bottom) - y;
        if (width <= 0 || height <= 0) {
          if (bounds) {
            await invoke("hide_embedded_page", { page });
            bounds = "";
          }
          return;
        }
        const nextBounds = `${x},${y},${width},${height}`;
        if (nextBounds === bounds) return;
        await invoke("show_embedded_page", { page, x, y, width, height, reveal: !bounds });
        bounds = nextBounds;

      }).catch((error) => {
        if (!active) return;
        failed = true;
        setStatus("failed");
        notify(String(error), true);
      });
    };
    const watch = new ResizeObserver(place);
    watch.observe(element);
    const state=listen<string>("store-state-"+page,({payload})=>{
        if(!active)return;
        if(payload==="loading")setStatus("opening");
        if(payload==="ready"){setStatus("open");setNotice("")}
        if(payload==="failed")setStatus("failed");
        if(payload==="dialog"||payload==="dialog-ready"||payload==="dialog-error")setDialog(payload);
        if(payload==="closed"){setDialog(null);setHost("");}
        if(payload.startsWith("host:"))setHost(payload.slice(5));
    });
    void Promise.all([state,listen<string>(`embedded-notice-${page}`, ({ payload }) => {
      if (active) setNotice(payload);
    })]).then((callbacks) => {
      const remove=()=>callbacks.forEach(fn=>fn());
      if (!active) return remove();
      unlisten = remove;
      listening = true;
      place();
    }).catch((error) => {
      if (active) {
        setStatus("failed");
        notify(String(error), true);
      }
    });
    window.addEventListener("resize", place);
    return () => {
      active = false;
      unlisten?.();
      watch.disconnect();
      window.removeEventListener("resize", place);
      void enqueue(() => invoke("hide_embedded_page", { page })).catch((error) => notify(String(error), true));
    };
  }, [attempt, page, notify]);
  return (
    <div className="embedded-service">
    {notice && <div className="embedded-notice" role="status">
      <span>{notice}</span>
      <button type="button" className="btn-secondary" onClick={() => setNotice("")}>Chiudi avviso</button>
    </div>}
    {dialog && <div className="modal-backdrop store-dialog" role="dialog" aria-modal="true" aria-label="Finestra del negozio">
      <section><header><button className="btn-secondary" onClick={()=>action("back")}>‹ Indietro · B</button>
       <strong>{host||name}</strong><button className="btn-secondary" onClick={()=>action("close")}>Chiudi</button></header>
       <div ref={popup} className="popup-frame">
        {dialog==="dialog"&&<p role="status">Apertura della finestra…</p>}
        {dialog==="dialog-error"&&<p role="alert">Il servizio non ha completato questo passaggio in Nexus. Torna indietro o chiudi la finestra.</p>}
       </div>
      </section>
    </div>}
    <div className="store-frame" ref={box}>
      {!isTauri() && <p>Disponibile nell’app desktop.</p>}
      {isTauri() && status === "opening" && <div className="store-wait" role="status"><div className="spinner"/><p>Apertura di {name}…</p></div>}
      {status === "failed" && (
        <div className="service-error">
          <p role="alert">Impossibile aprire {name}.</p>
          <button type="button" className="btn-secondary" onClick={() => {
            setStatus("opening");
            setNotice("");
            void invoke("reload_embedded_page",{page}).catch(()=>setAttempt((value)=>value+1));
          }}>Riprova</button>
        </div>
      )}
    </div>
    </div>
  );
}
