import { useEffect, useRef, useState, type CSSProperties } from "react";
import { FilmStrip, Plus, Scissors } from "@phosphor-icons/react";
import { gateway } from "../../data/gateway";
import { useJobs, useMediaUrls, useRecords, useRemove, useSave, useVoiceSpans } from "../../data/hooks";
import { freeLane, guessTrack, isPicture, lanesOf, placeScenes, positionBefore, totalDuration } from "../../domain/timeline";
import type { Asset, Content, Cue, Lane, Patch, Scene, Track } from "../../domain/types";
import { Button } from "../../ui/controls";
import { Splitter, usePanel } from "../../ui/panels";
import { Empty, LoadError, Skeleton, useToast } from "../../ui/feedback";
import { FilmDialog } from "../filming/FilmDialog";
import { history } from "../history";
import { usePatch } from "../usePatch";
import { useUndoableRemove } from "../useUndoableRemove";
import { Inspector } from "./Inspector";
import { LibraryPanel } from "./LibraryPanel";
import { MusicDialog } from "./MusicDialog";
import { usePlayback } from "./playback";
import { FileViewer, RenderStage, Stage } from "./Stage";
import { Timeline, laneId, type Selection } from "./Timeline";
import { useImport } from "./useImport";

interface Props {
  content: Content;
  onRecord: () => void;
}

export function Atelier({ content, onRecord }: Props) {
  const scenes = useRecords("scene");
  const cueRecords = useRecords("cue");
  const assetRecords = useRecords("asset");
  const failed = [scenes, cueRecords, assetRecords].find((q) => q.isError);
  if (failed) {
    return <div className="view-body"><LoadError error={failed.error} retry={() => void failed.refetch()} /></div>;
  }
  if (!scenes.data || !cueRecords.data || !assetRecords.data) {
    return (
      <div className="atelier" role="status" aria-label="Chargement">
        <div className="library"><Skeleton height={34} /><Skeleton height={64} /><Skeleton height={64} /></div>
        <div className="viewer"><div className="viewer-space"><Skeleton width={220} height={390} /></div></div>
        <div className="inspector"><Skeleton height={34} /><Skeleton height={120} /></div>
      </div>
    );
  }
  return <Workshop content={content} onRecord={onRecord} data={{ scenes: scenes.data, cues: cueRecords.data, assets: assetRecords.data }} />;
}

interface Data {
  scenes: Scene[];
  cues: Cue[];
  assets: Asset[];
}

function montageOf(content: Content, data: Data) {
  const placed = placeScenes(content.id, data.scenes, data.assets);
  const cues = data.cues.filter((c) => c.contentId === content.id);
  const assets = data.assets.filter((a) => a.contentId === content.id);
  const models = data.assets.filter((a) => a.blend !== null).sort((a, b) => a.title.localeCompare(b.title, "fr"));
  return { placed, cues, assets, models, total: totalDuration(placed, cues) };
}

function Workshop({ content, data, onRecord }: Props & { data: Data }) {
  const { placed, cues, assets, models, total } = montageOf(content, data);
  const urls = useMediaUrls();
  const jobs = useJobs().filter((j) => j.contentId === content.id);
  const playback = usePlayback(total);
  const toast = useToast();
  const [selection, setSelection] = useState<Selection>(null);
  const [composing, setComposing] = useState(false);
  const [filming, setFilming] = useState<string | null>(null);
  const [viewing, setViewing] = useState<string | null>(null);
  const [renderHidden, setRenderHidden] = useState(false);
  const importer = useImport(content.id, urls);
  const voice = useVoiceSpans(content.id, cues, content.lanes);
  const [library, inspector, timeline] = [usePanel("library"), usePanel("inspector"), usePanel("timeline")];

  const saveScene = useSave("scene");
  const saveCue = useSave("cue");
  const patchScene = usePatch("scene");
  const patchCue = usePatch("cue");
  const patchContent = usePatch("content");
  const removeScene = useUndoableRemove("scene");
  const removeCue = useUndoableRemove("cue");
  const soundCues = useRemove("cue");
  const drawnScenes = useRemove("scene");
  useEffect(() => history.clear, [content.id]);

  const report = (e: unknown) => toast({ text: String(e), tone: "error" });
  const scene = selection?.type === "scene" ? placed.find((p) => p.scene.id === selection.id) : undefined;
  const cue = selection?.type === "cue" ? cues.find((c) => c.id === selection.id) : undefined;
  const viewed = assets.find((a) => a.id === viewing);
  const render = jobs.find((j) => j.kind === "render");
  const rendering = render !== undefined;
  useEffect(() => {
    if (rendering) playback.pause();
    else setRenderHidden(false);
  }, [rendering, playback]);

  // Une vidéo tout juste exportée s'ouvre d'elle-même.
  const lastRender = assets.filter((a) => a.origin === "render" && urls.has(a.hash)).map((a) => a.id).sort().at(-1);
  const shownRender = useRef(lastRender);
  const watched = useRef(false);
  useEffect(() => {
    if (rendering) watched.current = true;
    else if (watched.current && lastRender !== shownRender.current) {
      watched.current = false;
      setViewing(lastRender ?? null);
    }
    if (!watched.current) shownRender.current = lastRender;
  }, [rendering, lastRender]);

  const addScene = (before: number, extra: Patch<"scene"> = {}) =>
    saveScene
      .mutateAsync({ id: null, patch: { title: "Plan", contentId: content.id, position: positionBefore(placed, before), ...extra } })
      .then((created) => {
        history.add({ undo: () => drawnScenes.remove.mutateAsync(created.id), redo: () => drawnScenes.restore.mutateAsync(created.id) });
        setSelection({ type: "scene", id: created.id });
      }, report);
  const newCue = (patch: Patch<"cue">) =>
    saveCue.mutateAsync({ id: null, patch }).then((created) => {
      history.add({ undo: () => soundCues.remove.mutateAsync(created.id), redo: () => soundCues.restore.mutateAsync(created.id) });
      setSelection({ type: "cue", id: created.id });
      return created.id;
    }, report);
  /** Un plan qui n'a pas de texte prend la durée de sa vidéo. */
  const pictureOf = (asset: Asset, hasText: boolean): Patch<"scene"> => ({
    assetId: asset.id,
    state: "done",
    inMs: 0,
    ...(!hasText && asset.durationMs > 0 ? { durationMs: asset.durationMs } : {}),
  });
  const assign = (sceneId: string, assetId: string) => {
    const asset = assets.find((a) => a.id === assetId);
    const target = placed.find((p) => p.scene.id === sceneId);
    if (!asset || !target) return;
    if (!isPicture(asset)) return toast({ text: "Un plan attend une vidéo ou une image. Pose les sons sur les pistes du bas.", tone: "error" });
    patchScene(sceneId, pictureOf(asset, target.scene.narration !== ""));
  };
  const addCue = (assetId: string, track: Track, startMs: number, place?: { lane?: number; made?: Asset }) => {
    // Une musique tout juste composée n'est pas encore dans la liste.
    const asset = place?.made ?? assets.find((a) => a.id === assetId);
    if (!asset?.hasAudio) return void toast({ text: "Ce fichier n’a pas de son", tone: "error" });
    const settings: Patch<"cue"> = track === "music" ? underVoice(asset, startMs, total) : {};
    const lane = place?.lane ?? freeLane(cues, track, startMs, startMs + (settings.durationMs ?? asset.durationMs));
    return newCue({ title: asset.title, contentId: content.id, assetId, track, lane, startMs, durationMs: asset.durationMs, ...settings });
  };
  /** Deux musiques ensemble ne s'écoutent pas : la nouvelle prend la place de l'ancienne. */
  const addMusic = async (asset: Asset) => {
    const former = cues.filter((c) => c.track === "music" && c.lane === 0);
    await history.together(async () => {
      if (!(await addCue(asset.id, "music", 0, { lane: 0, made: asset }))) return;
      for (const { id } of former) {
        await soundCues.remove.mutateAsync(id).catch(report);
        history.add({ undo: () => soundCues.restore.mutateAsync(id), redo: () => soundCues.remove.mutateAsync(id) });
      }
    });
    if (former.length > 0) toast({ text: "La musique précédente a été remplacée", action: { label: "Annuler", run: () => void history.undo().catch(report) } });
  };
  /** Le bouton « Utiliser » choisit la place la plus naturelle. */
  const use = (asset: Asset) => {
    if (asset.category === "audio") {
      const track = guessTrack(asset.title, cues);
      return void addCue(asset.id, track, track === "sfx" ? Math.round(playback.time) : 0);
    }
    const target = scene ?? placed.find((p) => !p.asset);
    if (target) assign(target.scene.id, asset.id);
    else void addScene(placed.length, pictureOf(asset, false));
  };
  /** Le morceau de droite devient un nouvel élément, réglé comme l'original. */
  const split = () => {
    const time = Math.round(playback.time);
    if (scene) {
      const at = time - scene.start;
      if (at < 300 || scene.end - time < 300) return toast({ text: "Place d’abord le curseur à l’intérieur du plan choisi" });
      const { id: _id, createdAt: _date, position: _position, ...copy } = scene.scene;
      void history.together(async () => {
        await patchScene(scene.scene.id, { durationMs: at });
        await addScene(scene.number, { ...copy, narration: "", transition: "none", inMs: copy.inMs + (scene.asset?.category === "video" ? at : 0), durationMs: copy.durationMs - at });
      });
    } else if (cue) {
      const at = time - cue.startMs;
      if (at < 300 || cue.durationMs - at < 300) return toast({ text: "Place d’abord le curseur à l’intérieur du son choisi" });
      if (cue.repeat) return toast({ text: "Un son répété ne se coupe pas. Décoche « Répéter » d’abord." });
      const { id: _id, createdAt: _date, ...copy } = cue;
      void history.together(async () => {
        await patchCue(cue.id, { durationMs: at, fadeOutMs: 0 });
        await newCue({ ...copy, startMs: time, inMs: cue.inMs + at, durationMs: cue.durationMs - at, fadeInMs: 0 });
      });
    }
  };
  /** Le son quitte l'image et devient un morceau de la piste voix. */
  const detach = () => {
    const asset = scene?.asset;
    if (!scene || !asset) return;
    const { inMs, volume } = scene.scene;
    const durationMs = Math.min(scene.scene.durationMs, asset.durationMs - inMs);
    if (durationMs < 100) return toast({ text: "Ce passage n’a pas de son" });
    void history.together(async () => {
      await patchScene(scene.scene.id, { volume: 0 });
      await newCue({
        title: `Son du plan ${scene.number}`,
        contentId: content.id,
        assetId: asset.id,
        track: "voice",
        lane: freeLane(cues, "voice", scene.start, scene.start + durationMs),
        startMs: scene.start,
        inMs,
        durationMs,
        volume: volume || 1,
      });
    });
  };
  const transitionEverywhere = () => {
    if (!scene) return;
    const { transition, transitionMs, transitionAsset } = scene.scene;
    const others = placed.slice(1).filter((p) => p !== scene);
    void history.together(async () => {
      for (const p of others) await patchScene(p.scene.id, { transition, transitionMs, transitionAsset });
    });
    toast({ text: "Transition posée entre tous les plans", action: { label: "Annuler", run: () => void history.undo().catch(report) } });
  };
  const rows = lanesOf(content.lanes, cues);
  const lane = selection?.type === "lane" ? rows.find((l) => laneId(l) === selection.id) : undefined;
  /** `null` retire la piste. */
  const setLane = (target: Lane, change: Partial<Lane> | null) => {
    const others = content.lanes.filter((l) => laneId(l) !== laneId(target));
    void patchContent(content.id, { lanes: change ? [...others, { ...target, ...change }] : others });
    if (!change) setSelection(null);
  };
  const addLane = (track: Track) => {
    const index = rows.filter((l) => l.track === track).length;
    const added: Lane = { track, index, volume: 1, muted: false };
    void patchContent(content.id, { lanes: [...content.lanes, added] });
    setSelection({ type: "lane", id: laneId(added) });
  };
  const deleteSelection = () => {
    if (scene) removeScene(scene.scene.id, `Plan ${scene.number}`);
    if (cue) removeCue(cue.id, cue.title);
    if (scene || cue) setSelection(null);
  };

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      const target = e.target as HTMLElement;
      if (target.closest("input, textarea, select, dialog, video, audio, [role=separator]")) return;
      if ((e.ctrlKey || e.metaKey) && ["z", "y"].includes(e.key.toLowerCase())) {
        e.preventDefault();
        void (e.shiftKey || e.key.toLowerCase() === "y" ? history.redo() : history.undo()).catch(report);
      } else if (e.key === " ") {
        // Sur un bouton, Espace garde son rôle, sauf dans la ligne de temps.
        if (target.closest("button") && !target.closest(".timeline")) return;
        e.preventDefault();
        playback.toggle();
      } else if (e.key.toLowerCase() === "s" && !e.ctrlKey && !e.metaKey) {
        split();
      } else if (e.key === "Delete" || e.key === "Backspace") {
        if (selection) deleteSelection();
      } else if (e.key === "ArrowLeft" || e.key === "ArrowRight") {
        e.preventDefault();
        playback.seek(playback.time + (e.key === "ArrowLeft" ? -1 : 1) * (e.shiftKey ? 1000 : 1000 / 30));
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  });

  return (
    <div
      className={`atelier ${importer.over ? "receiving" : ""}`}
      style={{ "--library": `${library.open ? library.size : 0}px`, "--inspector": `${inspector.open ? inspector.size : 0}px`, "--timeline": `${timeline.size}px` } as CSSProperties}
      {...importer.dropZone}
    >
      {filming && <FilmDialog contentId={content.id} placed={placed} first={filming} onClose={() => setFilming(null)} />}
      {composing && (
        <MusicDialog
          contentId={content.id}
          total={total}
          urls={urls}
          onUse={(asset) => void addMusic(asset)}
          onClose={() => setComposing(false)}
        />
      )}
      {library.open && <LibraryPanel
        content={content}
        assets={assets}
        used={new Set([...placed.map((p) => p.scene.assetId), ...cues.map((c) => c.assetId)])}
        jobs={jobs}
        uploads={importer.uploads}
        urls={urls}
        onRecord={() => {
          playback.pause();
          onRecord();
        }}
        onCompose={() => {
          playback.pause();
          setComposing(true);
        }}
        onFilm={() => {
          playback.pause();
          // Le plan choisi, sinon le premier qui attend une image.
          const target = scene ?? placed.find((p) => !p.asset) ?? placed[0];
          if (target) setFilming(target.scene.id);
          else toast({ text: "Crée d’abord un plan : la vidéo filmée s’y placera", tone: "error" });
        }}
        onImport={() => void importer.choose()}
        onUse={use}
        onView={(asset) => {
          playback.pause();
          setViewing(asset.id);
        }}
      />}
      {library.open && <Splitter panel="library" />}
      {render && !renderHidden ? (
        <RenderStage job={render} aspect={content.aspect} urls={urls} onHide={() => setRenderHidden(true)} />
      ) : viewed ? (
        <FileViewer key={viewed.hash} asset={viewed} aspect={content.aspect} urls={urls} onClose={() => setViewing(null)} />
      ) : placed.length === 0 ? (
        <NoScenes content={content} onAdd={() => void addScene(0)} />
      ) : (
        <Stage content={content} placed={placed} cues={cues} assets={assets} models={models} voice={voice} urls={urls} playback={playback} />
      )}
      {inspector.open && <Splitter panel="inspector" />}
      {inspector.open && <Inspector
        content={content}
        scene={scene}
        cue={cue}
        lane={lane}
        asked={selection?.transition ? selection : null}
        models={models}
        onDetach={detach}
        onEverywhere={transitionEverywhere}
        onLane={setLane}
        placed={placed}
        cues={cues}
        assets={assets}
        total={total}
        playback={playback}
        onAddAfter={() => scene && void addScene(scene.number)}
        onDuplicate={() => {
          if (!scene) return;
          const { id: _id, createdAt: _date, position: _position, ...copy } = scene.scene;
          void addScene(scene.number, copy);
        }}
        onDelete={deleteSelection}
        onClose={() => setSelection(null)}
      />}
      <Splitter panel="timeline" />
      <Timeline
        placed={placed}
        cues={cues}
        lanes={content.lanes}
        onAddLane={addLane}
        onMute={(target) => setLane(target, { muted: !target.muted })}
        assets={assets}
        total={total}
        playback={playback}
        urls={urls}
        selection={selection}
        onSelect={(next) => {
          setViewing(null);
          setSelection(next);
        }}
        onMoveScene={(id, before) => {
          const from = placed.findIndex((p) => p.scene.id === id);
          if (from !== before && from + 1 !== before) void patchScene(id, { position: positionBefore(placed, before) });
        }}
        onTrimScene={(id, change) => void patchScene(id, change)}
        onAssign={assign}
        onAddScene={() => void addScene(placed.length)}
        onAddSceneWith={(id) => {
          const asset = assets.find((a) => a.id === id);
          if (asset && isPicture(asset)) void addScene(placed.length, pictureOf(asset, false));
        }}
        onAddCue={(assetId, track, startMs, lane) => void addCue(assetId, track, startMs, { lane })}
        onChangeCue={(id, change) => void patchCue(id, change)}
        onSplit={split}
        voice={voice}
      />
    </div>
  );
}

/** Une musique accompagne : discrète, sous la voix, jusqu'à la fin de la vidéo. */
function underVoice(asset: Asset, startMs: number, total: number): Patch<"cue"> {
  const left = total - startMs;
  const durationMs = left > 1000 ? left : asset.durationMs;
  return { volume: 0.35, duck: 0.6, fadeInMs: 0, fadeOutMs: 1500, durationMs, repeat: durationMs > asset.durationMs };
}

function NoScenes({ content, onAdd }: { content: Content; onAdd: () => void }) {
  const toast = useToast();
  const [busy, setBusy] = useState(false);
  const split = async () => {
    setBusy(true);
    try {
      await gateway.splitScript(content.id);
    } catch (e) {
      toast({ text: String(e), tone: "error" });
    }
    setBusy(false);
  };
  return (
    <div className="viewer">
      <Empty
        icon={FilmStrip}
        title="Pas encore de plans"
        text={
          content.script
            ? "Ton script peut être découpé en plans, avec une durée estimée pour chacun. Tu pourras tout ajuster."
            : "Écris le script dans l’onglet Texte pour le découper d’un coup, ou crée les plans un par un."
        }
      >
        <div className="buttons">
          {content.script && <Button variant="primary" icon={Scissors} disabled={busy} onClick={() => void split()}>Découper le script</Button>}
          <Button icon={Plus} onClick={onAdd}>Ajouter un plan vide</Button>
        </div>
      </Empty>
    </div>
  );
}
