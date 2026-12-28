/** Le même montage dans un autre format. Même règle que `domain/format.rs` : l'aperçu montre ce qui sera exporté. */
import type { Aspect, Layer, Patch, Scene } from "./types";

/** Largeur et hauteur, le petit côté valant 1. */
const SIDES: Record<Aspect, [number, number]> = { portrait: [1, 16 / 9], square: [1, 1], landscape: [16 / 9, 1] };

export interface Box {
  x: number;
  y: number;
  w: number;
  h: number;
}

/** Un élément qui occupe toute la largeur ou toute la hauteur. */
const FULL = 0.98;

/** Une moitié d'écran en haut devient une moitié à gauche quand l'image se couche, et inversement. */
function turns(w: number, h: number, to: Aspect): boolean {
  const part = (v: number) => v >= 0.35 && v <= 0.7;
  return to === "landscape" ? w >= FULL && part(h) : to === "portrait" ? h >= FULL && part(w) : false;
}

/** Nouvelle place d'un élément, son centre en `x` et `y`, et ce que devient la taille de ses lettres. */
export function refit({ x, y, w, h }: Box, from: Aspect, to: Aspect): Box & { scale: number } {
  if (from === to) return { x, y, w, h, scale: 1 };
  const [[fw, fh], [tw, th]] = [SIDES[from], SIDES[to]];
  const shrink = Math.min(tw / fw, th / fh, 1);
  if (w >= FULL && h >= FULL) return { x, y, w, h, scale: shrink };
  if (turns(w, h, to)) return { x: y, y: x, w: h, h: w, scale: shrink };
  // Une image moins haute : tout rapetisse un peu, pour que deux textes voisins ne se touchent pas.
  const base = th < fh ? 0.7 : 1;
  const [pw, ph] = [w * fw, h * fh];
  const scale = Math.min(base, (Math.max(w, 0.92) * tw) / pw, (Math.max(h, 0.92) * th) / ph);
  const [nw, nh] = [(pw * scale) / tw, (ph * scale) / th];
  // Ce qui était entier à l'écran le reste.
  const keep = (at: number, before: number, after: number) => (at - before / 2 >= -0.01 && at + before / 2 <= 1.01 && after <= 1 ? Math.min(1 - after / 2, Math.max(after / 2, at)) : at);
  return { x: keep(x, w, nw), y: keep(y, h, nh), w: nw, h: nh, scale };
}

export function refitLayer(layer: Layer, from: Aspect, to: Aspect): Pick<Layer, "x" | "y" | "w" | "h" | "moves" | "card"> {
  const { scale, ...place } = refit(layer, from, to);
  const moves = layer.moves.map((m) => {
    const { x, y } = refit({ x: m.x, y: m.y, w: layer.w * m.size, h: layer.h * m.size }, from, to);
    return { ...m, x, y };
  });
  return { ...place, moves, card: layer.card && { ...layer.card, size: layer.card.size * scale, thickness: layer.card.thickness * scale } };
}

export function refitScene({ area }: Pick<Scene, "area">, from: Aspect, to: Aspect): Patch<"scene"> {
  return from !== to && turns(area.w, area.h, to) ? { area: { x: area.y, y: area.x, w: area.h, h: area.w } } : {};
}
