import { PaintBrush, Trash, X } from "@phosphor-icons/react";
import { arrange, arrangementLabel, type Arrangement, type Size } from "../../domain/picture";
import { entranceLabel, keyLabel, modeLabel, shapeLabel } from "../../domain/labels";
import type { Asset, Layer, Patch, Shape } from "../../domain/types";
import { Button, IconButton, RangeField, SecondsField, Select, Tabs, VolumeField } from "../../ui/controls";
import { usePatch } from "../usePatch";
import type { Playback } from "./playback";

interface Props {
  layer: Layer;
  asset: Asset | undefined;
  frame: Size;
  total: number;
  playback: Playback;
  onDraft: (change: Patch<"layer"> | null) => void;
  /** Place le calque et les plans qu'il recouvre. */
  onArrange: (kind: Arrangement) => void;
  onLook: () => void;
  onDelete: () => void;
  onClose: () => void;
}

const percent = (v: number) => `${Math.round(v * 100)} %`;

export function LayerSettings({ layer, asset, frame, total, playback, onDraft, onArrange, onLook, onDelete, onClose }: Props) {
  const patch = usePatch("layer");
  const set = (change: Patch<"layer">) => patch(layer.id, change);
  const film = asset?.category === "video";
  const longest = film && !layer.repeat ? Math.max(300, asset.durationMs - layer.inMs) : undefined;
  /** Garde les proportions du calque. */
  const sized = (w: number): Patch<"layer"> => ({ w, h: (layer.h * w) / layer.w });
  return (
    <>
      <header>
        <h2 className="ellipsis" title={layer.title}>{layer.title}</h2>
        <IconButton label="Fermer" icon={X} onClick={onClose} />
      </header>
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
      <RangeField label="Taille" value={layer.w} min={0.05} max={2} step={0.01} format={percent} onDraft={(w) => onDraft(sized(w))} onSave={(w) => set(sized(w))} />
      <RangeField label="Opacité" value={layer.opacity} min={0} max={100} step={1} format={(v) => `${v} %`} onDraft={(opacity) => onDraft({ opacity })} onSave={(opacity) => set({ opacity })} />
      <RangeField label="Rotation" value={layer.rotation} min={-180} max={180} step={1} format={(v) => `${v}°`} onDraft={(rotation) => onDraft({ rotation })} onSave={(rotation) => set({ rotation })} />
      <Select label="Mélange avec l’image" value={layer.mode} options={modeLabel} onChange={(mode) => set({ mode })} />
      <Tabs<Shape> label="Forme" value={layer.shape} options={shapeLabel} onChange={(shape) => set({ shape })} />
      <Select label="Fond à enlever" value={layer.key} options={keyLabel} onChange={(key) => set({ key })} />
      <Button icon={PaintBrush} onClick={onLook}>Couleurs et effets</Button>
      <div className="form-pair">
        <Select label="Arrivée" value={layer.entrance} options={entranceLabel} onChange={(entrance) => set({ entrance })} />
        <Select label="Départ" value={layer.exit} options={entranceLabel} onChange={(exit) => set({ exit })} />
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
        <Button onClick={() => set({ startMs: Math.round(playback.time) })}>Placer au curseur</Button>
        <Button icon={Trash} variant="danger" onClick={onDelete}>Supprimer</Button>
      </div>
    </>
  );
}
