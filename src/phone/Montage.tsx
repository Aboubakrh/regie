import { useEffect, useRef, useState, type ReactNode } from "react";
import { ArrowLineRight, CaretLeft, CaretRight, Copy, CornersOut, FilmStrip, MagnifyingGlassMinus, MagnifyingGlassPlus, MusicNotes, Plus, Scissors, SlidersHorizontal, SpeakerHigh, Swap, TextT, Trash, X, type Icon } from "@phosphor-icons/react";
import { gateway } from "../data/gateway";
import { useMediaUrls, useRecords, useSave, useVoiceSpans } from "../data/hooks";
import { clipsOf, cuttable, type Clip } from "../domain/clips";
import { aspectLabel } from "../domain/labels";
import { repose } from "../domain/picture";
import { coverTitle, isPicture, placeScenes, positionBefore, totalDuration } from "../domain/timeline";
import type { Aspect, Asset, Content, Cue, Layer, Patch, Scene } from "../domain/types";
import { LayerHandles } from "../features/atelier/LayerHandles";
import { usePlayback, usePlaybackValue } from "../features/atelier/playback";
import { Stage } from "../features/atelier/Stage";
import { useAdding } from "../features/atelier/useAdding";
import { useCut } from "../features/atelier/useCut";
import { Mixer } from "../features/audio/engine";
import { history } from "../features/history";
import { usePatch } from "../features/usePatch";
import { useUndoableRemove } from "../features/useUndoableRemove";
import { Button, IconButton, Tabs } from "../ui/controls";
import { Dialog } from "../ui/Dialog";
import { Empty, LoadError, Skeleton, useToast } from "../ui/feedback";
import { AddPlan } from "./AddPlan";
import { AddSound } from "./AddSound";
import { Captions } from "./Captions";
import { PieceSettings } from "./PieceSettings";
import { Strip } from "./Strip";
import { Volumes } from "./Volumes";

type Send = (files: FileList | null, then: (asset: Asset) => unknown) => void;
interface Props {
  content: Content;
  /** Montre les sous-titres sous l'image, à la place des pistes. */
  captions: boolean;
  send: Send;
}
interface Data {
  scenes: Scene[];
  cues: Cue[];
  assets: Asset[];
  layers: Layer[];
}

export function Montage(props: Props) {
  const all = [useRecords("scene"), useRecords("cue"), useRecords("asset"), useRecords("layer")] as const;
  const [scenes, cues, assets, layers] = all;
  const failed = all.find((q) => q.isError);
  if (failed) return <div className="phone-body"><LoadError error={failed.error} retry={() => void failed.refetch()} /></div>;
  if (!scenes.data || !cues.data || !assets.data || !layers.data) return <div className="phone-body loading-stage" role="status" aria-label="Chargement"><Skeleton width={200} height={356} /></div>;
  return <Table {...props} data={{ scenes: scenes.data, cues: cues.data, assets: assets.data, layers: layers.data }} />;
}

type Sheet = "plan" | "sound" | "settings" | "volumes" | "replace" | "format" | null;
const SCALES = [12, 25, 50, 90, 160];

function Table({ content, captions, send, data }: Props & { data: Data }) {
  const placed = placeScenes(content.id, data.scenes, data.assets);
  const cues = data.cues.filter((c) => c.contentId === content.id);
  const layers = data.layers.filter((l) => l.contentId === content.id);
  const models = data.assets.filter((a) => a.blend !== null);
  const total = totalDuration(placed, cues);
  const clips = clipsOf(placed, cues, layers, data.assets);
  const urls = useMediaUrls();
  const playback = usePlayback(total);
  const voice = useVoiceSpans(content.id, cues, content.lanes);
  const toast = useToast();
  const [mixer] = useState(() => new Mixer());
  const [selected, setSelected] = useState<string | null>(null);
  const [sheet, setSheet] = useState<Sheet>(null);
  const [scale, setScale] = useState(2);
  const [draft, setDraft] = useState<{ id: string; change: Patch<"layer"> } | null>(null);
  const { cut } = useCut(content.id);
  const onMade = ({ id }: { id: string }) => setSelected(id);
  const adding = useAdding({ content, placed, cues, layers, clips, total, playback, onMade });
  // Un envoi se termine bien après le geste : il lui faut le montage du moment.
  const now = useRef({ adding, placed, playback });
  now.current = { adding, placed, playback };
  const patchScene = usePatch("scene");
  const patchCue = usePatch("cue");
  const patchLayer = usePatch("layer");
  const saveContent = useSave("content");
  const removeScene = useUndoableRemove("scene");
  const removeCue = useUndoableRemove("cue");
  const removeLayer = useUndoableRemove("layer");
  const empty = usePlaybackValue(playback, (p) => p.total === 0);

  useEffect(() => {
    playback.wake = () => {
      mixer.resume();
      // Un iPhone n'accepte que les sons touchés du doigt : ce toucher compte pour tous.
      for (const audio of document.querySelectorAll("audio")) {
        if (!audio.paused) continue;
        void audio.play().catch(() => {});
        audio.pause();
      }
    };
    return () => mixer.close();
  }, [mixer, playback]);
  useEffect(() => mixer.configure({ lanes: content.lanes, masterVolume: content.masterVolume }, new Set()));

  const clip = clips.find((c) => c.id === selected);
  const plan = clip?.type === "scene" ? placed.find((p) => p.scene.id === clip.id) : undefined;
  const layer = clip?.type === "layer" ? clip.record : undefined;
  const current = () => placed.findIndex((p) => playback.time < p.end);

  const select = (next: Clip | null) => {
    setSelected(next?.id ?? null);
    if (next && (playback.time < next.start || playback.time >= next.end)) playback.seek(next.start + Math.min(400, (next.end - next.start) / 2));
  };
  const remove = () => {
    if (!clip) return;
    if (plan) removeScene(clip.id, `Plan ${plan.number}`);
    else if (clip.type === "cue") removeCue(clip.id, clip.record.title);
    else if (layer) removeLayer(clip.id, coverTitle(layer));
    setSelected(null);
  };
  const split = async () => {
    playback.pause();
    const time = Math.round(playback.time);
    const target = [clip, ...clips.filter((c) => c.type === "scene")].find((c) => c && cuttable(c, time));
    if (!target) return toast({ text: "Place d’abord le curseur à l’intérieur d’un plan" });
    const made = await cut(time, (c) => c.id === target.id);
    if (made) setSelected(made.id);
  };
  const move = (by: -1 | 1) => {
    if (!plan) return;
    const before = plan.number - 1 + (by < 0 ? -1 : 2);
    if (before < 0 || before > placed.length) return;
    void patchScene(plan.scene.id, { position: positionBefore(placed, before) });
  };
  const toCursor = () => {
    const startMs = Math.round(playback.time);
    if (clip?.type === "cue") void patchCue(clip.id, { startMs });
    if (layer) void patchLayer(layer.id, { startMs });
  };
  const pose = (target: Layer, change: Patch<"layer">, done: boolean) => {
    const next = { id: target.id, change: repose(target, playback.time, change) };
    setDraft(next);
    if (done) void patchLayer(target.id, next.change).then(() => setDraft((d) => (d === next ? null : d)));
  };
  /** On filme avec son téléphone pour être entendu, sauf si une voix raconte déjà la vidéo. */
  const heard = (asset: Asset): Patch<"scene"> => (asset.hasAudio && !cues.some((c) => c.track === "voice") ? { volume: 1 } : {});
  /** Une vidéo ou une image devient un plan, juste après celui qu'on regarde. */
  const addPicture = (asset: Asset) => {
    const { adding: live, placed: seen, playback: clock } = now.current;
    if (!isPicture(asset)) return void toast({ text: "Choisis une vidéo ou une image", tone: "error" });
    const at = seen.findIndex((p) => clock.time < p.end);
    const before = at < 0 ? seen.length : at + 1;
    return live.addScene(before, { ...live.pictureOf(asset, false), ...heard(asset) });
  };
  const replace = (sceneId: string, asset: Asset) => {
    const { adding: live, placed: seen } = now.current;
    const wasEmpty = !seen.find((p) => p.scene.id === sceneId)?.asset;
    return history.together(async () => {
      await live.assign(sceneId, asset);
      if (wasEmpty && asset.hasAudio) await patchScene(sceneId, heard(asset));
    });
  };
  const act = (work: () => unknown) => () => {
    setSheet(null);
    void work();
  };

  const shownLayers = layers.map((l) => (draft?.id === l.id ? { ...l, ...draft.change } : l));
  const chosenLayer = shownLayers.find((l) => l.id === layer?.id);
  const tools: Tool[] = !clip
    ? [
        ["Plan", Plus, () => setSheet("plan")],
        ["Texte", TextT, () => void adding.addCard("text")],
        ["Son", MusicNotes, () => setSheet("sound")],
        ["Couper", Scissors, () => void split()],
        ["Volumes", SpeakerHigh, () => setSheet("volumes")],
        ["Format", CornersOut, () => setSheet("format")],
      ]
    : [
        ["Régler", SlidersHorizontal, () => setSheet("settings")],
        ["Couper", Scissors, () => void split()],
        ...(plan
          ? ([["Remplacer", Swap, () => setSheet("replace")], ["Plus tôt", CaretLeft, () => move(-1), plan.number === 1], ["Plus tard", CaretRight, () => move(1), plan.number === placed.length]] as Tool[])
          : ([["Au curseur", ArrowLineRight, toCursor]] as Tool[])),
        ["Copier", Copy, () => adding.putCopy(clip, clip.end, plan?.number ?? placed.length)],
        ["Supprimer", Trash, remove],
      ];

  if (empty && placed.length === 0 && !captions)
    return (
      <div className="phone-body">
        <Empty icon={FilmStrip} title="Pas encore de plans" text={content.script.trim() ? "Découpe ton script en plans, ou commence par une vidéo de ton téléphone." : "Commence par une vidéo ou une photo de ton téléphone."}>
          <div className="buttons">
            {content.script.trim() && <Button icon={Scissors} onClick={() => void gateway.splitScript(content.id).catch((e) => toast({ text: String(e), tone: "error" }))}>Découper le script</Button>}
            <Button variant="primary" icon={Plus} onClick={() => setSheet("plan")}>Ajouter un plan</Button>
          </div>
        </Empty>
        {sheet === "plan" && <AddPlan title="Nouveau plan" contentId={content.id} assets={data.assets} urls={urls} onFiles={(files) => act(() => send(files, addPicture))()} onPick={(a) => act(() => addPicture(a))()} onEmpty={act(() => adding.addScene(0))} onClose={() => setSheet(null)} />}
      </div>
    );
  return (
    <div className={`montage ${captions ? "with-captions" : ""}`}>
      <Stage
        content={content} placed={placed} cues={cues} assets={data.assets} models={models} voice={voice} urls={urls} playback={playback} layers={shownLayers} mixer={mixer}
        onPick={(id) => setSelected(id)}
        handles={chosenLayer && !captions && <LayerHandles layer={chosenLayer} playback={playback} onDraft={(change) => (change ? pose(layer!, change, false) : setDraft(null))} onSave={(change) => pose(layer!, change, true)} />}
        tools={!captions && (
          <>
            <IconButton label="Voir plus de temps" icon={MagnifyingGlassMinus} disabled={scale === 0} onClick={() => setScale(scale - 1)} />
            <IconButton label="Voir plus de détails" icon={MagnifyingGlassPlus} disabled={scale === SCALES.length - 1} onClick={() => setScale(scale + 1)} />
          </>
        )}
      />
      {captions ? (
        <Captions content={content} placed={placed} cues={cues} assets={data.assets} onSeek={(time) => playback.seek(time)} />
      ) : (
        <>
          <Strip placed={placed} clips={clips} total={total} playback={playback} urls={urls} scale={SCALES[scale]} selected={selected} onSelect={select} />
          <Toolbar tools={tools} onDone={clip ? () => setSelected(null) : undefined} />
        </>
      )}
      {sheet === "plan" && (
        <AddPlan
          title="Nouveau plan" contentId={content.id} assets={data.assets} urls={urls} onClose={() => setSheet(null)}
          onFiles={(files) => act(() => send(files, addPicture))()}
          onPick={(asset) => act(() => addPicture(asset))()}
          onEmpty={act(() => adding.addScene(current() < 0 ? placed.length : current() + 1))}
        />
      )}
      {sheet === "replace" && plan && (
        <AddPlan
          title={`Image du plan ${plan.number}`} single contentId={content.id} assets={data.assets} urls={urls} onClose={() => setSheet(null)}
          onFiles={(files) => act(() => send(files, (asset) => replace(plan.scene.id, asset)))()}
          onPick={(asset) => act(() => replace(plan.scene.id, asset))()}
        />
      )}
      {sheet === "sound" && (
        <AddSound
          content={content} assets={data.assets} cues={cues} urls={urls} total={total} onClose={() => setSheet(null)}
          onFiles={(files) => act(() => send(files, (asset) => now.current.adding.addCue(asset, "voice", Math.round(playback.time))))()}
          onMusic={(asset) => act(() => now.current.adding.addMusic(asset))()}
          onAdd={(asset, track, volume) => act(() => now.current.adding.addCue(asset, track, Math.round(playback.time), undefined, volume))()}
        />
      )}
      {sheet === "settings" && clip && (
        <PieceSettings clip={clip} plan={plan} asset={data.assets.find((a) => a.id === clip.record.assetId)} aspect={content.aspect} onClose={() => setSheet(null)} />
      )}
      {sheet === "volumes" && <Volumes content={content} cues={cues} onSave={(patch) => saveContent.mutate({ id: content.id, patch }, { onError: (e) => toast({ text: String(e), tone: "error" }) })} onClose={() => setSheet(null)} />}
      {sheet === "format" && (
        <Dialog title="Format de la vidéo" onClose={() => setSheet(null)}>
          <Tabs<Aspect> label="Format" value={content.aspect} options={aspectLabel} onChange={(aspect) => act(() => adding.changeAspect(aspect))()} />
        </Dialog>
      )}
    </div>
  );
}

type Tool = [name: string, icon: Icon, run: () => void, disabled?: boolean];

/** Sans souris, rien ne dit ce que fait une icône : son nom reste écrit dessous. */
function Toolbar({ tools, onDone }: { tools: Tool[]; onDone?: () => void }): ReactNode {
  return (
    <div className="bench" role="toolbar" aria-label="Outils">
      {onDone && <button type="button" className="done" onClick={onDone}><X size={20} aria-hidden />Fini</button>}
      {tools.map(([name, Glyph, run, disabled]) => (
        <button key={name} type="button" disabled={disabled} onClick={run}>
          <Glyph size={20} aria-hidden />
          {name}
        </button>
      ))}
    </div>
  );
}
