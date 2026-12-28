import { ArrowsHorizontal, BookmarksSimple, CopySimple, FilmStrip, PaintBrush, Plus, Scissors, Stamp, Trash, X } from "@phosphor-icons/react";
import { gateway } from "../../data/gateway";
import type { MediaUrls } from "../../data/hooks";
import { aspectLabel, aspectRatio, busLabel, fitLabel, sceneStateLabel, trackLabel } from "../../domain/labels";
import { clock, freeLane, isPicture, nextStep, productionOf, type Placed } from "../../domain/timeline";
import { WHOLE, withSpeed } from "../../domain/picture";
import type { Area, Aspect, Asset, Content, Cue, Lane, Patch, SceneState } from "../../domain/types";
import { Button, DraftArea, IconButton, RangeField, SecondsField, Select, Tabs, VolumeField } from "../../ui/controls";
import { Swatches } from "../../ui/Swatches";
import { useToast } from "../../ui/feedback";
import { CaptionLook } from "../speech/CaptionLook";
import { CaptionSettings } from "../speech/CaptionSettings";
import { usePatch } from "../usePatch";
import { usePlaybackValue, type Playback } from "./playback";
import { FramingPad, type Subject } from "./FramingPad";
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
  urls: MediaUrls;
  onDraftScene: (change: Patch<"scene"> | null) => void;
  onSaveScene: (change: Patch<"scene">) => void;
  /** Garder ou reprendre un habillage. */
  onTemplate: (action: "save" | "use") => void;
  /** Change le format et replace les éléments. */
  onAspect: (aspect: Aspect) => void;
  /** Cadre ce plan, ou tous, sur ce qui bouge ou sur le visage. */
  onFollow: (subject: Subject, everywhere: boolean) => Promise<void>;
  /** Ouvre la page Image. */
  onLook: () => void;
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

const SPEEDS = { "0.25": "Ralenti ×0,25", "0.5": "Ralenti ×0,5", "0.75": "Ralenti ×0,75", "1": "Normale", "1.25": "Rapide ×1,25", "1.5": "Rapide ×1,5", "2": "Rapide ×2", "3": "Rapide ×3", "4": "Rapide ×4", "6": "Rapide ×6", "8": "Rapide ×8" };

const PLACES: Record<string, { label: string; area: Area }> = {
  whole: { label: "Tout l’écran", area: WHOLE },
  top: { label: "En haut", area: { x: 0, y: 0, w: 1, h: 0.55 } },
  bottom: { label: "En bas", area: { x: 0, y: 0.45, w: 1, h: 0.55 } },
  middle: { label: "Au milieu", area: { x: 0, y: 0.2, w: 1, h: 0.6 } },
};
const BACKDROPS = { "": "Aucun", "#F3EFE4": "Papier", "#FBFAF6": "Blanc cassé", "#1B1C1E": "Noir", "#2E4A96": "Bleu", "#9E4230": "Brique" };
const placeOf = (area: Area) => Object.entries(PLACES).find(([, p]) => p.area.x === area.x && p.area.y === area.y && p.area.w === area.w && p.area.h === area.h)?.[0] ?? "own";

function SceneSettings({ urls, onDraftScene, onSaveScene, onLook, content, playback, scene: placed, models, asked, onDetach, onEverywhere, onAddAfter, onDuplicate, onDelete, onClose, onFollow, placed: all }: Props & { scene: Placed }) {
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
            <IconButton label="Retirer du plan" icon={X} onClick={() => set({ assetId: null, state: scene.backdrop ? "done" : "doing" })} />
          </div>
        ) : (
          <p className="muted">Glisse un fichier sur le plan, ou utilise son bouton « Placer ».</p>
        )}
      </div>
      {!asset && <Swatches label="Ou un fond uni, pour un texte ou du code" value={scene.backdrop} options={BACKDROPS} free onChange={(backdrop) => set({ backdrop, state: backdrop ? "done" : "doing" })} />}
      <div className="form-pair">
        <SecondsField label="Durée (s)" value={scene.durationMs} min={300} onSave={(durationMs) => set({ durationMs })} />
        {asset?.category === "video" && (
          <SecondsField label="Commence à (s)" value={scene.inMs} max={Math.max(0, asset.durationMs - 100)} onSave={(inMs) => set({ inMs })} />
        )}
      </div>
      {asset?.category === "video" && scene.inMs + scene.durationMs * scene.speed > asset.durationMs + 50 && (
        <p className="notice">
          Le fichier s’arrête avant la fin du plan : sa dernière image reste affichée.{" "}
          <button type="button" className="link" onClick={() => set({ durationMs: Math.max(300, Math.floor((asset.durationMs - scene.inMs) / scene.speed)) })}>
            Ajuster la durée
          </button>
        </p>
      )}
      {asset?.category === "video" && (
        <Select label="Vitesse" value={String(scene.speed)} options={(String(scene.speed) in SPEEDS ? SPEEDS : { ...SPEEDS, [scene.speed]: `×${scene.speed}` }) as Record<string, string>} onChange={(speed) => set(withSpeed(scene, Number(speed)))} />
      )}
      {asset && <Select label="Cadrage" value={scene.fit} options={fitLabel} onChange={(fit) => set({ fit })} />}
      {asset && isPicture(asset) && urls.has(asset.hash) && (
        <FramingPad placed={placed} target={{ w: aspectRatio[content.aspect] * scene.area.w, h: scene.area.h }} urls={urls} playback={playback} onDraft={onDraftScene} onSave={onSaveScene} onFollow={onFollow} several={all.some((p) => p !== placed && p.asset?.category === "video")} />
      )}
      {asset && <Select label="Place à l’écran" value={placeOf(scene.area)} options={{ ...Object.fromEntries(Object.entries(PLACES).map(([key, { label }]) => [key, label])), ...(placeOf(scene.area) === "own" ? { own: "Autre" } : {}) }} onChange={(key) => PLACES[key] && set({ area: PLACES[key].area })} />}
      {asset && <Button icon={PaintBrush} onClick={onLook}>Couleurs et effets</Button>}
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
      {asset?.hasAudio && scene.volume > 0 && <CaptionSettings content={content} asset={asset} onSeek={(at) => playback.seek(placed.start + (at - scene.inMs) / scene.speed)} />}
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
        <h2>Piste {busLabel[lane.track]} {lane.index + 1}</h2>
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

function Overview({ content, placed, cues, assets, playback, onAspect, onTemplate }: Props) {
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
      <Select label="Format de l’image" value={content.aspect} options={aspectLabel} onChange={onAspect} />
      <SecondsField label="Fondu au noir à la fin (s)" value={content.endingMs} max={5_000} onSave={(endingMs) => void patch(content.id, { endingMs })} />
      {assets.some((a) => a.captions.length > 0) && <CaptionLook content={content} />}
      <div className="field">
        <span className="legend">Modèle de vidéo</span>
        <div className="buttons">
          {placed.length > 0 && <Button icon={BookmarksSimple} title="Garde le début, la fin, les textes, la musique et les réglages pour tes prochaines vidéos" onClick={() => onTemplate("save")}>Garder l’habillage</Button>}
          <Button icon={Stamp} title="Ajoute le début, la fin, les textes et la musique d’un modèle" onClick={() => onTemplate("use")}>Reprendre un modèle</Button>
        </div>
      </div>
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
