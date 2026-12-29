import { useRef } from "react";
import { aspectRatio, entranceLabel, transitionLabel } from "../domain/labels";
import { fitText } from "../domain/card";
import type { Clip } from "../domain/clips";
import { coverTitle, type Placed } from "../domain/timeline";
import type { Aspect, Asset, Card, Cue, Layer, Transition } from "../domain/types";
import { TEXT_STYLES } from "../features/atelier/figures";
import { usePatch } from "../features/usePatch";
import { DraftArea, RangeField, SecondsField, Select, VolumeField } from "../ui/controls";
import { Dialog } from "../ui/Dialog";
import { Swatches } from "../ui/Swatches";

const BACKDROPS = { "": "Aucun", "#F3F1EA": "Papier", "#1B1C1E": "Noir", "#2E4A96": "Bleu", "#9E4230": "Brique", "#26583A": "Vert" };
const TEXT_COLORS = { "#FFFFFF": "Blanc", "#1E1C1B": "Noir", "#FFD23F": "Jaune", "#FF5C5C": "Rouge", "#8FB4FF": "Bleu clair" };

interface Props {
  clip: Clip;
  plan: Placed | undefined;
  asset: Asset | undefined;
  aspect: Aspect;
  onClose: () => void;
}

export function PieceSettings({ clip, plan, asset, aspect, onClose }: Props) {
  const title = plan ? `Plan ${plan.number}` : clip.type === "layer" ? coverTitle(clip.record) : clip.record.title;
  return (
    <Dialog title={title} onClose={onClose}>
      <div className="form">
        {plan ? <PlanSettings plan={plan} /> : clip.type === "cue" ? <SoundSettings cue={clip.record} asset={asset} /> : clip.type === "layer" && <LayerSettings layer={clip.record} asset={asset} aspect={aspect} />}
      </div>
    </Dialog>
  );
}

function PlanSettings({ plan: { scene, asset, number } }: { plan: Placed }) {
  const patch = usePatch("scene");
  const film = asset?.category === "video" ? asset : undefined;
  const left = film ? Math.max(200, (film.durationMs - scene.inMs) / scene.speed) : 600_000;
  const { custom: _custom, ...native } = transitionLabel;
  // Un modèle importé se choisit sur le PC, mais reste affiché.
  const transitions = (scene.transition === "custom" ? transitionLabel : native) as Record<Transition, string>;
  return (
    <>
      <div className="form-pair">
        {film && <SecondsField label="Commence à (s)" value={scene.inMs} max={Math.max(0, film.durationMs - 200)} onSave={(inMs) => void patch(scene.id, { inMs, durationMs: Math.round(Math.min(scene.durationMs, (film.durationMs - inMs) / scene.speed)) })} />}
        <SecondsField label="Dure (s)" value={scene.durationMs} min={200} max={left} onSave={(durationMs) => void patch(scene.id, { durationMs: Math.round(durationMs) })} />
      </div>
      {asset?.hasAudio && <VolumeField label="Volume du plan" value={scene.volume} onSave={(volume) => void patch(scene.id, { volume })} />}
      <Select label={number === 1 ? "Arrivée" : "Passage depuis le plan d’avant"} value={scene.transition} options={transitions} onChange={(transition) => void patch(scene.id, { transition })} />
      <DraftArea label="Ce qui est dit" value={scene.narration} onSave={(narration) => void patch(scene.id, { narration })} />
      {!asset && <Swatches label="Fond de couleur" value={scene.backdrop} options={BACKDROPS} free onChange={(backdrop) => void patch(scene.id, { backdrop })} />}
    </>
  );
}

function SoundSettings({ cue, asset }: { cue: Cue; asset: Asset | undefined }) {
  const patch = usePatch("cue");
  const longest = asset && !cue.repeat ? Math.max(200, asset.durationMs - cue.inMs) : 600_000;
  return (
    <>
      <VolumeField label="Volume" value={cue.volume} onSave={(volume) => void patch(cue.id, { volume })} />
      <div className="form-pair">
        <SecondsField label="Commence à (s)" value={cue.startMs} onSave={(startMs) => void patch(cue.id, { startMs })} />
        <SecondsField label="Dure (s)" value={cue.durationMs} min={200} max={longest} onSave={(durationMs) => void patch(cue.id, { durationMs })} />
        <SecondsField label="Monte en (s)" value={cue.fadeInMs} max={cue.durationMs / 2} onSave={(fadeInMs) => void patch(cue.id, { fadeInMs })} />
        <SecondsField label="Baisse en (s)" value={cue.fadeOutMs} max={cue.durationMs / 2} onSave={(fadeOutMs) => void patch(cue.id, { fadeOutMs })} />
      </div>
      {cue.track !== "voice" && <RangeField label="Baisse quand la voix parle" value={cue.duck} min={0} max={1} step={0.05} format={(v) => `${Math.round(v * 100)} %`} onSave={(duck) => void patch(cue.id, { duck })} />}
    </>
  );
}

function LayerSettings({ layer, asset, aspect }: { layer: Layer; asset: Asset | undefined; aspect: Aspect }) {
  const patch = usePatch("layer");
  const frame = { w: aspectRatio[aspect], h: 1 };
  const { card } = layer;
  const latest = useRef(0);
  /** La boîte suit la taille du texte. */
  const fit = (change: Partial<Card>) => {
    const turn = ++latest.current;
    void fitText({ ...card!, ...change }, frame).then((fitted) => {
      if (turn === latest.current) void patch(layer.id, fitted);
    });
  };
  const styles = Object.fromEntries(Object.keys(TEXT_STYLES).map((name) => [name, name]));
  const style = Object.entries(TEXT_STYLES).find(([, s]) => card && s.font === card.font && s.backing === card.backing)?.[0];
  return (
    <>
      {card?.figure === "text" && (
        <>
          <DraftArea label="Texte" value={card.text} onSave={(text) => fit({ text })} />
          <Select label="Style" value={style ?? ""} options={style ? styles : { "": "Réglé sur le PC", ...styles }} onChange={(name) => name && fit(TEXT_STYLES[name])} />
          <RangeField label="Taille" value={card.size} min={0.03} max={0.25} step={0.005} format={(v) => `${Math.round(v * 100)}`} onSave={(size) => fit({ size })} />
          <Swatches label="Couleur" value={card.color} options={TEXT_COLORS} free onChange={(color) => void patch(layer.id, { card: { ...card, color } })} />
        </>
      )}
      <div className="form-pair">
        <SecondsField label="Arrive à (s)" value={layer.startMs} onSave={(startMs) => void patch(layer.id, { startMs })} />
        <SecondsField label="Reste (s)" value={layer.durationMs} min={200} onSave={(durationMs) => void patch(layer.id, { durationMs })} />
      </div>
      <div className="form-pair">
        <Select label="Entrée" value={layer.entrance} options={entranceLabel} onChange={(entrance) => void patch(layer.id, { entrance })} />
        <Select label="Sortie" value={layer.exit} options={entranceLabel} onChange={(exit) => void patch(layer.id, { exit })} />
      </div>
      {asset?.hasAudio && <VolumeField label="Volume" value={layer.volume} onSave={(volume) => void patch(layer.id, { volume })} />}
    </>
  );
}
