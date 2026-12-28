/** Volets fermables et redimensionnables. Leur état reste sur ce PC. */
import { useSyncExternalStore, type KeyboardEvent, type PointerEvent } from "react";
import { SidebarSimple } from "@phosphor-icons/react";
import { setPreferences, usePreferences } from "./preferences";

const PANELS = {
  nav: { label: "Menu", size: 208, min: 170, max: 340, side: "left", closed: true },
  library: { label: "Fichiers", size: 256, min: 200, max: 520, side: "left" },
  speech: { label: "Paroles", size: 460, min: 300, max: 760, side: "left" },
  inspector: { label: "Réglages", size: 280, min: 220, max: 520, side: "right" },
  details: { label: "Fiche", size: 272, min: 220, max: 460, side: "right" },
  timeline: { label: "Ligne de temps", size: 340, min: 256, max: 680, side: "bottom" },
} as const satisfies Record<string, { label: string; size: number; min: number; max: number; side: string; closed?: boolean }>;
export type PanelName = keyof typeof PANELS;

export function usePanel(name: PanelName) {
  const { panels } = usePreferences();
  const saved = panels[name];
  const { size: usual, min, max } = PANELS[name];
  /** Le menu s'ouvre sur ses icônes seules. */
  const usually = !("closed" in PANELS[name]);
  const save = (change: { size?: number; open?: boolean }) =>
    setPreferences({ panels: { ...panels, [name]: { size: usual, open: usually, ...saved, ...change } } });
  return { size: Math.min(max, Math.max(min, saved?.size ?? usual)), open: saved?.open ?? usually, save };
}

/** Bord à tirer. La taille n'est enregistrée qu'au relâchement. */
export function Splitter({ panel }: { panel: PanelName }) {
  const { label, min, max, side, size: usual } = PANELS[panel];
  const { size, save } = usePanel(panel);
  const across = side === "bottom";
  const clamp = (value: number) => Math.round(Math.min(max, Math.max(min, value)));
  const toward = side === "left" ? 1 : -1;
  const show = (element: HTMLElement, value: number) => element.parentElement?.style.setProperty(`--${panel}`, `${value}px`);
  const sizeAt = (e: PointerEvent<HTMLElement>) => {
    const [from, start] = e.currentTarget.dataset.origin!.split(":").map(Number);
    return clamp(start + ((across ? e.clientY : e.clientX) - from) * toward);
  };
  const end = (e: PointerEvent<HTMLElement>) => {
    if (!e.currentTarget.dataset.origin) return;
    const next = sizeAt(e);
    delete e.currentTarget.dataset.origin;
    if (next !== size) save({ size: next });
  };
  const onKeyDown = (e: KeyboardEvent) => {
    const step = { ArrowLeft: across ? 0 : -16, ArrowRight: across ? 0 : 16, ArrowUp: across ? -16 : 0, ArrowDown: across ? 16 : 0 }[e.key];
    if (!step) return;
    e.preventDefault();
    e.stopPropagation();
    save({ size: clamp(size + step * toward) });
  };
  return (
    <div
      className={`splitter ${side}`}
      role="separator"
      tabIndex={0}
      aria-label={`Largeur du volet ${label}`}
      aria-orientation={across ? "horizontal" : "vertical"}
      aria-valuenow={size}
      aria-valuemin={min}
      aria-valuemax={max}
      title="Tire pour redimensionner, double-clique pour rétablir"
      // Sans preventDefault, WebKit commence une sélection et coupe le geste.
      onMouseDown={(e) => e.preventDefault()}
      onPointerDown={(e) => {
        if (e.button !== 0) return;
        e.currentTarget.setPointerCapture(e.pointerId);
        e.currentTarget.dataset.origin = `${across ? e.clientY : e.clientX}:${size}`;
      }}
      onPointerMove={(e) => e.currentTarget.dataset.origin && show(e.currentTarget, sizeAt(e))}
      onPointerUp={end}
      onPointerCancel={end}
      onDoubleClick={() => save({ size: usual })}
      onKeyDown={onKeyDown}
    />
  );
}

export function PanelToggle({ panel }: { panel: PanelName }) {
  const { label, side } = PANELS[panel];
  const { open, save } = usePanel(panel);
  const text = `${open ? "Masquer" : "Afficher"} le volet ${label}`;
  return (
    <button type="button" className="icon-button panel-toggle" aria-pressed={open} aria-label={text} data-tip={text} onClick={() => save({ open: !open })}>
      <SidebarSimple size={18} className={side === "right" ? "mirrored" : ""} aria-hidden />
    </button>
  );
}

export function useMedia(query: string): boolean {
  return useSyncExternalStore(
    (run) => {
      const media = window.matchMedia(query);
      media.addEventListener("change", run);
      return () => media.removeEventListener("change", run);
    },
    () => window.matchMedia(query).matches,
  );
}
