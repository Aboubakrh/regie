import { useEffect, useRef, useState } from "react";
import { FilmStrip, Plus, Scissors } from "@phosphor-icons/react";
import { gateway } from "../../data/gateway";
import { useJobs, useMediaUrls, useRecords, useSave } from "../../data/hooks";
import { guessTrack, isPicture, placeScenes, positionBefore, totalDuration } from "../../domain/timeline";
import type { Asset, Content, Cue, Patch, Scene, Track } from "../../domain/types";
import { Button } from "../../ui/controls";
import { Empty, LoadError, Skeleton, useToast } from "../../ui/feedback";
import { usePatch } from "../usePatch";
import { useUndoableRemove } from "../useUndoableRemove";
import { Inspector } from "./Inspector";
import { LibraryPanel } from "./LibraryPanel";
import { usePlayback } from "./playback";
import { FileViewer, RenderStage, Stage } from "./Stage";
import { Timeline, type Selection } from "./Timeline";
import { useImport } from "./useImport";

export function Atelier({ content }: { content: Content }) {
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
  return <Workshop content={content} data={{ scenes: scenes.data, cues: cueRecords.data, assets: assetRecords.data }} />;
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
  return { placed, cues, assets, total: totalDuration(placed, cues) };
}

function Workshop({ content, data }: { content: Content; data: Data }) {
  const { placed, cues, assets, total } = montageOf(content, data);
  const urls = useMediaUrls();
  const jobs = useJobs().filter((j) => j.contentId === content.id);
  const playback = usePlayback(total);
  const toast = useToast();
  const [selection, setSelection] = useState<Selection>(null);
  const [viewing, setViewing] = useState<string | null>(null);
  const [renderHidden, setRenderHidden] = useState(false);
  const importer = useImport(content.id, urls);

  const saveScene = useSave("scene");
  const saveCue = useSave("cue");
  const patchScene = usePatch("scene");
  const patchCue = usePatch("cue");
  const removeScene = useUndoableRemove("scene");
  const removeCue = useUndoableRemove("cue");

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

  // Une vidéo tout juste assemblée s'ouvre d'elle-même.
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
      .then((created) => setSelection({ type: "scene", id: created.id }), report);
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
  const addCue = (assetId: string, track: Track, startMs: number) => {
    const asset = assets.find((a) => a.id === assetId);
    if (!asset?.hasAudio) return toast({ text: "Ce fichier n’a pas de son", tone: "error" });
    void saveCue
      .mutateAsync({
        id: null,
        patch: { title: asset.title, contentId: content.id, assetId, track, startMs, durationMs: asset.durationMs, volume: track === "music" ? 0.25 : 1 },
      })
      .then((created) => setSelection({ type: "cue", id: created.id }), report);
  };
  /** Le bouton « Utiliser » choisit la place la plus naturelle. */
  const use = (asset: Asset) => {
    if (asset.category === "audio") {
      const track = guessTrack(asset.title, cues);
      return addCue(asset.id, track, track === "sfx" ? Math.round(playback.time) : 0);
    }
    const target = scene ?? placed.find((p) => !p.asset);
    if (target) assign(target.scene.id, asset.id);
    else void addScene(placed.length, pictureOf(asset, false));
  };
  const deleteSelection = () => {
    if (scene) removeScene(scene.scene.id, `Plan ${scene.number}`);
    if (cue) removeCue(cue.id, cue.title);
    setSelection(null);
  };

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      const target = e.target as HTMLElement;
      if (target.closest("input, textarea, select, dialog, video, audio")) return;
      if (e.key === " ") {
        // Sur un bouton, Espace garde son rôle, sauf dans la ligne de temps.
        if (target.closest("button") && !target.closest(".timeline")) return;
        e.preventDefault();
        playback.toggle();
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
    <div className={`atelier ${importer.over ? "receiving" : ""}`} {...importer.dropZone}>
      <LibraryPanel
        content={content}
        assets={assets}
        used={new Set([...placed.map((p) => p.scene.assetId), ...cues.map((c) => c.assetId)])}
        jobs={jobs}
        uploads={importer.uploads}
        urls={urls}
        onImport={() => void importer.choose()}
        onUse={use}
        onView={(asset) => {
          playback.pause();
          setViewing(asset.id);
        }}
      />
      {render && !renderHidden ? (
        <RenderStage job={render} aspect={content.aspect} urls={urls} onHide={() => setRenderHidden(true)} />
      ) : viewed ? (
        <FileViewer key={viewed.hash} asset={viewed} aspect={content.aspect} urls={urls} onClose={() => setViewing(null)} />
      ) : placed.length === 0 ? (
        <NoScenes content={content} onAdd={() => void addScene(0)} />
      ) : (
        <Stage aspect={content.aspect} placed={placed} cues={cues} assets={assets} urls={urls} playback={playback} />
      )}
      <Inspector
        content={content}
        scene={scene}
        cue={cue}
        placed={placed}
        cues={cues}
        assets={assets}
        playback={playback}
        onAddAfter={() => scene && void addScene(scene.number)}
        onDuplicate={() => {
          if (!scene) return;
          const { id: _id, createdAt: _date, position: _position, ...copy } = scene.scene;
          void addScene(scene.number, copy);
        }}
        onDelete={deleteSelection}
        onClose={() => setSelection(null)}
      />
      <Timeline
        placed={placed}
        cues={cues}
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
          if (from !== before && from + 1 !== before) patchScene(id, { position: positionBefore(placed, before) });
        }}
        onResizeScene={(id, durationMs) => patchScene(id, { durationMs })}
        onAssign={assign}
        onAddScene={() => void addScene(placed.length)}
        onAddSceneWith={(id) => {
          const asset = assets.find((a) => a.id === id);
          if (asset && isPicture(asset)) void addScene(placed.length, pictureOf(asset, false));
        }}
        onAddCue={addCue}
        onMoveCue={(id, startMs) => patchCue(id, { startMs })}
      />
    </div>
  );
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
