/** Mêmes règles que `studio/words.rs` et `Caption::words` : l'aperçu montre ce qui sera exporté. */
import { laneVolume, type Placed } from "./timeline";
import type { Asset, Caption, Cue, Lane } from "./types";

/** Sous-titres dans le temps du montage : ils suivent les coupes et les déplacements. */
export function placeCaptions(placed: Placed[], cues: Cue[], assets: Asset[], lanes: Lane[]): Caption[] {
  const heard = [
    ...cues
      .filter((c) => c.track === "voice" && c.volume * laneVolume(lanes, c.track, c.lane) > 0)
      .map((c) => ({ asset: assets.find((a) => a.id === c.assetId), start: c.startMs, from: c.inMs, length: c.durationMs, speed: 1 })),
    ...placed.filter((p) => p.scene.volume > 0).map((p) => ({ asset: p.asset, start: p.start, from: p.scene.inMs, length: Math.floor(p.scene.durationMs * p.scene.speed), speed: p.scene.speed })),
  ];
  const all = heard
    .flatMap(({ asset, start, from, length, speed }) =>
      (asset?.captions ?? [])
        .filter((c) => c.endMs > from && c.startMs < from + length)
        .map((c) => ({ startMs: Math.round((Math.max(c.startMs, from) - from) / speed) + start, endMs: Math.round((Math.min(c.endMs, from + length) - from) / speed) + start, text: between(c, from, from + length, asset!.words) }))
        .filter((c) => c.text.trim()),
    )
    .sort((a, b) => a.startMs - b.startMs);
  let end = 0;
  return all.flatMap((c) => {
    const line = { ...c, startMs: Math.max(c.startMs, end) };
    end = Math.max(end, c.endMs);
    return line.startMs < line.endMs ? [line] : [];
  });
}

/** Ce qui est dit d'une ligne entre deux instants : une coupe emporte les mots avec elle. Même règle que `Caption::between`. */
function between(line: Caption, from: number, to: number, heard: Caption[]): string {
  if (from <= line.startMs && line.endMs <= to) return line.text;
  const middle = (w: Caption) => Math.floor((w.startMs + w.endMs) / 2);
  const words = wordsOf(line);
  const exact = heard.map(middle).filter((m) => m >= line.startMs && m < line.endMs);
  const at = exact.length === words.length ? exact : words.map(middle);
  return words.filter((_, i) => at[i] >= from && at[i] < to).map((w) => w.text).join(" ");
}

/** Moment de chaque mot, estimé d'après sa longueur. */
export function wordsOf(caption: Caption): Caption[] {
  const words = caption.text.split(/[ \n]+/).filter(Boolean);
  const weight = (word: string) => [...word].length + 1;
  const total = words.reduce((sum, w) => sum + weight(w), 0);
  const at = (said: number) => caption.startMs + Math.floor(((caption.endMs - caption.startMs) * said) / total);
  let said = 0;
  return words.map((text) => {
    const startMs = at(said);
    said += weight(text);
    return { text, startMs, endMs: at(said) };
  });
}

/** Une ligne vidée disparaît. */
export const withText = (captions: Caption[], index: number, text: string): Caption[] =>
  text.trim() ? captions.map((c, i) => (i === index ? { ...c, text: text.trim() } : c)) : captions.filter((_, i) => i !== index);
