/** Même règle que `domain/mix.rs` : ce qu'on entend ici est ce qui sera assemblé. */
import type { Cue, Span } from "./types";

const ATTACK = 200;
const RELEASE = 600;
const limit = (x: number) => Math.min(1, Math.max(0, x));
const ramp = (elapsed: number, length: number) => (length === 0 ? 1 : limit(elapsed / length));

/** Volume d'un son à cet instant du montage. */
export function gainAt(cue: Cue, time: number, voice: Span[]): number {
  const elapsed = time - cue.startMs;
  const fades = ramp(elapsed, cue.fadeInMs) * ramp(cue.durationMs - elapsed, cue.fadeOutMs);
  const duck = cue.track === "voice" ? 0 : cue.duck;
  if (duck === 0) return cue.volume * fades;
  const presence = voice.reduce((most, [start, end]) => Math.max(most, limit(Math.min((time - start + ATTACK) / ATTACK, (end + RELEASE - time) / RELEASE))), 0);
  return cue.volume * fades * (1 - duck * presence);
}

/** Endroit du fichier à lire, ou `null` hors du passage. */
export function positionIn(cue: Cue, fileMs: number, time: number): number | null {
  const at = time - cue.startMs;
  if (at < 0 || at >= cue.durationMs) return null;
  return cue.inMs + (cue.repeat ? at % Math.max(100, fileMs - cue.inMs) : at);
}
