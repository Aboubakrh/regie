import { AlignLeft, AppWindow, Circle, Clock, CrosshairSimple, PaintBrush, Path, Square, SquaresFour, Trash, X } from "@phosphor-icons/react";
import { useState } from "react";
import { arrange, arrangementLabel, poseAt, type Arrangement, type Pose, type Size } from "../../domain/picture";
import { entranceLabel, idleLabel, keyLabel, modeLabel, shapeLabel } from "../../domain/labels";
import { coverTitle } from "../../domain/timeline";
import type { Asset, Entrance, Layer, Patch, Shape } from "../../domain/types";
import type { Placed } from "../../domain/timeline";
import { Button, Hint, IconButton, RangeField, SecondsField, Select, Tabs, VolumeField } from "../../ui/controls";
import { CardSettings } from "./CardSettings";
import { pace } from "./figures";
import { MovesSettings } from "./MovesSettings";
import { usePlaybackValue, type Playback } from "./playback";

type Part = "look" | "motion" | "time";
const PARTS: Record<Part, string> = { look: "Apparence", motion: "Mouvement", time: "Durée et son" };
/** Reste sur la même page de réglages d'un élément à l'autre. */
let lastPart: Part = "look";

interface Props {
  layer: Layer;
  asset: Asset | undefined;
  frame: Size;
  total: number;
  playback: Playback;
  placed: Placed[];
  onDraft: (change: Patch<"layer"> | null) => void;
  onSave: (change: Patch<"layer">) => void;
  /** Place, taille, angle ou opacité, au curseur de lecture si l’élément est animé. */
  onPose: (change: Partial<Pose>, done: boolean) => void;
  /** Place le calque et les plans qu'il recouvre. */
  onArrange: (kind: Arrangement) => void;
  onLook: () => void;
  onDelete: () => void;
  onClose: () => void;
}

const percent = (v: number) => `${Math.round(v * 100)} %`;

const only = (labels: Record<Entrance, string>, kept: (key: Entrance) => boolean) =>
  Object.fromEntries(Object.entries(labels).filter(([key]) => kept(key as Entrance))) as Record<Entrance, string>;

export function LayerSettings({ layer, asset, frame, total, playback, placed, onDraft, onSave: set, onPose, onArrange, onLook, onDelete, onClose }: Props) {
  const { card } = layer;
  const [part, setPart] = useState<Part>(lastPart);
  const show = (next: Part) => {
    lastPart = next;
    setPart(next);
  };
  const time = usePlaybackValue(playback, (p) => (layer.moves.length > 0 ? Math.round(p.time / 40) * 40 : 0));
  const pose = poseAt(layer, time);
  const name = coverTitle(layer);
  const film = asset?.category === "video";
  const longest = film && !layer.repeat ? Math.max(300, asset.durationMs - layer.inMs) : undefined;
  /** Le plan que ce calque recouvre le plus. */
  const shared = (p: Placed) => Math.min(p.end, layer.startMs + layer.durationMs) - Math.max(p.start, layer.startMs);
  const under = placed.reduce<Placed | undefined>((best, p) => (shared(p) > (best ? shared(best) : 0) ? p : best), undefined);
  /** Garde les proportions du calque. */
  const sized = (w: number) => ({ w, h: (layer.h * w) / layer.w });
  const arrivals = only(entranceLabel, (key) => (key !== "write" || (card !== null && card.figure !== "code")) && (key !== "words" || card?.figure === "text"));
  const departures = only(entranceLabel, (key) => key !== "write" && key !== "words");
  /** Un texte qui s'écrit prend le temps d'être lu. */
  const enter = (entrance: Entrance) => {
    const written = (way: Entrance) => way === "write" || way === "words";
    set({ entrance, ...(card && (written(entrance) || written(layer.entrance)) ? { motionMs: pace(card, entrance, layer.durationMs) } : {}) });
  };
  return (
    <>
      <header>
        <h2 className="ellipsis" title={name}>{name}</h2>
        <span className="head-tools">
          {under && <IconButton label={`Même début et même fin que le plan ${under.number}`} icon={AlignLeft} onClick={() => set({ startMs: under.start, durationMs: Math.min(under.end - under.start, longest ?? Infinity) })} />}
          <IconButton label="Commencer au curseur de lecture" icon={CrosshairSimple} onClick={() => set({ startMs: Math.round(playback.time) })} />
          <IconButton label="Supprimer (Suppr)" icon={Trash} onClick={onDelete} />
          <IconButton label="Fermer" icon={X} onClick={onClose} />
        </span>
      </header>
      <Tabs<Part> label="Réglages de l’élément" value={part} options={PARTS} icons={{ look: card ? PaintBrush : SquaresFour, motion: Path, time: Clock }} onChange={show} />
      {part === "look" && (
        <>
      {card ? <CardSettings layer={layer} card={card} frame={frame} playback={playback} onDraft={onDraft} onSave={set} /> : (
        <div className="field">
          <span className="legend">Disposition<Hint>Tu peux aussi tirer l’élément sur l’image, et son coin pour l’agrandir.</Hint></span>
          <div className="arrangements">
            {(Object.keys(arrangementLabel) as Arrangement[]).map((kind) => {
              const { scene, layer: spot } = arrange(kind, frame);
              const share = (v: number) => `${v * 100}%`;
              return (
                <button type="button" key={kind} title={arrangementLabel[kind]} aria-label={arrangementLabel[kind]} onClick={() => onArrange(kind)}>
                  <span className="arrangement" style={{ aspectRatio: `${frame.w} / ${frame.h}` }}>
                    <span style={{ left: 0, top: 0, width: share(scene.w), height: share(scene.h) }} />
                    <span className="face" style={{ left: share(spot.x - spot.w / 2), top: share(spot.y - spot.h / 2), width: share(spot.w), height: share(spot.h), borderRadius: spot.shape === "circle" ? "50%" : spot.shape === "rounded" ? 3 : 0 }} />
                  </span>
                </button>
              );
            })}
          </div>
        </div>
      )}
      {(!card || card.figure === "icon" || layer.moves.length > 0) && <RangeField label="Taille" value={pose.w} min={0.05} max={2} step={0.01} format={percent} onDraft={(w) => onPose(sized(w), false)} onSave={(w) => onPose(sized(w), true)} />}
      <RangeField label="Opacité" value={Math.round(pose.opacity)} min={0} max={100} step={1} format={(v) => `${v} %`} onDraft={(opacity) => onPose({ opacity }, false)} onSave={(opacity) => onPose({ opacity }, true)} />
      <RangeField label="Rotation" value={Math.round(pose.rotation)} min={-180} max={180} step={1} format={(v) => `${v}°`} onDraft={(rotation) => onPose({ rotation }, false)} onSave={(rotation) => onPose({ rotation }, true)} />
      <Select label="Mélange" value={layer.mode} options={modeLabel} onChange={(mode) => set({ mode })} />
      {!card && <Tabs<Shape> label="Forme" value={layer.shape} options={shapeLabel} icons={{ rect: Square, rounded: AppWindow, circle: Circle }} onChange={(shape) => set({ shape })} />}
      {!card && <Select label="Fond à enlever" value={layer.key} options={keyLabel} onChange={(key) => set({ key })} />}
      {!card && <Button icon={PaintBrush} onClick={onLook}>Couleurs et effets</Button>}
        </>
      )}
      {part === "motion" && (
        <>
      <div className="form-pair">
        <Select label="Arrivée" value={layer.entrance} options={arrivals} onChange={enter} />
        <Select label="Départ" value={layer.exit} options={departures} onChange={(exit) => set({ exit })} />
        <Select label="Pendant" value={layer.idle} options={idleLabel} onChange={(idle) => set({ idle })} />
        <SecondsField label="Mouvement (s)" value={layer.motionMs} max={5000} onSave={(motionMs) => set({ motionMs })} />
      </div>
      <MovesSettings layer={layer} playback={playback} onSave={set} />
        </>
      )}
      {part === "time" && (
        <>
      <div className="form-pair">
        <SecondsField label="Début (s)" value={layer.startMs} onSave={(startMs) => set({ startMs })} />
        <SecondsField label="Durée (s)" value={layer.durationMs} min={300} max={longest} onSave={(durationMs) => set({ durationMs })} />
        {film && !layer.repeat && <SecondsField label="Commence à (s)" value={layer.inMs} max={Math.max(0, asset.durationMs - 300)} onSave={(inMs) => set({ inMs, durationMs: Math.min(layer.durationMs, asset.durationMs - inMs) })} />}
      </div>
      {film && (
        <label className="check">
          <input type="checkbox" checked={layer.repeat} onChange={(e) => set(e.target.checked ? { repeat: true, inMs: 0, durationMs: Math.max(300, total - layer.startMs) } : { repeat: false, durationMs: Math.min(layer.durationMs, asset.durationMs) })} />
          Répéter jusqu’à la fin
        </label>
      )}
      {asset?.hasAudio && <VolumeField label="Son du calque" value={layer.volume} onSave={(volume) => set({ volume })} />}
        </>
      )}
    </>
  );
}
