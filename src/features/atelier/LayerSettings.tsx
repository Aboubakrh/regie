import { AlignLeft, PaintBrush, Trash, X } from "@phosphor-icons/react";
import { arrange, arrangementLabel, type Arrangement, type Size } from "../../domain/picture";
import { entranceLabel, idleLabel, keyLabel, modeLabel, shapeLabel } from "../../domain/labels";
import { coverTitle } from "../../domain/timeline";
import type { Asset, Entrance, Layer, Patch, Shape } from "../../domain/types";
import type { Placed } from "../../domain/timeline";
import { Button, IconButton, RangeField, SecondsField, Select, Tabs, VolumeField } from "../../ui/controls";
import { CardSettings } from "./CardSettings";
import { pace } from "./figures";
import type { Playback } from "./playback";

interface Props {
  layer: Layer;
  asset: Asset | undefined;
  frame: Size;
  total: number;
  playback: Playback;
  placed: Placed[];
  onDraft: (change: Patch<"layer"> | null) => void;
  onSave: (change: Patch<"layer">) => void;
  /** Place le calque et les plans qu'il recouvre. */
  onArrange: (kind: Arrangement) => void;
  onLook: () => void;
  onDelete: () => void;
  onClose: () => void;
}

const percent = (v: number) => `${Math.round(v * 100)} %`;

const only = (labels: Record<Entrance, string>, kept: (key: Entrance) => boolean) =>
  Object.fromEntries(Object.entries(labels).filter(([key]) => kept(key as Entrance))) as Record<Entrance, string>;

export function LayerSettings({ layer, asset, frame, total, playback, placed, onDraft, onSave: set, onArrange, onLook, onDelete, onClose }: Props) {
  const { card } = layer;
  const name = coverTitle(layer);
  const film = asset?.category === "video";
  const longest = film && !layer.repeat ? Math.max(300, asset.durationMs - layer.inMs) : undefined;
  /** Le plan que ce calque recouvre le plus. */
  const shared = (p: Placed) => Math.min(p.end, layer.startMs + layer.durationMs) - Math.max(p.start, layer.startMs);
  const under = placed.reduce<Placed | undefined>((best, p) => (shared(p) > (best ? shared(best) : 0) ? p : best), undefined);
  /** Garde les proportions du calque. */
  const sized = (w: number): Patch<"layer"> => ({ w, h: (layer.h * w) / layer.w });
  const arrivals = only(entranceLabel, (key) => (key !== "write" || card !== null) && (key !== "words" || card?.figure === "text"));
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
        <IconButton label="Fermer" icon={X} onClick={onClose} />
      </header>
      {card ? <CardSettings layer={layer} card={card} frame={frame} onDraft={onDraft} onSave={set} /> : (
        <div className="field">
          <span className="legend">Disposition</span>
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
          <p className="muted">Tu peux aussi tirer le calque sur l’image, et son coin pour l’agrandir.</p>
        </div>
      )}
      {(!card || card.figure === "icon") && <RangeField label="Taille" value={layer.w} min={0.05} max={2} step={0.01} format={percent} onDraft={(w) => onDraft(sized(w))} onSave={(w) => set(sized(w))} />}
      <RangeField label="Opacité" value={layer.opacity} min={0} max={100} step={1} format={(v) => `${v} %`} onDraft={(opacity) => onDraft({ opacity })} onSave={(opacity) => set({ opacity })} />
      <RangeField label="Rotation" value={layer.rotation} min={-180} max={180} step={1} format={(v) => `${v}°`} onDraft={(rotation) => onDraft({ rotation })} onSave={(rotation) => set({ rotation })} />
      <Select label="Mélange avec l’image" value={layer.mode} options={modeLabel} onChange={(mode) => set({ mode })} />
      {!card && <Tabs<Shape> label="Forme" value={layer.shape} options={shapeLabel} onChange={(shape) => set({ shape })} />}
      {!card && <Select label="Fond à enlever" value={layer.key} options={keyLabel} onChange={(key) => set({ key })} />}
      {!card && <Button icon={PaintBrush} onClick={onLook}>Couleurs et effets</Button>}
      <div className="form-pair">
        <Select label="Arrivée" value={layer.entrance} options={arrivals} onChange={enter} />
        <Select label="Départ" value={layer.exit} options={departures} onChange={(exit) => set({ exit })} />
        <Select label="Pendant" value={layer.idle} options={idleLabel} onChange={(idle) => set({ idle })} />
        <SecondsField label="Début (s)" value={layer.startMs} onSave={(startMs) => set({ startMs })} />
        <SecondsField label="Durée (s)" value={layer.durationMs} min={300} max={longest} onSave={(durationMs) => set({ durationMs })} />
        <SecondsField label="Mouvement (s)" value={layer.motionMs} max={5000} onSave={(motionMs) => set({ motionMs })} />
        {film && !layer.repeat && <SecondsField label="Commence à (s)" value={layer.inMs} max={Math.max(0, asset.durationMs - 300)} onSave={(inMs) => set({ inMs, durationMs: Math.min(layer.durationMs, asset.durationMs - inMs) })} />}
      </div>
      {film && (
        <label className="check">
          <input type="checkbox" checked={layer.repeat} onChange={(e) => set(e.target.checked ? { repeat: true, inMs: 0, durationMs: Math.max(300, total - layer.startMs) } : { repeat: false, durationMs: Math.min(layer.durationMs, asset.durationMs) })} />
          Répéter jusqu’à la fin de la vidéo
        </label>
      )}
      {asset?.hasAudio && <VolumeField label="Son du calque" value={layer.volume} onSave={(volume) => set({ volume })} />}
      <div className="buttons">
        {under && <Button icon={AlignLeft} title="Même début et même fin que le plan en dessous" onClick={() => set({ startMs: under.start, durationMs: Math.min(under.end - under.start, longest ?? Infinity) })}>Caler sur le plan {under.number}</Button>}
        <Button onClick={() => set({ startMs: Math.round(playback.time) })}>Placer au curseur</Button>
        <Button icon={Trash} variant="danger" onClick={onDelete}>Supprimer</Button>
      </div>
    </>
  );
}
