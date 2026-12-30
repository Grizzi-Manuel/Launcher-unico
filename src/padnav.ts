export type Dir = "up" | "down" | "left" | "right";

export const padRoot = () =>
  document.querySelector<HTMLElement>(".modal-backdrop") ?? document.querySelector<HTMLElement>(".app-shell")!;

/** Elemento selezionato col pad, solo se sta nella finestra in primo piano */
export function padFocused(): HTMLElement | null {
  const el = document.activeElement as HTMLElement | null;
  return el && el !== document.body && !el.classList.contains("game-card") && padRoot().contains(el) ? el : null;
}

export function padFocus(el: HTMLElement | null | undefined) {
  if (!el) return;
  document.body.classList.add("pad");
  el.focus({ preventScroll: true });
  el.scrollIntoView({ block: "nearest", inline: "nearest" });
}

/** Sposta la selezione sull'elemento più vicino nella direzione indicata */
export function padMove(dir: Dir) {
  const all = Array.from(padRoot().querySelectorAll<HTMLElement>("button:not(:disabled), input, video"))
    .filter((e) => !e.classList.contains("game-card") && e.getClientRects().length > 0);
  const cur = padFocused();
  if (!cur) return padFocus(all[0]);
  const a = cur.getBoundingClientRect();
  let best: HTMLElement | undefined;
  let bestScore = Infinity;
  for (const e of all) {
    const b = e.getBoundingClientRect();
    const dx = b.x + b.width / 2 - (a.x + a.width / 2);
    const dy = b.y + b.height / 2 - (a.y + a.height / 2);
    const main = dir === "left" ? -dx : dir === "right" ? dx : dir === "up" ? -dy : dy;
    const side = Math.abs(dir === "left" || dir === "right" ? dy : dx);
    if (e !== cur && main > 4 && main + side * 2.5 < bestScore) {
      best = e;
      bestScore = main + side * 2.5;
    }
  }
  padFocus(best);
}
