import { useRef, useState, type PointerEvent } from "react";
import { poseAt } from "../../domain/picture";
import type { Layer, Patch } from "../../domain/types";
import { useBoxSize } from "./Picture";
import { usePlaybackValue, type Playback } from "./playback";

interface Props {
  layer: Layer;
  playback: Playback;
  onDraft: (change: Patch<"layer"> | null) => void;
  onSave: (change: Patch<"layer">) => void;
}

/** Le centre s'aimante au milieu de l'écran. */
const MAGNET = 0.015;
const snap = (v: number) => (Math.abs(v - 0.5) < MAGNET ? 0.5 : v);

const limit = (v: number) => Math.min(2, Math.max(0.02, v));

/** Cadre du calque choisi : on le tire pour le déplacer, par son coin pour l'agrandir. */
export function LayerHandles({ layer: base, playback, onDraft, onSave }: Props) {
  const ref = useRef<HTMLDivElement>(null);
  const size = useBoxSize(ref);
  const [origin, setOrigin] = useState<{ x: number; y: number; layer: Layer; corner: boolean } | null>(null);
  const time = usePlaybackValue(playback, (p) => (p.playing ? 0 : p.time));
  const layer = { ...base, ...poseAt(base, time) };
  const visible = usePlaybackValue(playback, (p) => !p.playing && p.time >= layer.startMs && p.time < layer.startMs + layer.durationMs);
  const changed = (e: PointerEvent): Patch<"layer"> => {
    const { layer: from, corner, x, y } = origin!;
    const [dx, dy] = [(e.clientX - x) / size.w, (e.clientY - y) / size.h];
    if (!corner) return { x: snap(from.x + dx), y: snap(from.y + dy) };
    // Le centre reste en place : les deux côtés bougent ensemble.
    if (from.moves.length === 0 && from.card && !["text", "icon", "code"].includes(from.card.figure)) return { w: limit(from.w + 2 * dx), h: limit(from.h + 2 * dy) };
    const grow = Math.max((from.w / 2 + dx) / (from.w / 2), (from.h / 2 + dy) / (from.h / 2));
    const w = Math.min(4, Math.max(0.05, from.w * grow));
    const card = from.card && { ...from.card, size: (from.card.size * w) / from.w };
    return { w, h: (from.h * w) / from.w, ...(card && { card }) };
  };
  const start = (corner: boolean) => (e: PointerEvent<HTMLElement>) => {
    if (e.button !== 0) return;
    e.stopPropagation();
    e.currentTarget.setPointerCapture(e.pointerId);
    setOrigin({ x: e.clientX, y: e.clientY, layer, corner });
  };
  const handlers = (corner: boolean) => ({
    onMouseDown: (e: React.MouseEvent) => e.preventDefault(),
    onPointerDown: start(corner),
    onPointerMove: (e: PointerEvent) => origin?.corner === corner && onDraft(changed(e)),
    onPointerUp: (e: PointerEvent) => {
      if (origin?.corner !== corner) return;
      setOrigin(null);
      if (e.clientX !== origin.x || e.clientY !== origin.y) onSave(changed(e));
      else onDraft(null);
    },
    onPointerCancel: () => {
      setOrigin(null);
      onDraft(null);
    },
  });
  const percent = (v: number) => `${v * 100}%`;
  return (
    <div ref={ref} className="handles">
      {visible && (
        <div className="handles-box" style={{ left: percent(layer.x - layer.w / 2), top: percent(layer.y - layer.h / 2), width: percent(layer.w), height: percent(layer.h), transform: `rotate(${layer.rotation}deg)` }} onDoubleClick={() => document.querySelector<HTMLTextAreaElement>(".card-text textarea, .code-text textarea")?.focus()} {...handlers(false)}>
          <span {...handlers(true)} />
        </div>
      )}
    </div>
  );
}
