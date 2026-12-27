/** Dessine en CSS ce que `graph.rs` demande à ffmpeg : mêmes formules que son filtre `xfade`. */
import type { NativeTransition } from "./types";

export const NATIVE: NativeTransition[] = ["fade", "black", "white", "smoothleft", "smoothright", "slideleft", "slideright", "slideup", "slidedown", "wipeleft", "wiperight", "wipeup", "wipedown", "circleopen", "circleclose", "zoom"];

export interface Look {
  opacity?: number;
  transform?: string;
  clipPath?: string;
  mask?: string;
}
export interface Step {
  from: Look;
  to: Look;
  /** Couleur sous les deux plans. */
  behind?: string;
}

const limit = (x: number) => Math.min(1, Math.max(0, x));
const smooth = (from: number, to: number, x: number) => {
  const t = limit((x - from) / (to - from));
  return t * t * (3 - 2 * t);
};
/** Courbe douce découpée en paliers, comme un dégradé CSS les attend. */
const stops = (alpha: (v: number) => number, at: (v: number) => number, reverse = false) => {
  const points = Array.from({ length: 9 }, (_, i) => i / 8).map((v) => `rgb(0 0 0 / ${alpha(v).toFixed(3)}) ${(at(v) * 100).toFixed(2)}%`);
  return (reverse ? points.reverse() : points).join(", ");
};
const ease = (v: number) => smooth(0, 1, v);

/** `done` va de 0 à 1. */
export function transitionAt(kind: NativeTransition, done: number): Step {
  const q = limit(done);
  const left = 1 - q;
  const through = (behind: string): Step => {
    const from = left * smooth(0.8, 1, left);
    const to = q * (1 - smooth(0.2, 1, left));
    return { behind, from: { opacity: to < 1 ? from / (1 - to) : 0 }, to: { opacity: to } };
  };
  const push = (axis: "X" | "Y", way: number): Step => ({
    from: { transform: `translate${axis}(${way * q * 100}%)` },
    to: { transform: `translate${axis}(${-way * left * 100}%)` },
  });
  const cut = (inset: string): Step => ({ from: {}, to: { clipPath: `inset(${inset})` } });
  const rest = `${left * 100}%`;
  switch (kind) {
    case "fade": return { from: {}, to: { opacity: q } };
    case "black": return through("#000");
    case "white": return through("#fff");
    case "slideleft": return push("X", -1);
    case "slideright": return push("X", 1);
    case "slideup": return push("Y", -1);
    case "slidedown": return push("Y", 1);
    case "wipeleft": return cut(`0 0 0 ${rest}`);
    case "wiperight": return cut(`0 ${rest} 0 0`);
    case "wipeup": return cut(`${rest} 0 0 0`);
    case "wipedown": return cut(`0 0 ${rest} 0`);
    case "smoothleft": return { from: {}, to: { mask: `linear-gradient(to right, ${stops(ease, (v) => v - 1 + 2 * left)})` } };
    case "smoothright": return { from: {}, to: { mask: `linear-gradient(to left, ${stops(ease, (v) => v - 1 + 2 * left)})` } };
    case "circleopen": return { from: {}, to: { mask: `radial-gradient(circle farthest-corner, ${stops((v) => 1 - ease(v), (v) => v - (left - 0.5) * 3)})` } };
    case "circleclose": return { from: {}, to: { mask: `radial-gradient(circle farthest-corner, ${stops(ease, (v) => v - (q - 0.5) * 3)})` } };
    case "zoom": return { from: { transform: `scale(${1 / Math.max(0.02, smooth(0.5, 1, left))})` }, to: { opacity: 1 - smooth(0, 0.5, left) } };
  }
}

export const STEPS = 24;
const COLUMNS = 6;
/** Place d'une étape dans l'image d'un modèle importé : six colonnes, quatre lignes. */
export function tileAt(done: number): string {
  const step = Math.min(STEPS - 1, Math.floor(limit(done) * STEPS));
  return `${((step % COLUMNS) / (COLUMNS - 1)) * 100}% ${(Math.floor(step / COLUMNS) / (STEPS / COLUMNS - 1)) * 100}%`;
}

export function dress(element: HTMLElement, look: Look) {
  const { style } = element;
  style.opacity = String(look.opacity ?? 1);
  style.transform = look.transform ?? "";
  style.clipPath = look.clipPath ?? "";
  style.webkitMask = look.mask ?? "";
}
