import { useEffect, useLayoutEffect, useRef, useState } from "react";
import type { TabId } from "../types";

export const MAIN_TABS = [
  { id: "all", label: "Tutti" },
  { id: "apps", label: "App" },
  { id: "news", label: "Notizie" },
  { id: "settings", label: "Impostazioni" },
] as const;

export function MainNavigation({ active, onSelect }: {
  active: TabId;
  onSelect: (tab: TabId) => void;
}) {
  const nav = useRef<HTMLElement>(null);

  useLayoutEffect(() => {
    const bar = nav.current;
    const current = bar?.querySelector<HTMLElement>("[aria-current]");
    if (!bar || !current) return;
    const measure = () => {
      bar.style.setProperty("--tab-left", current.offsetLeft + "px");
      bar.style.setProperty("--tab-width", current.offsetWidth + "px");
    };
    measure();
    const observer = new ResizeObserver(measure);
    observer.observe(bar);
    bar.querySelectorAll("button").forEach(button => observer.observe(button));
    return () => observer.disconnect();
  }, [active]);

  return (
    <nav ref={nav} className="nav-tabs" aria-label="Navigazione principale">
      <span className="tab-indicator" aria-hidden="true" />
      {MAIN_TABS.map(tab => (
        <button key={tab.id} type="button" className="nav-tab"
          aria-current={active === tab.id ? "page" : undefined} onClick={() => onSelect(tab.id)}>
          {tab.label}
        </button>
      ))}
    </nav>
  );
}

type ArtProps = {
  src: string | null;
  kind: "cover" | "hero";
  onReject?: (broken: boolean) => void;
};

// Conserva un solo fotogramma precedente. Le letture in ritardo non cambiano la selezione.
function ArtLayer({ src, kind, onReject }: ArtProps) {
  const [images, setImages] = useState<{ current: string | null; previous: string | null }>({
    current: null, previous: null,
  });
  const reject = useRef(onReject);
  reject.current = onReject;

  useEffect(() => {
    const show = (next: string | null) => {
      setImages(old => old.current === next ? old : { current: next, previous: old.current });
    };
    if (!src) {
      show(null);
      return;
    }
    const image = new Image();
    image.decoding = "async";
    const fail = (broken: boolean) => {
      show(null);
      reject.current?.(broken);
    };
    image.onload = () => {
      const { naturalWidth: width, naturalHeight: height } = image;
      if (kind === "hero" && (width < 960 || height < 450 || width <= height)) fail(false);
      else show(src);
    };
    image.onerror = () => fail(true);
    image.src = src;
    return () => { image.onload = image.onerror = null; };
  }, [src, kind]);

  useEffect(() => {
    if (!images.previous) return;
    const id = window.setTimeout(() => setImages(old => ({ ...old, previous: null })), 620);
    return () => window.clearTimeout(id);
  }, [images]);

  return (
    <div className={`art-layer art-${kind}`}>
      {images.previous && <img key={images.previous} className="outgoing" src={images.previous} alt="" />}
      {images.current && <img key={images.current} src={images.current} alt="" />}
    </div>
  );
}

export function Backdrop({ hero, cover, onReject }: {
  hero: string | null;
  cover: string | null;
  onReject: ArtProps["onReject"];
}) {
  return (
    <div className="backdrop-layer" aria-hidden="true">
      <svg className="ambient-lines" viewBox="0 0 1200 700" preserveAspectRatio="xMidYMid slice" fill="none">
        <defs>
          <linearGradient id="light-trace" x1="0" x2="1" y1="0" y2="0">
            <stop offset=".2" stopColor="currentColor" stopOpacity="0" />
            <stop offset=".72" stopColor="currentColor" />
            <stop offset="1" stopColor="currentColor" stopOpacity="0" />
          </linearGradient>
        </defs>
        <g stroke="url(#light-trace)" strokeWidth=".8">
          {Array.from({ length: 16 }, (_, i) => (
            <path key={i} d={`M-100 ${480 + i * 12} Q550 ${750 - i * 20} 860 ${310 + i * 6} T1440 ${100 + i * 22}`} />
          ))}
        </g>
      </svg>
      <ArtLayer src={cover} kind="cover" />
      <ArtLayer src={hero} kind="hero" onReject={onReject} />
      <div className="backdrop-vignette" />
    </div>
  );
}
