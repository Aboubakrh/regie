import type { Asset, Bus, Content, Cue, Lane, Layer, Scene, Track } from "./types";

export interface Placed {
  scene: Scene;
  number: number;
  start: number;
  end: number;
  asset: Asset | undefined;
}

/** Place les plans bout à bout, dans l'ordre du montage. */
export function placeScenes(contentId: string, scenes: Scene[], assets: Asset[]): Placed[] {
  const byId = new Map(assets.map((a) => [a.id, a]));
  let start = 0;
  return scenes
    .filter((s) => s.contentId === contentId)
    .sort((a, b) => a.position - b.position || a.id.localeCompare(b.id))
    .map((scene, i) => {
      const placed = { scene, number: i + 1, start, end: start + scene.durationMs, asset: scene.assetId ? byId.get(scene.assetId) : undefined };
      start = placed.end;
      return placed;
    });
}

/** Position qui glisse un plan juste avant l'indice `before`. */
export function positionBefore(placed: Placed[], before: number): number {
  const left = placed[before - 1]?.scene.position;
  const right = placed[before]?.scene.position;
  if (left === undefined) return right === undefined ? 1 : right - 1;
  return right === undefined ? left + 1 : (left + right) / 2;
}

export const isPicture = (asset: Asset | undefined) => asset?.category === "video" || asset?.category === "image";

/** Comme dans l'export : la vidéo attend la fin de la voix. */
export function totalDuration(placed: Placed[], cues: Cue[]): number {
  const voice = cues.filter((c) => c.track === "voice").map((c) => c.startMs + c.durationMs);
  return Math.max(placed.at(-1)?.end ?? 0, ...voice);
}

export function guessTrack(name: string, cues: Cue[]): Track {
  const lower = name.toLowerCase();
  if (/voix|voice|narration|elevenlabs|dictée|vocal|ptt/.test(lower)) return "voice";
  if (/musi|music|beat|instru|loop|techno|house|lo-?fi|trap/.test(lower)) return "music";
  if (/sfx|bruit|son|effet|clic|whoosh/.test(lower)) return "sfx";
  return cues.some((c) => c.track === "voice") ? "sfx" : "voice";
}

/** Mêmes valeurs que `console::flat`. */
export const FLAT = [100, 400, 2500, 9000].map((freq) => ({ freq, gain: 0 }));
export const plainLane = (track: Bus, index: number): Lane => ({ track, index, volume: 1, muted: false, pan: 0, eq: FLAT, lowCut: 0, compression: 0 });
export const laneOf = (lanes: Lane[], track: Bus, index: number): Lane => lanes.find((l) => l.track === track && l.index === index) ?? plainLane(track, index);

export const TRACKS: Track[] = ["voice", "music", "sfx"];

/** Les pistes de l'atelier : au moins une par genre, puis celles qui sont ajoutées ou occupées. */
export type SoundLane = Lane & { track: Track };
export function lanesOf(lanes: Lane[], cues: Cue[]): SoundLane[] {
  return TRACKS.flatMap((track) => {
    const known = lanes.filter((l) => l.track === track);
    const used = cues.filter((c) => c.track === track).map((c) => c.lane + 1);
    const count = Math.max(1, ...used, ...known.map((l) => l.index + 1));
    return Array.from({ length: count }, (_, index) => ({ ...laneOf(known, track, index), track }));
  });
}

/** Même règle que `Content::lane_volume`. */
export function laneVolume(lanes: Lane[], track: Bus, index: number): number {
  const lane = lanes.find((l) => l.track === track && l.index === index);
  return lane ? (lane.muted ? 0 : lane.volume) : 1;
}

/** Première piste libre à cet endroit, pour ne jamais cacher un son sous un autre. */
export function freeLane(cues: Cue[], track: Track, start: number, end: number): number {
  const busy = cues.filter((c) => c.track === track && c.startMs < end && start < c.startMs + c.durationMs).map((c) => c.lane);
  let lane = 0;
  while (busy.includes(lane)) lane++;
  return lane;
}

/** Première rangée de calques libre à cet endroit. */
export function freeLayerLane(layers: Layer[], start: number, end: number): number {
  const busy = layers.filter((l) => l.startMs < end && start < l.startMs + l.durationMs).map((l) => l.lane);
  let lane = 0;
  while (busy.includes(lane)) lane++;
  return lane;
}

export interface Production {
  content: Content;
  placed: Placed[];
  cues: Cue[];
  total: number;
  /** Durée dont l'image existe déjà. */
  covered: number;
  missing: number;
  hasVoice: boolean;
  lastRender: Asset | undefined;
}

export function productionOf(content: Content, scenes: Scene[], allCues: Cue[], assets: Asset[]): Production {
  const placed = placeScenes(content.id, scenes, assets);
  const cues = allCues.filter((c) => c.contentId === content.id);
  const filled = placed.filter((p) => isPicture(p.asset));
  return {
    content,
    placed,
    cues,
    total: totalDuration(placed, cues),
    covered: filled.reduce((sum, p) => sum + p.scene.durationMs, 0),
    missing: placed.length - filled.length,
    hasVoice: cues.some((c) => c.track === "voice"),
    lastRender: assets.filter((a) => a.contentId === content.id && a.origin === "render" && a.category === "video").sort((a, b) => a.id.localeCompare(b.id)).at(-1),
  };
}

/** Ce qu'il reste à faire, en une phrase. */
export function nextStep({ placed, missing, hasVoice, lastRender }: Production): string {
  if (placed.length === 0) return "À découper en plans";
  const plans = missing > 0 && (missing === 1 ? "1 plan" : `${missing} plans`);
  const needs = [plans, !hasVoice && "la voix"].filter(Boolean).join(" et ");
  if (needs) return `Il manque ${needs}`;
  return lastRender && !lastRender.title.includes("brouillon") ? "Vidéo exportée" : "Prêt à exporter";
}

export function clock(ms: number): string {
  const seconds = Math.floor(ms / 1000);
  return `${Math.floor(seconds / 60)}:${String(seconds % 60).padStart(2, "0")}`;
}

export function fileSize(bytes: number): string {
  const [value, unit] = bytes >= 1e9 ? [bytes / 1e9, "Go"] : bytes >= 1e6 ? [bytes / 1e6, "Mo"] : [bytes / 1e3, "Ko"];
  return `${value.toLocaleString("fr-FR", { maximumFractionDigits: value < 10 ? 1 : 0 })} ${unit}`;
}
