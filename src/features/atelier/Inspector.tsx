import { ArrowsHorizontal, CopySimple, FilmStrip, Plus, Scissors, Trash, X } from "@phosphor-icons/react";
import { gateway } from "../../data/gateway";
import { aspectLabel, fitLabel, sceneStateLabel, trackLabel } from "../../domain/labels";
import { clock, freeLane, nextStep, productionOf, type Placed } from "../../domain/timeline";
import type { Asset, Content, Cue, Lane, Patch, SceneState } from "../../domain/types";
import { Button, DraftArea, IconButton, RangeField, SecondsField, Select, Tabs, VolumeField } from "../../ui/controls";
import { useToast } from "../../ui/feedback";
import { CaptionLook } from "../speech/CaptionLook";
import { CaptionSettings } from "../speech/CaptionSettings";
import { usePatch } from "../usePatch";
import { usePlaybackValue, type Playback } from "./playback";
import { TransitionSettings } from "./TransitionSettings";
import { VoiceSettings } from "./VoiceSettings";

const SHORTEST_SOUND = 300;

interface Props {
  content: Content;
  scene: Placed | undefined;
  cue: Cue | undefined;
  lane: Lane | undefined;
  models: Asset[];
  /** Change à chaque clic sur une coupe de la ligne de temps. */
  asked: object | null;
  placed: Placed[];
  cues: Cue[];
  assets: Asset[];
  total: number;
  playback: Playback;
  /** Pose le son du plan sur une piste, à part de l'image. */
  onDetach: () => void;
  onEverywhere: () => void;
  onLane: (lane: Lane, change: Partial<Lane> | null) => void;
  onAddAfter: () => void;
  onDuplicate: () => void;
  onDelete: () => void;
  onClose: () => void;
}

export function Inspector(props: Props) {
  const { scene, cue, lane } = props;
  return (
    <aside className="inspector" aria-label="Réglages">
      {scene ? <SceneSettings key={scene.scene.id} {...props} scene={scene} /> : cue ? <CueSettings key={cue.id} {...props} cue={cue} /> : lane ? <LaneSettings key={`${lane.track}:${lane.index}`} {...props} lane={lane} /> : <Overview {...props} />}
    </aside>
  );
}

function SceneSettings({ content, playback, scene: placed, models, asked, onDetach, onEverywhere, onAddAfter, onDuplicate, onDelete, onClose }: Props & { scene: Placed }) {
  const patch = usePatch("scene");
  const { scene, asset, number } = placed;
  const set = (change: Patch<"scene">) => patch(scene.id, change);
  return (
    <>
      <header>
        <h2>Plan {number}</h2>
        <IconButton label="Fermer" icon={X} onClick={onClose} />
      </header>
      <Tabs<SceneState> label="Avancement du plan" value={scene.state} options={sceneStateLabel} onChange={(state) => set({ state })} />
      <DraftArea label="Ce qui est dit" value={scene.narration} onSave={(narration) => set({ narration })} />
      <DraftArea label="Ce qu’on voit" value={scene.direction} placeholder="Action, texte à l’écran, mouvement" onSave={(direction) => set({ direction })} />
      <div className="field">
        <span className="legend">Fichier</span>
        {asset ? (
          <div className="attached">
            <span className="ellipsis" title={asset.title}>{asset.title}</span>
            <IconButton label="Retirer du plan" icon={X} onClick={() => set({ assetId: null, state: "doing" })} />
          </div>
        ) : (
          <p className="muted">Glisse un fichier sur le plan, ou utilise son bouton « Placer ».</p>
        )}
      </div>
      <div className="form-pair">
        <SecondsField label="Durée (s)" value={scene.durationMs} min={300} onSave={(durationMs) => set({ durationMs })} />
        {asset?.category === "video" && (
          <SecondsField label="Commence à (s)" value={scene.inMs} max={Math.max(0, asset.durationMs - 100)} onSave={(inMs) => set({ inMs })} />
        )}
      </div>
      {asset?.category === "video" && scene.inMs + scene.durationMs > asset.durationMs + 50 && (
        <p className="notice">
          Le fichier s’arrête avant la fin du plan : sa dernière image reste affichée.{" "}
          <button type="button" className="link" onClick={() => set({ durationMs: Math.max(300, asset.durationMs - scene.inMs) })}>
            Ajuster la durée
          </button>
        </p>
      )}
      {asset && <Select label="Cadrage" value={scene.fit} options={fitLabel} onChange={(fit) => set({ fit })} />}
      {asset?.hasAudio && <VolumeField label="Son du plan" value={scene.volume} onSave={(volume) => set({ volume })} />}
      {asset?.hasAudio && <Button icon={Scissors} title="Le son devient un morceau à part, à couper, déplacer ou traiter" onClick={onDetach}>Détacher le son</Button>}
      <TransitionSettings
        placed={placed}
        models={models}
        asked={asked}
        aspect={content.aspect}
        onEverywhere={onEverywhere}
        onPreview={() => {
          playback.pause();
          playback.seek(Math.max(0, placed.start - 500));
          playback.playUntil(placed.start + scene.transitionMs + 400);
        }}
      />
      {asset?.hasAudio && scene.volume > 0 && <CaptionSettings content={content} asset={asset} onSeek={(at) => playback.seek(placed.start + at - scene.inMs)} />}
      <div className="buttons">
        <Button icon={Plus} onClick={onAddAfter}>Plan après</Button>
        <Button icon={CopySimple} onClick={onDuplicate}>Dupliquer</Button>
        <Button icon={Trash} variant="danger" onClick={onDelete}>Supprimer</Button>
      </div>
    </>
  );
}

function CueSettings({ content, cue, cues, assets, total, playback, onDelete, onClose }: Props & { cue: Cue }) {
  const patch = usePatch("cue");
  const set = (change: Patch<"cue">) => patch(cue.id, change);
  const asset = assets.find((a) => a.id === cue.assetId);
  const voice = cue.track === "voice" ? asset : undefined;
  const file = asset?.durationMs ?? cue.durationMs;
  const fill = (repeat: boolean) =>
    set({ repeat, durationMs: repeat ? Math.max(SHORTEST_SOUND, total - cue.startMs) : Math.min(cue.durationMs, Math.max(SHORTEST_SOUND, file - cue.inMs)) });
  return (
    <>
      <header>
        <h2 className="ellipsis" title={cue.title}>{cue.title}</h2>
        <IconButton label="Fermer" icon={X} onClick={onClose} />
      </header>
      <VolumeField label="Volume" value={cue.volume} onSave={(volume) => set({ volume })} />
      {cue.track === "voice" ? (
        <VoiceSettings cue={cue} voices={cues.filter((c) => c.track === "voice")} playback={playback} patch={patch} />
      ) : (
        <>
          <RangeField label="Baisse sous la voix" value={cue.duck} min={0} max={1} step={0.05} format={(v) => (v === 0 ? "non" : `${Math.round(v * 100)} %`)} onSave={(duck) => set({ duck })} />
          <label className="check">
            <input type="checkbox" checked={cue.repeat} onChange={(e) => fill(e.target.checked)} />
            Répéter jusqu’à la fin de la vidéo
          </label>
        </>
      )}
      {voice && <CaptionSettings content={content} asset={voice} onSeek={(at) => playback.seek(cue.startMs + at - cue.inMs)} />}
      <div className="form-pair">
        <SecondsField label="Fondu début (s)" value={cue.fadeInMs} max={cue.durationMs} onSave={(fadeInMs) => set({ fadeInMs })} />
        <SecondsField label="Fondu fin (s)" value={cue.fadeOutMs} max={cue.durationMs} onSave={(fadeOutMs) => set({ fadeOutMs })} />
        <SecondsField label="Début (s)" value={cue.startMs} onSave={(startMs) => set({ startMs })} />
        <SecondsField label="Durée (s)" value={cue.durationMs} min={SHORTEST_SOUND} max={cue.repeat ? undefined : Math.max(SHORTEST_SOUND, file - cue.inMs)} onSave={(durationMs) => set({ durationMs })} />
      </div>
      <SecondsField
        label="Commence dans le fichier à (s)"
        value={cue.inMs}
        max={Math.max(0, file - SHORTEST_SOUND)}
        onSave={(inMs) => set({ inMs, ...(cue.repeat ? {} : { durationMs: Math.min(cue.durationMs, file - inMs) }) })}
      />
      <Select label="Piste" value={cue.track} options={trackLabel} onChange={(track) => set({ track, lane: freeLane(cues.filter((c) => c.id !== cue.id), track, cue.startMs, cue.startMs + cue.durationMs) })} />
      <div className="buttons">
        <Button onClick={() => set({ startMs: Math.round(playback.time) })}>Placer au curseur</Button>
        <Button icon={Trash} variant="danger" onClick={onDelete}>Supprimer</Button>
      </div>
    </>
  );
}

function LaneSettings({ lane, content, cues, onLane, onClose }: Props & { lane: Lane }) {
  const used = cues.filter((c) => c.track === lane.track && c.lane === lane.index).length;
  const last = !content.lanes.some((l) => l.track === lane.track && l.index > lane.index) && !cues.some((c) => c.track === lane.track && c.lane > lane.index);
  return (
    <>
      <header>
        <h2>Piste {trackLabel[lane.track]} {lane.index + 1}</h2>
        <IconButton label="Fermer" icon={X} onClick={onClose} />
      </header>
      <VolumeField label="Volume de la piste" value={lane.volume} onSave={(volume) => onLane(lane, { volume })} />
      <label className="check">
        <input type="checkbox" checked={lane.muted} onChange={(e) => onLane(lane, { muted: e.target.checked })} />
        Couper le son de la piste
      </label>
      <p className="muted">{used === 0 ? "Aucun son sur cette piste. Glisse un fichier dessus pour en poser un." : `${used} son${used > 1 ? "s" : ""} sur cette piste. Tire un son vers le haut ou le bas pour le changer de piste.`}</p>
      {lane.index > 0 && used === 0 && last && <Button icon={Trash} variant="danger" onClick={() => onLane(lane, null)}>Retirer la piste</Button>}
    </>
  );
}

function Overview({ content, placed, cues, assets, playback }: Props) {
  const patch = usePatch("content");
  const toast = useToast();
  const production = productionOf(content, placed.map((p) => p.scene), cues, assets);
  const current = usePlaybackValue(playback, (p) => placed.find((s) => p.time < s.end)?.number ?? placed.length);
  const now = placed[current - 1];
  const voiceEnd = Math.max(0, ...cues.filter((c) => c.track === "voice").map((c) => c.startMs + c.durationMs));
  const planned = placed.at(-1)?.end ?? 0;
  const gap = voiceEnd - planned;
  return (
    <>
      <header><h2>Montage</h2></header>
      <Select label="Format de l’image" value={content.aspect} options={aspectLabel} onChange={(aspect) => patch(content.id, { aspect })} />
      <SecondsField label="Fondu au noir à la fin (s)" value={content.endingMs} max={5_000} onSave={(endingMs) => void patch(content.id, { endingMs })} />
      {assets.some((a) => a.captions.length > 0) && <CaptionLook content={content} />}
      {placed.length > 0 && (
        <p>
          {clock(production.covered)} d’images prêtes sur {clock(production.total)}.
          <br />
          {nextStep(production)}.
        </p>
      )}
      {production.hasVoice && placed.length > 0 && Math.abs(gap) > 200 && (
        <div className="notice">
          <p>{gap > 0 ? `La voix dure ${clock(gap)} de plus que les plans.` : `Les plans durent ${clock(-gap)} de plus que la voix.`}</p>
          <Button
            icon={ArrowsHorizontal}
            onClick={() => void gateway.fitToVoice(content.id).catch((e) => toast({ text: String(e), tone: "error" }))}
          >
            Caler les plans sur la voix
          </Button>
        </div>
      )}
      {now?.scene.narration && (
        <div className="field">
          <span className="legend"><FilmStrip size={15} aria-hidden /> Plan {now.number}</span>
          <p>{now.scene.narration}</p>
          {now.scene.direction && <p className="muted">{now.scene.direction}</p>}
        </div>
      )}
      <p className="muted">Choisis un plan ou un son dans la ligne de temps pour le régler. Espace lance la lecture.</p>
    </>
  );
}
