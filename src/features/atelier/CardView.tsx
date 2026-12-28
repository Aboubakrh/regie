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
  const face = fontFamily[card.figure === "code" ? "code" : card.font];
  const [ready, setReady] = useState(false);
  useEffect(() => {
    void document.fonts.load(`100px "${face}"`, "Aé0").finally(() => setReady(true));
  }, [face]);
  useLayoutEffect(() => {
    if (size.w === 0) return;
    const unit = Math.min(size.w / layer.w, size.h / layer.h);
    let former = "";
    const apply = () => {
      const time = Math.min(playback.time, layer.startMs + layer.durationMs - 1);
      const { shown } = motionOf(layer, time);
      // Seul un éditeur de code change encore après son arrivée.
      const at = card.code ? time - layer.startMs : 0;
      const key = `${shown} ${at}`;
      if (key === former || !ref.current) return;
      former = key;
      // Le texte est échappé et les couleurs vérifiées par `cardSvg`.
      ref.current.innerHTML = cardSvg(card, size, unit, arrivalOf(layer), shown, at);
    };
    apply();
    return playback.subscribe(apply);
  }, [layer, card, size, playback, ready]);
  return <div ref={ref} className="card-view" />;
}
