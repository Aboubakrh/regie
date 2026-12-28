/** Propose un bruitage là où quelque chose bouge à l'écran. */
import { coverTitle, type Placed } from "./timeline";
import type { CodeAction, Cue, Layer, SoundEffect, Transition } from "./types";

export interface Suggestion {
  id: string;
  reason: string;
  /** Moment de l'action. Le plus fort du bruitage doit y tomber. */
  atMs: number;
  /** Le premier est le conseillé. */
  options: string[];
  /** Part du volume normal d'un bruitage. */
  volume: number;
  /** Coupe un bruitage long, comme la frappe au clavier. */
  lengthMs: number | null;
}
type Idea = Pick<Suggestion, "options" | "volume"> & { name: string; lengthMs?: number };

const SLIDE: Idea = { name: "Glissement", options: ["glisse-doux", "glisse-rapide", "glisse-grave", "aller-retour"], volume: 0.8 };
const WIPE: Idea = { name: "Volet", options: ["glisse-rapide", "glisse-doux", "tissu", "page"], volume: 0.7 };
const SOFT: Idea = { name: "Passage doux", options: ["glisse-doux", "glisse-long", "glisse-aigu"], volume: 0.6 };
/** Un simple fondu reste silencieux. */
const CROSSINGS: Partial<Record<Transition, Idea>> = {
  slideleft: SLIDE, slideright: SLIDE, slideup: SLIDE, slidedown: SLIDE,
  wipeleft: WIPE, wiperight: WIPE, wipeup: WIPE, wipedown: WIPE,
  smoothleft: SOFT, smoothright: SOFT, circleopen: SOFT, circleclose: SOFT,
  zoom: { name: "Zoom", options: ["glisse-rapide", "corde", "glisse-grave"], volume: 0.9 },
  black: { name: "Passage au noir", options: ["sub", "boum", "coup-sourd"], volume: 0.7 },
  white: { name: "Éclair blanc", options: ["photo", "boum", "glisse-aigu"], volume: 0.7 },
  custom: { name: "Transition", options: ["glisse-long", "glisse-doux", "glisse-grave"], volume: 0.8 },
};

const POPS = ["pop", "pop-grave", "tac", "goutte", "clic-doux"];
function arrival({ card, entrance, motionMs }: Layer): Idea | null {
  if (card?.figure === "check") return { name: "Coche", options: ["coche-verte", "coche", "succes"], volume: 0.7 };
  if (card?.figure === "cross") return { name: "Croix", options: ["erreur", "refus", "tampon"], volume: 0.7 };
  if (entrance === "write") {
    if (card?.figure === "text") return { name: "Texte tapé", options: ["frappe-rapide", "frappe", "machine", "crayon"], volume: 0.7, lengthMs: Math.max(200, motionMs) };
    return { name: "Dessin tracé", options: ["marqueur", "crayon"], volume: 0.6, lengthMs: Math.max(300, motionMs) };
  }
  if (["left", "right", "up", "down"].includes(entrance)) return { name: "Arrivée", options: ["glisse-rapide", "glisse-doux", "tissu"], volume: 0.6 };
  if (entrance === "zoom") return { name: "Zoom", options: ["glisse-rapide", "corde", "pop-grave"], volume: 0.7 };
  if (card || entrance === "pop" || entrance === "grow") return { name: "Apparition", options: entrance === "grow" ? ["pop-grave", ...POPS.filter((p) => p !== "pop-grave")] : POPS, volume: 0.7 };
  return null;
}

/** Ce qui arrive dans un éditeur de code. */
const STEPS: Record<CodeAction, Idea> = {
  write: { name: "Code tapé", options: ["frappe", "frappe-rapide", "machine"], volume: 0.7 },
  mark: { name: "Ligne surlignée", options: ["clic-doux", "tac", "marqueur"], volume: 0.5 },
  cut: { name: "Ligne retirée", options: ["tissu", "glisse-rapide", "tac"], volume: 0.5 },
  result: { name: "Résultat", options: ["pop", "succes", "coche"], volume: 0.7 },
};

/** Deux bruits si proches n'en font qu'un, confus. */
const CLOSE = 200;

export function suggestSounds(placed: Placed[], layers: Layer[], cues: Cue[], crossing: (placed: Placed) => number): Suggestion[] {
  const found: Suggestion[] = [];
  placed.forEach((p, i) => {
    const length = i > 0 ? crossing(p) : 0;
    const idea = CROSSINGS[p.scene.transition];
    if (length > 0 && idea) found.push({ id: p.scene.id, reason: `${idea.name} vers le plan ${p.number}`, atMs: p.start + length / 2, options: idea.options, volume: idea.volume, lengthMs: null });
  });
  for (const layer of layers) {
    for (const step of layer.card?.code?.steps ?? []) {
      const at = layer.startMs + step.atMs;
      const idea = STEPS[step.action];
      if (step.atMs < 0 || step.atMs >= layer.durationMs) continue;
      found.push({ id: `${layer.id}:${step.action}${step.atMs}`, reason: `${idea.name} : ${coverTitle(layer)}`, atMs: at, options: idea.options, volume: idea.volume, lengthMs: step.action === "write" ? Math.min(step.lengthMs, layer.durationMs - step.atMs) : null });
    }
    if (layer.card?.code) continue;
    const idea = arrival(layer);
    if (idea) found.push({ id: layer.id, reason: `${idea.name} : ${coverTitle(layer)}`, atMs: layer.startMs, options: idea.options, volume: idea.volume, lengthMs: idea.lengthMs ?? null });
  }
  const sounds = cues.filter((c) => c.track === "sfx");
  // Un bruitage déjà posé là suffit. Une longue ambiance, elle, n'empêche rien.
  const covered = (at: number) => sounds.some((c) => at > c.startMs - CLOSE && at < c.startMs + Math.min(c.durationMs, 1500) + CLOSE);
  return found
    .filter((s) => !covered(s.atMs))
    .sort((a, b) => a.atMs - b.atMs)
    .filter((s, i, all) => i === 0 || s.atMs - all[i - 1].atMs >= CLOSE);
}

/** Cale le plus fort du bruitage sur l'action. Au tout début, on entre dans le bruitage en cours. */
export function placeSound(suggestion: Suggestion, effect: SoundEffect): Pick<Cue, "startMs" | "inMs" | "durationMs" | "fadeOutMs"> {
  const { atMs, lengthMs } = suggestion;
  if (lengthMs !== null) return { startMs: Math.round(atMs), inMs: 0, durationMs: Math.min(Math.round(lengthMs), effect.durationMs), fadeOutMs: 60 };
  const start = Math.round(atMs - effect.peakMs);
  const inMs = Math.max(0, -start);
  return { startMs: Math.max(0, start), inMs, durationMs: effect.durationMs - inMs, fadeOutMs: 0 };
}
