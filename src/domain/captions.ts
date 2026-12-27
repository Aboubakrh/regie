/** Même règle que `studio/words.rs` : les sous-titres suivent les coupes et les déplacements. */
import type { Placed } from "./timeline";
import type { Asset, Caption, Cue } from "./types";

export function captionAt(placed: Placed[], cues: Cue[], assets: Asset[], time: number): string {
  const said = (asset: Asset | undefined | null, at: number) =>
    asset?.captions.find((c) => c.startMs <= at && at < c.endMs)?.text.trim() || "";
  for (const cue of cues) {
    const at = time - cue.startMs;
    if (cue.track !== "voice" || cue.volume === 0 || at < 0 || at >= cue.durationMs) continue;
    const text = said(assets.find((a) => a.id === cue.assetId), at + cue.inMs);
    if (text) return text;
  }
  const scene = placed.find((p) => p.start <= time && time < p.end);
  return scene && scene.scene.volume > 0 ? said(scene.asset, time - scene.start + scene.scene.inMs) : "";
}

/** Une ligne vidée disparaît. */
export const withText = (captions: Caption[], index: number, text: string): Caption[] =>
  text.trim() ? captions.map((c, i) => (i === index ? { ...c, text: text.trim() } : c)) : captions.filter((_, i) => i !== index);
