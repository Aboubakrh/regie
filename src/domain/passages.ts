/** Monter en lisant : les mots placés dans le montage, ce qu'on peut retirer, et ce que chaque bloc devient. */
import { handOver, keepAfter, SMALLEST, type Clip } from "./clips";
import { laneVolume } from "./timeline";
import type { Asset, Lane, Marker, Patch } from "./types";

export interface Range {
  from: number;
  to: number;
}

/** Un mot dans le temps du montage. */
export interface Said {
  text: string;
  start: number;
  end: number;
  /** Le bloc où on l'entend. */
  clip: Clip;
}

const bare = (word: string) => word.toLowerCase().replace(/[^\p{L}\p{N}]/gu, "");

/** Les blocs où quelqu'un peut parler, avec leur fichier. */
export function spokenClips(clips: Clip[], assets: Asset[], lanes: Lane[]): { clip: Clip; asset: Asset }[] {
  const byId = new Map(assets.map((a) => [a.id, a]));
  return clips.flatMap((clip) => {
    const { record, type } = clip;
    if (type === "layer" || record.volume <= 0 || (type === "cue" && (record.track !== "voice" || laneVolume(lanes, "voice", record.lane) <= 0))) return [];
    const asset = record.assetId ? byId.get(record.assetId) : undefined;
    return asset?.hasAudio ? [{ clip, asset }] : [];
  });
}

export function saidIn(spoken: { clip: Clip; asset: Asset }[]): Said[] {
  return spoken
    .flatMap(({ clip, asset }) => {
      const from = clip.record.inMs;
      const at = (ms: number) => Math.round(Math.min(clip.end, Math.max(clip.start, clip.start + (ms - from) / clip.speed)));
      const to = from + (clip.end - clip.start) * clip.speed;
      return asset.words
        .filter((w) => (w.startMs + w.endMs) / 2 >= from && (w.startMs + w.endMs) / 2 < to)
        .map((w) => ({ text: w.text.trim(), start: at(w.startMs), end: at(w.endMs), clip }));
    })
    .sort((a, b) => a.start - b.start);
}

/** Au-delà, il se passe autre chose que la parole : une démonstration ne part pas avec un mot. */
const LONG_PAUSE = 1_500;

/** Le passage à retirer pour que ces mots disparaissent. La pause d'avant reste, celle d'après part avec eux. */
export function rangeOf(words: Said[], first: number, last: number): Range {
  const { end, clip } = words[last];
  const next = words[last + 1];
  if (next && next.start - end <= LONG_PAUSE) return { from: words[first].start, to: Math.max(end, next.start) };
  // Un reste de quelques images en fin de bloc ne sert à rien.
  return { from: words[first].start, to: clip.end - end < 300 ? clip.end : end };
}

const HESITATION = /^(e+u+h*|he+u+|hu+m+|h+m+|m+h*m+|euhm|u+h+|u+m+|e+r+m+)$/;
/** Des mots que le français double exprès. */
const DOUBLED = new Set(["nous", "vous", "très", "non", "oui", "si", "bien", "tout", "super", "plus", "vraiment", "ha", "ah", "bon", "allez", "petit", "jamais"]);
const LONGEST_REPEAT = 12;
export const SILENCE_MS = 800;
const BREATH = 250;

export type Flaw = "hesitation" | "repeat" | "silence";
export interface Spotted extends Range {
  kind: Flaw;
  /** Premier et dernier mot concernés. Vide pour un silence : `first` est alors le mot d'après. */
  first: number;
  last: number;
  text: string;
}

/** Hésitations, phrases redites et longs silences. */
export function spotFlaws(words: Said[]): Spotted[] {
  const plain = words.map((w) => bare(w.text));
  const found: Spotted[] = [];
  const add = (kind: Flaw, first: number, last: number) =>
    found.push({ kind, first, last, text: words.slice(first, last + 1).map((w) => w.text).join(" "), ...rangeOf(words, first, last) });

  plain.forEach((word, i) => HESITATION.test(word) && add("hesitation", i, i));

  // On compare sans les hésitations : « je, euh, je voulais ».
  const kept = plain.flatMap((word, i) => (word === "" || HESITATION.test(word) ? [] : [i]));
  for (let i = 0; i < kept.length; i++) {
    for (let n = Math.min(LONGEST_REPEAT, Math.floor((kept.length - i) / 2)); n > 0; n--) {
      const same = kept.slice(i, i + n).every((at, k) => plain[at] === plain[kept[i + n + k]]);
      if (!same || (n === 1 && (DOUBLED.has(plain[kept[i]]) || /\d/.test(plain[kept[i]])))) continue;
      // La dernière prise est presque toujours la bonne.
      add("repeat", kept[i], kept[i + n] - 1);
      i += n - 1;
      break;
    }
  }

  words.forEach((word, i) => {
    const before = words[i - 1];
    // Entre deux blocs, l'image change : ce silence peut être voulu.
    if (before && before.clip.id === word.clip.id && word.start - before.end >= SILENCE_MS)
      found.push({ kind: "silence", first: i, last: i - 1, text: "", from: before.end + BREATH, to: word.start - BREATH });
  });
  return found.sort((a, b) => a.from - b.from);
}

/** Phrases, pour la lecture : à une fin de phrase, une vraie pause ou un changement de fichier. */
export function paragraphs(words: Said[]): Range[] {
  const parts: Range[] = [];
  let from = 0;
  words.forEach((word, i) => {
    const next = words[i + 1];
    const long = i - from >= 45;
    if (!next || next.clip.record.assetId !== word.clip.record.assetId || (/[.!?…]["»”)]?$/.test(word.text) && (next.start - word.end >= 350 || long || i - from >= 12))) {
      parts.push({ from, to: i });
      from = i + 1;
    }
  });
  return parts;
}

/** Passages dans l'ordre, sans chevauchement, calés sur les bords des plans : jamais de plan plus court que le minimum. */
export function settleRanges(ranges: Range[], clips: Clip[]): Range[] {
  const edges = clips.filter((c) => c.type === "scene").flatMap((c) => [c.start, c.end]);
  const merged: Range[] = [];
  for (const range of [...ranges].sort((a, b) => a.from - b.from)) {
    const from = edges.find((e) => range.from - e > 0 && range.from - e < SMALLEST) ?? range.from;
    const to = edges.find((e) => e - range.to > 0 && e - range.to < SMALLEST) ?? range.to;
    if (to <= from) continue;
    const last = merged.at(-1);
    if (last && from - last.to < SMALLEST) last.to = Math.max(last.to, Math.round(to));
    else merged.push({ from: Math.round(from), to: Math.round(to) });
  }
  return merged;
}

/** Où tombe cet instant une fois les passages retirés. */
export const settledAt = (time: number, ranges: Range[]) => time - ranges.reduce((sum, r) => sum + Math.max(0, Math.min(time, r.to) - r.from), 0);

export interface Edit {
  clip: Clip;
  /** Ce qui reste du bloc. Le premier morceau garde son identité. Aucun : le bloc part. */
  pieces: { at: number; patch: Patch<"scene"> & Patch<"cue"> & Patch<"layer"> }[];
}

/** Ce que devient chaque bloc touché quand on retire ces passages du montage entier. */
export function removeRanges(clips: Clip[], ranges: Range[]): Edit[] {
  const moved = (time: number) => settledAt(time, ranges);
  return clips.flatMap((clip): Edit[] => {
    const start = moved(clip.start);
    const length = moved(clip.end) - start;
    const crossed = ranges.filter((r) => r.from < clip.end && r.to > clip.start);
    const starts = clip.type === "scene" ? {} : { startMs: start };
    if (crossed.length === 0) return clip.type !== "scene" && start !== clip.start ? [{ clip, pieces: [{ at: clip.start, patch: starts }] }] : [];
    if (length <= 0) return [{ clip, pieces: [] }];

    // La musique continue sans saut, un bruitage finit de sonner, une image fixe dure moins longtemps.
    const effect = clip.type === "cue" && clip.record.track === "sfx";
    if (effect && crossed.some((r) => r.from <= clip.start)) return [{ clip, pieces: [] }];
    if (effect && !clip.record.repeat) return [{ clip, pieces: [{ at: clip.start, patch: starts }] }];
    if (clip.type === "cue" && clip.record.track === "music") return [{ clip, pieces: [{ at: clip.start, patch: { ...starts, durationMs: length } }] }];
    if (clip.still) {
      const at = <T extends { atMs: number }>(all: T[]) => all.map((p) => ({ ...p, atMs: Math.round(p.atMs < 0 ? p.atMs : moved(clip.start + p.atMs) - start) }));
      const card = clip.type === "layer" ? clip.record.card : null;
      const inside =
        clip.type === "scene"
          ? clip.record.framing.length > 1 ? { framing: at(clip.record.framing) } : {}
          : clip.type === "layer"
            ? { ...(clip.record.moves.length > 1 ? { moves: at(clip.record.moves) } : {}), ...(card?.code ? { card: { ...card, code: { ...card.code, steps: at(card.code.steps) } } } : {}) }
            : {};
      return [{ clip, pieces: [{ at: clip.start, patch: { ...starts, durationMs: length, ...inside } }] }];
    }

    const parts: Range[] = [];
    let from = clip.start;
    for (const r of crossed) {
      if (r.from > from) parts.push({ from, to: r.from });
      from = Math.max(from, r.to);
    }
    if (from < clip.end) parts.push({ from, to: clip.end });
    const pieces = parts
      .filter((p) => clip.type === "scene" || p.to - p.from >= 30)
      .map((part, i, all) => {
        const joins = { before: i > 0, after: i < all.length - 1 };
        const soft =
          clip.type === "scene"
            ? joins.before ? { narration: "", transition: "none" as const } : {}
            : clip.type === "cue"
              ? { ...(joins.before ? { fadeInMs: 0 } : {}), ...(joins.after ? { fadeOutMs: 0 } : {}) }
              : { ...(joins.before ? { entrance: "none" as const } : {}), ...(joins.after ? { exit: "none" as const } : {}) };
        const kept = part.from > clip.start ? keepAfter(clip, part.from) : {};
        return { at: part.from, patch: { ...kept, ...soft, ...(clip.type === "scene" ? {} : { startMs: moved(part.from) }), durationMs: part.to - part.from } };
      });
    return [{ clip, pieces }];
  });
}

/** `made` : l'identité de chaque morceau, dans l'ordre des morceaux de chaque bloc. */
export function moveMarkers(markers: Marker[], edits: Edit[], made: Map<string, string[]>, ranges: Range[]): Marker[] {
  const free = markers.flatMap((m) => {
    if (m.on) return [m];
    const end = m.startMs + m.durationMs;
    if (ranges.some((r) => m.startMs >= r.from && end <= r.to)) return [];
    const startMs = settledAt(m.startMs, ranges);
    return [{ ...m, startMs, durationMs: settledAt(end, ranges) - startMs }];
  });
  return edits.reduce((all, { clip, pieces }) => {
    if (clip.still) return all.map((m) => (m.on === clip.id ? { ...m, startMs: Math.round(settledAt(clip.start + m.startMs, ranges) - settledAt(clip.start, ranges)) } : m));
    const ids = made.get(clip.id) ?? [];
    // Du dernier morceau au premier : chacun prend les repères qui le suivent.
    return pieces.reduceRight((list, piece, i) => (i > 0 ? handOver(list, clip, piece.at, ids[i]) : list), all);
  }, free);
}
