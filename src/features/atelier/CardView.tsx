import { useEffect, useLayoutEffect, useRef, useState } from "react";
import { cardSvg, fontFamily } from "../../domain/card";
import { arrivalOf, motionOf } from "../../domain/picture";
import type { Layer } from "../../domain/types";
import { useBoxSize } from "./Picture";
import type { Playback } from "./playback";

/** Texte ou dessin d'un calque, redessiné seulement quand il change. */
export function CardView({ layer, playback }: { layer: Layer; playback: Playback }) {
  const ref = useRef<HTMLDivElement>(null);
  const size = useBoxSize(ref);
  const card = layer.card!;
  const face = fontFamily[card.font];
  const [ready, setReady] = useState(false);
  useEffect(() => {
    void document.fonts.load(`100px "${face}"`, "Aé0").finally(() => setReady(true));
  }, [face]);
  useLayoutEffect(() => {
    if (size.w === 0) return;
    const unit = Math.min(size.w / layer.w, size.h / layer.h);
    let former = -1;
    const apply = () => {
      const { shown } = motionOf(layer, Math.min(playback.time, layer.startMs + layer.durationMs - 1));
      if (shown === former || !ref.current) return;
      former = shown;
      // Le texte est échappé et les couleurs vérifiées par `cardSvg`.
      ref.current.innerHTML = cardSvg(card, size, unit, arrivalOf(layer), shown);
    };
    apply();
    return playback.subscribe(apply);
  }, [layer, card, size, playback, ready]);
  return <div ref={ref} className="card-view" />;
}
