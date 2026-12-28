/** Mêmes formules que `domain/picture.rs` : l'atelier montre ce qui sera exporté. */
import type { Area, Effect, EffectKind, Entrance, Fit, Framing, Grade, Layer, Move, Patch } from "./types";

export const PLAIN: Grade = { exposure: 0, contrast: 0, highlights: 0, shadows: 0, saturation: 0, vibrance: 0, temperature: 0, tint: 0, fade: 0, filter: "none", strength: 100, lut: null };
export const isPlain = (grade: Grade) => (Object.keys(PLAIN) as (keyof Grade)[]).every((key) => key === "strength" || grade[key] === PLAIN[key]);

export const WHOLE: Area = { x: 0, y: 0, w: 1, h: 1 };
export const isWhole = (area: Area) => area.w >= 1 && area.h >= 1;

export interface Size {
  w: number;
  h: number;
}

/** Fenêtre dans le fichier, en fractions du fichier. Peut dépasser de 0 à 1. */
export interface Window extends Size {
  x: number;
  y: number;
}

const limit = (v: number, low: number, high: number) => Math.min(high, Math.max(low, v));

export function windowOf(framing: Framing, fit: Fit, source: Size, target: Size): Window {
  const ratio = target.w / target.h;
  const wide = source.w / source.h > ratio;
  const [w, h] = wide === (fit !== "cover") ? [source.w, source.w / ratio] : [source.h * ratio, source.h];
  const zoom = limit(framing.zoom, 1, 12);
  const size = { w: w / zoom / source.w, h: h / zoom / source.h };
  const center = (at: number, side: number) => (side >= 1 ? 0.5 : limit(limit(at, 0, 1), side / 2, 1 - side / 2));
  return { x: center(framing.x, size.w) - size.w / 2, y: center(framing.y, size.h) - size.h / 2, ...size };
}

export const CENTERED: Framing = { atMs: 0, x: 0.5, y: 0.5, zoom: 1 };
const ordered = (framing: Framing[]) => (framing.length === 0 ? [CENTERED] : [...framing].sort((a, b) => a.atMs - b.atMs));

/** Fenêtre à cet instant du plan, d'un point à l'autre en douceur. */
export function windowAt(framing: Framing[], fit: Fit, source: Size, target: Size, atMs: number): Window {
  const points = ordered(framing);
  const after = points.findIndex((p) => p.atMs > atMs);
  const view = (p: Framing) => windowOf(p, fit, source, target);
  if (after === 0) return view(points[0]);
  if (after === -1) return view(points.at(-1)!);
  const [a, b] = [points[after - 1], points[after]];
  const t = (atMs - a.atMs) / (b.atMs - a.atMs);
  const e = t * t * (3 - 2 * t);
  const [from, to] = [view(a), view(b)];
  const mix = (key: keyof Window) => from[key] + (to[key] - from[key]) * e;
  return { x: mix("x"), y: mix("y"), w: mix("w"), h: mix("h") };
}

/** Quand le début d'un plan est coupé, ses points de cadrage gardent leur image. */
export const shiftFraming = <T extends { atMs: number }>(framing: T[], by: number): T[] => {
  if (framing.length < 2 || by === 0) return framing;
  const moved = framing.map((p) => ({ ...p, atMs: Math.round(p.atMs - by) })).sort((a, b) => a.atMs - b.atMs);
  const passed = moved.filter((p) => p.atMs <= 0).at(-1);
  const kept = moved.filter((p) => p.atMs > 0);
  return passed ? [{ ...passed, atMs: 0 }, ...kept] : kept;
};

/** Même passage du fichier, joué plus vite ou plus lentement. */
export function withSpeed(scene: { speed: number; durationMs: number; framing: Framing[] }, speed: number) {
  const ratio = scene.speed / speed;
  return { speed, durationMs: Math.max(300, Math.round(scene.durationMs * ratio)), framing: scene.framing.map((p) => ({ ...p, atMs: Math.round(p.atMs * ratio) })) };
}

type Dose = "blur" | "glow" | "sharpen" | "vignette" | "grain" | "flicker" | "glitch" | "rgb" | "pixel" | "scan" | "shake" | "pulse" | "flash" | "bars" | "mirror" | "flip";
export type Doses = Record<Dose, number>;
const NONE: Doses = { blur: 0, glow: 0, sharpen: 0, vignette: 0, grain: 0, flicker: 0, glitch: 0, rgb: 0, pixel: 0, scan: 0, shake: 0, pulse: 0, flash: 0, bars: 0, mirror: 0, flip: 0 };
const RECIPES: Partial<Record<EffectKind, Partial<Doses>>> = {
  film: { grain: 0.6, vignette: 0.7, flicker: 1 },
  vhs: { rgb: 0.4, scan: 0.6, grain: 0.5, blur: 0.05 },
};

export function dosesOf(effects: Effect[]): Doses {
  const doses = { ...NONE };
  for (const { kind, amount } of effects) {
    const a = limit(amount, 0, 100) / 100;
    if (a === 0) continue;
    if (kind === "mirror" || kind === "flip") doses[kind] = 1;
    else for (const [dose, share] of Object.entries(RECIPES[kind] ?? { [kind]: 1 }) as [Dose, number][]) doses[dose] = Math.min(1, doses[dose] + share * a);
  }
  return doses;
}

/** Arrivée possible pour ce calque : une photo ne s'écrit pas. */
export function arrivalOf({ entrance, card }: Layer): Entrance {
  if (entrance !== "write" && entrance !== "words") return entrance;
  if (!card || card.figure === "code") return "fade";
  return entrance === "words" && card.figure !== "text" ? "write" : entrance;
}

export interface Motion {
  opacity: number;
  /** En fractions de l'écran. */
  dx: number;
  dy: number;
  scale: number;
  /** En degrés. */
  turn: number;
  /** Part déjà tracée d'un texte ou d'un dessin. */
  shown: number;
}

/** Deux points plus proches que cela n'en font qu'un. */
export const NEAR = 120;

export type Pose = Pick<Layer, "x" | "y" | "w" | "h" | "rotation" | "opacity">;
const posed = ({ w, h }: Layer, { x, y, size, rotation, opacity }: Omit<Move, "atMs">): Pose => ({ x, y, w: w * size, h: h * size, rotation, opacity });

/** Place, taille, angle et opacité d'un calque à cet instant de la vidéo. */
export function poseAt(layer: Layer, time: number): Pose {
  if (layer.moves.length === 0) return layer;
  const points = [...layer.moves].sort((a, b) => a.atMs - b.atMs);
  const after = points.findIndex((p) => p.atMs > time - layer.startMs);
  if (after === 0) return posed(layer, points[0]);
  if (after === -1) return posed(layer, points.at(-1)!);
  const [a, b] = [points[after - 1], points[after]];
  const t = (time - layer.startMs - a.atMs) / (b.atMs - a.atMs);
  const e = t * t * (3 - 2 * t);
  const mix = (key: keyof Move) => a[key] + (b[key] - a[key]) * e;
  return posed(layer, { x: mix("x"), y: mix("y"), size: mix("size"), rotation: mix("rotation"), opacity: mix("opacity") });
}

/** Change le point le plus proche de cet instant, ou en crée un. */
export function withPoint(layer: Layer, atMs: number, change: Partial<Pose>): Move[] {
  const near = layer.moves.filter((p) => Math.abs(p.atMs - atMs) <= NEAR).sort((a, b) => Math.abs(a.atMs - atMs) - Math.abs(b.atMs - atMs))[0];
  const at = near?.atMs ?? Math.round(atMs);
  const now = { ...poseAt(layer, layer.startMs + at), ...change };
  const point: Move = { atMs: at, x: now.x, y: now.y, size: now.w / layer.w, rotation: now.rotation, opacity: now.opacity };
  return [...layer.moves.filter((p) => p !== near), point].sort((a, b) => a.atMs - b.atMs);
}

/** Un geste sur un calque animé change le point sous le curseur, pas tout le calque. */
export function repose(layer: Layer, time: number, change: Patch<"layer">): Patch<"layer"> {
  if (layer.moves.length === 0) return change;
  const { x, y, w, h, rotation, opacity } = change;
  const kept = Object.fromEntries(Object.entries({ x, y, w, h, rotation, opacity }).filter(([, v]) => v !== undefined)) as Partial<Pose>;
  return { moves: withPoint(layer, limit(time - layer.startMs, 0, layer.durationMs), kept) };
}

/** État d'un calque à cet instant : arrivée, départ et mouvement continu. Mêmes formules que `infrastructure/picture.rs`. */
export function motionOf(layer: Layer, time: number): Motion {
  const motion = Math.min(layer.motionMs, 5000, layer.durationMs / 2);
  const since = time - layer.startMs;
  const state: Motion = { opacity: 1, dx: 0, dy: 0, scale: 1, turn: 0, shown: 1 };
  const pass = (side: Entrance, elapsed: number, moment: number) => {
    const { x, y, w, h } = poseAt(layer, moment);
    const [left, top] = [x - w / 2, y - h / 2];
    const rest = 1 - limit(elapsed / motion, 0, 1);
    const away = rest ** 3;
    const fade = (length: number) => (state.opacity *= limit(elapsed / length, 0, 1));
    if (side === "fade") fade(motion);
    if (side === "left") state.dx -= (left + w) * away;
    if (side === "right") state.dx += (1 - left) * away;
    if (side === "up") state.dy -= (top + h) * away;
    if (side === "down") state.dy += (1 - top) * away;
    if (side === "pop") state.scale *= Math.max(0.05, 1 - 2.70158 * away + 1.70158 * rest ** 2);
    if (side === "grow") state.scale *= Math.max(0.05, 1 - away);
    if (side === "zoom") state.scale *= 1 + 0.5 * away;
    if (side === "pop" || side === "grow" || side === "zoom") fade(motion / 2);
    if (side === "write" || side === "words") {
      fade(Math.min(150, motion));
      state.shown = 1 - rest;
    }
  };
  if (motion > 0) {
    pass(arrivalOf(layer), since, layer.startMs);
    // Un texte ne s'efface pas lettre après lettre.
    pass(layer.exit === "write" || layer.exit === "words" ? "fade" : layer.exit, layer.durationMs - since, layer.startMs + layer.durationMs);
  }
  const seconds = since / 1000;
  if (layer.idle === "zoom") state.scale *= 1 + (0.15 * since) / layer.durationMs;
  if (layer.idle === "pulse") state.scale *= 1 + 0.06 * Math.sin((Math.PI * seconds) / 1.2) ** 2;
  if (layer.idle === "float") state.dy += 0.012 * Math.sin((2 * Math.PI * seconds) / 3);
  if (layer.idle === "swing") state.turn = 4 * Math.sin((2 * Math.PI * seconds) / 2.4);
  return state;
}

/** Case d'un GIF dans sa grille d'images, à cet instant. Mêmes nombres que `ffmpeg.rs`. */
export function frameAt(durationMs: number, time: number): Window {
  const count = limit(Math.floor((durationMs * 12) / 1000), 1, 64);
  const rows = Math.ceil(count / 8);
  const index = durationMs > 0 ? Math.min(count - 1, Math.floor(((Math.max(0, time) % durationMs) / durationMs) * count)) : 0;
  return { x: (index % 8) / 8, y: Math.floor(index / 8) / rows, w: 1 / 8, h: 1 / rows };
}

/** Dispositions prêtes pour montrer un écran et un visage. `scene` est la place du plan en dessous. */
export type Arrangement = "split" | "round" | "corner" | "full";
export const arrangementLabel: Record<Arrangement, string> = {
  split: "Écran en haut, visage en bas",
  round: "Visage rond dans un coin",
  corner: "Visage dans un coin",
  full: "Tout l’écran",
};
export function arrange(kind: Arrangement, frame: Size): { scene: Area; layer: Pick<Layer, "x" | "y" | "w" | "h" | "shape"> } {
  // Au-dessus des boutons et de la légende des réseaux.
  const side = 0.36;
  const tall = (side * frame.w) / frame.h;
  const inCorner = { x: 0.06 + side / 2, y: Math.min(0.7, 1 - tall / 2 - 0.04), w: side };
  switch (kind) {
    case "split":
      return { scene: { x: 0, y: 0, w: 1, h: 0.55 }, layer: { x: 0.5, y: 0.775, w: 1, h: 0.45, shape: "rect" } };
    case "round":
      return { scene: WHOLE, layer: { ...inCorner, h: tall, shape: "circle" } };
    case "corner":
      return { scene: WHOLE, layer: { ...inCorner, h: Math.min(0.5, tall * 1.25), shape: "rounded" } };
    case "full":
      return { scene: WHOLE, layer: { x: 0.5, y: 0.5, w: 1, h: 1, shape: "rect" } };
  }
}

/** Taille d'une image posée sans la déformer ni la couper. */
export function fitIn(source: Size, frame: Size, share: number): Size {
  const ratio = source.w && source.h ? source.w / source.h : 1;
  const w = Math.min(share, (share * frame.h * ratio) / frame.w);
  return { w, h: (w * frame.w) / ratio / frame.h };
}
