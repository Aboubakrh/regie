import { useEffect, useRef, useState } from "react";
import { FilmStrip, Plus, Trash } from "@phosphor-icons/react";
import { gateway } from "../../data/gateway";
import { useMediaUrls, useStrip } from "../../data/hooks";
import { blendLabel, transitionLabel } from "../../domain/labels";
import type { Placed } from "../../domain/timeline";
import { NATIVE } from "../../domain/transitions";
import type { Aspect, Asset, Patch } from "../../domain/types";
import { Button, IconButton, RangeField, Select } from "../../ui/controls";
import { useToast } from "../../ui/feedback";
import { usePatch } from "../usePatch";
import { useUndoableRemove } from "../useUndoableRemove";
import { draw, type CrossingLook } from "./crossing";

interface Props {
  placed: Placed;
  models: Asset[];
  aspect: Aspect;
  /** Demande venue de la ligne de temps : ouvre et montre ce bloc. */
  asked: object | null;
  /** Joue le passage dans l'aperçu. */
  onPreview: () => void;
  /** Donne la même transition à tous les autres plans. */
  onEverywhere: () => void;
}

const seconds = (ms: number) => `${(ms / 1000).toLocaleString("fr-FR", { minimumFractionDigits: 1 })} s`;

export function TransitionSettings({ placed, models, aspect, asked, onPreview, onEverywhere }: Props) {
  const { scene, number } = placed;
  const patch = usePatch("scene");
  const patchAsset = usePatch("asset");
  const remove = useUndoableRemove("asset");
  const toast = useToast();
  const block = useRef<HTMLDetailsElement>(null);
  useEffect(() => {
    if (!asked || !block.current) return;
    block.current.open = true;
    block.current.scrollIntoView({ block: "start" });
  }, [asked]);
  const [importing, setImporting] = useState(false);
  const model = scene.transition === "custom" ? models.find((m) => m.id === scene.transitionAsset) : undefined;
  const choose = (change: Patch<"scene">) => void patch(scene.id, change).then(onPreview);
  const bring = async () => {
    const paths = await gateway.chooseTransitions();
    if (!paths) return;
    setImporting(true);
    const refused = await gateway.importTransitions(paths).catch((e) => [String(e)]);
    setImporting(false);
    if (refused.length > 0) toast({ text: refused.join(" "), tone: "error" });
  };
  const name = scene.transition === "custom" ? (model ? model.title : "modèle supprimé") : transitionLabel[scene.transition];
  return (
    <details ref={block} className="fine transitions" open={scene.transition !== "none"}>
      <summary>Transition : {name}</summary>
      <p className="muted">{number === 1 ? "Le premier plan arrive depuis le noir." : `Du plan ${number - 1} au plan ${number}. La durée de la vidéo ne change pas.`}</p>
      <div className="transition-grid">
        <button type="button" aria-pressed={scene.transition === "none"} onClick={() => choose({ transition: "none" })}>
          <span className="sample cut" aria-hidden />
          <span>{transitionLabel.none}</span>
        </button>
        {NATIVE.map((kind) => (
          <button key={kind} type="button" aria-pressed={scene.transition === kind} onClick={() => choose({ transition: kind })}>
            <Sample look={{ native: kind }} />
            <span>{transitionLabel[kind]}</span>
          </button>
        ))}
      </div>
      <div className="field">
        <span className="legend">Mes modèles</span>
        {models.length === 0 && <p className="muted">Vidéos de transition à fond noir, vert ou transparent, et masques en noir et blanc.</p>}
        <div className="transition-grid">
          {models.map((asset) => (
            <ModelButton key={asset.id} asset={asset} aspect={aspect} pressed={model?.id === asset.id} onClick={() => choose({ transition: "custom", transitionAsset: asset.id })} />
          ))}
        </div>
        <Button icon={Plus} disabled={importing} onClick={() => void bring()}>{importing ? "Import en cours" : "Importer un modèle"}</Button>
      </div>
      {model && (
        <div className="line">
          <Select label="Type de modèle" value={model.blend!} options={blendLabel} onChange={(blend) => void patchAsset(model.id, { blend }).then(onPreview)} />
          <IconButton label={`Supprimer ${model.title}`} icon={Trash} onClick={() => remove(model.id, model.title)} />
        </div>
      )}
      {scene.transition !== "none" && (
        <>
          <RangeField label="Durée" value={scene.transitionMs} min={100} max={3000} step={100} format={seconds} onSave={(transitionMs) => choose({ transitionMs })} />
          <Button onClick={onEverywhere}>Mettre entre tous les plans</Button>
        </>
      )}
    </details>
  );
}

function ModelButton({ asset, aspect, pressed, onClick }: { asset: Asset; aspect: Aspect; pressed: boolean; onClick: () => void }) {
  const strip = useMediaUrls().strip(useStrip(asset, aspect));
  return (
    <button type="button" aria-pressed={pressed} title={asset.title} onClick={onClick}>
      {strip && asset.blend ? <Sample look={{ strip, blend: asset.blend }} /> : <span className="sample cut"><FilmStrip size={16} aria-hidden /></span>}
      <span className="ellipsis">{asset.title.replace(/\.\w+$/, "")}</span>
    </button>
  );
}

const LENGTH = 900;
const REST = 0.45;

/** Miniature qui joue la transition au survol. */
function Sample({ look }: { look: CrossingLook }) {
  const [behind, from, to, over] = [useRef<HTMLElement>(null), useRef<HTMLElement>(null), useRef<HTMLElement>(null), useRef<HTMLElement>(null)];
  const frame = useRef(0);
  const show = (done: number) => draw({ behind: behind.current, from: from.current, to: to.current, over: over.current }, look, done);
  useEffect(() => show(REST));
  useEffect(() => () => cancelAnimationFrame(frame.current), []);
  const play = () => {
    const start = performance.now();
    const step = (now: number) => {
      // Une courte pause entre deux passages.
      show(Math.min(1, ((now - start) % (LENGTH * 1.4)) / LENGTH));
      frame.current = requestAnimationFrame(step);
    };
    cancelAnimationFrame(frame.current);
    frame.current = requestAnimationFrame(step);
  };
  const stop = () => {
    cancelAnimationFrame(frame.current);
    show(REST);
  };
  return (
    <span className="sample" aria-hidden onPointerEnter={play} onPointerLeave={stop}>
      <i ref={behind} /><i className="before" ref={from} /><i className="after" ref={to} /><i ref={over} />
    </span>
  );
}
