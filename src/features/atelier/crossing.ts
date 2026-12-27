import { STEPS, dress, tileAt, transitionAt } from "../../domain/transitions";
import type { Placed } from "../../domain/timeline";
import type { Blend, NativeTransition } from "../../domain/types";

/** Une transition prête à dessiner : une formule, ou les images d'un modèle importé. */
export type CrossingLook = { native: NativeTransition } | { strip: string; blend: Blend };

/** Les couches superposées, de la plus basse à la plus haute. */
export interface Layers {
  behind: HTMLElement | null;
  from: HTMLElement | null;
  to: HTMLElement | null;
  over: HTMLElement | null;
}

/** Durée réelle : jamais plus longue que son plan, comme `Montage::crossings`. */
export function crossingMs({ scene }: Placed): number {
  if (scene.transition === "none" || (scene.transition === "custom" && !scene.transitionAsset)) return 0;
  return Math.min(scene.durationMs, Math.max(100, scene.transitionMs));
}

/** `done` va de 0 à 1. Sans modèle, il reste une coupe franche. */
export function draw({ behind, from, to, over }: Layers, look: CrossingLook | null, done: number) {
  if (over) over.style.visibility = "hidden";
  if (behind) behind.style.background = "";
  if (from) dress(from, {});
  if (!to) return;
  if (!look) return dress(to, {});
  if ("native" in look) {
    const step = transitionAt(look.native, done);
    if (behind) behind.style.background = step.behind ?? "";
    if (from) dress(from, step.from);
    return dress(to, step.to);
  }
  const tile = `url("${look.strip}") ${tileAt(done)} / 600% ${(STEPS / 6) * 100}% no-repeat`;
  if (look.blend === "mask" || look.blend === "reverse") return dress(to, { mask: tile });
  dress(to, { opacity: done < 0.5 ? 0 : 1 });
  if (over) {
    over.style.visibility = "visible";
    over.style.background = tile;
    over.style.mixBlendMode = look.blend === "black" ? "screen" : "normal";
  }
}
