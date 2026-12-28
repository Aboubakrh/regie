import { placeScenes, type Placed } from "./timeline";
import { shiftSteps } from "./code";
import { shiftFraming } from "./picture";
import type { Asset, Cue, Layer, Marker, Patch, Scene } from "./types";

/** Un morceau du montage, quelle que soit sa piste. */
export type Clip = {
  id: string;
  /** Sa piste : « plans », « cover:0 » ou « voice:0 ». */
  place: string;
  start: number;
  end: number;
  /** L'image fixe et ce qui se répète n'avancent pas dans leur fichier. */
  still: boolean;
  speed: number;
} & ({ type: "scene"; record: Scene } | { type: "cue"; record: Cue } | { type: "layer"; record: Layer });

export const coverPlace = (lane: number) => `cover:${lane}`;
export const soundPlace = (track: string, lane: number) => `${track}:${lane}`;

/** Le plus petit morceau qu'une coupe laisse. */
export const SMALLEST = 100;

export function clipsOf(placed: Placed[], cues: Cue[], layers: Layer[], assets: Asset[]): Clip[] {
  const films = new Set(assets.filter((a) => a.category === "video").map((a) => a.id));
  return [
    ...placed.map((p): Clip => ({ type: "scene", id: p.scene.id, place: "plans", start: p.start, end: p.end, still: p.asset?.category !== "video", speed: p.scene.speed, record: p.scene })),
    ...cues.map((c): Clip => ({ type: "cue", id: c.id, place: soundPlace(c.track, c.lane), start: c.startMs, end: c.startMs + c.durationMs, still: c.repeat, speed: 1, record: c })),
    ...layers.map((l): Clip => ({ type: "layer", id: l.id, place: coverPlace(l.lane), start: l.startMs, end: l.startMs + l.durationMs, still: l.repeat || !films.has(l.assetId), speed: 1, record: l })),
  ];
}

export const clipsIn = (contentId: string, scenes: Scene[], cues: Cue[], layers: Layer[], assets: Asset[]) => {
  const mine = <T extends { contentId: string }>(all: T[]) => all.filter((r) => r.contentId === contentId);
  return clipsOf(placeScenes(contentId, scenes, assets), mine(cues), mine(layers), assets);
};

export const cuttable = (clip: Clip, time: number) => time - clip.start >= SMALLEST && clip.end - time >= SMALLEST;

/** Quand le début d'un calque est coupé, ce qui s'y passe garde son moment dans la vidéo. */
export const shiftLayer = ({ card, moves }: Pick<Layer, "card" | "moves">, by: number): Patch<"layer"> => ({
  ...(moves.length > 0 ? { moves: shiftFraming(moves, by) } : {}),
  ...(card?.code && by !== 0 ? { card: { ...card, code: shiftSteps(card.code, by) } } : {}),
});

/** Le bord gauche a été tiré : la fin n'a pas bougé, le début si. */
export const trimmedLayer = (layer: Layer, change: Patch<"layer">): Patch<"layer"> => {
  const { startMs, durationMs } = change;
  if (startMs === undefined || durationMs === undefined || Math.abs(startMs + durationMs - layer.startMs - layer.durationMs) > 2) return change;
  return { ...change, ...shiftLayer(layer, startMs - layer.startMs) };
};

/** Ce que devient un bloc quand on n'en garde que ce qui suit cet instant. */
export function keepAfter(clip: Clip, time: number): Patch<"scene"> & Patch<"cue"> & Patch<"layer"> {
  const by = Math.round(time - clip.start);
  const inMs = clip.still ? clip.record.inMs : Math.round(clip.record.inMs + by * clip.speed);
  const durationMs = clip.record.durationMs - by;
  return clip.type === "scene" ? { inMs, durationMs, framing: shiftFraming(clip.record.framing, by) } : { startMs: clip.record.startMs + by, inMs, durationMs, ...(clip.type === "layer" ? shiftLayer(clip.record, by) : {}) };
}

/** Un repère à sa place dans le montage. `on` est vide quand il n'est posé sur aucun bloc. */
export type PlacedMarker = Marker;

/** Où commence le fichier d'un bloc, pour les repères posés dessus. */
const origin = (clip: Clip) => (clip.still ? 0 : clip.record.inMs);
const pace = (clip: Clip) => (clip.still ? 1 : clip.speed);

/** Un repère posé sur un bloc le suit partout. Caché si le passage est coupé ou le bloc supprimé. */
export function placeMarkers(markers: Marker[], clips: Clip[]): PlacedMarker[] {
  return markers.flatMap((marker) => {
    if (!marker.on) return [marker];
    const clip = clips.find((c) => c.id === marker.on);
    if (!clip) return [];
    const from = clip.start + (marker.startMs - origin(clip)) / pace(clip);
    const to = from + marker.durationMs / pace(clip);
    if (from >= clip.end || to < clip.start) return [];
    const startMs = Math.round(Math.max(from, clip.start));
    return [{ ...marker, startMs, durationMs: Math.max(0, Math.round(Math.min(to, clip.end) - startMs)) }];
  });
}

/** L'inverse de `placeMarkers` : du montage vers le bloc. */
export function pinMarker(marker: PlacedMarker, clip: Clip | undefined): Marker {
  if (!clip) return { ...marker, on: "" };
  const start = Math.min(clip.end - 1, Math.max(clip.start, marker.startMs));
  const durationMs = Math.min(marker.durationMs, clip.end - start);
  return { ...marker, on: clip.id, startMs: Math.round(origin(clip) + (start - clip.start) * pace(clip)), durationMs: Math.round(durationMs * pace(clip)) };
}

/** Après une coupe, les repères de droite passent sur le nouveau morceau. */
export function handOver(markers: Marker[], clip: Clip, time: number, next: string): Marker[] {
  const at = time - clip.start;
  const limit = origin(clip) + at * pace(clip);
  return markers.map((m) => (m.on === clip.id && m.startMs >= limit ? { ...m, on: next, startMs: clip.still ? Math.round(m.startMs - at) : m.startMs } : m));
}
