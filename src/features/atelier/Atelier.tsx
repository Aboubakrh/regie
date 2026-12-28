import { useCallback, useEffect, useRef, useState, type CSSProperties } from "react";
import { BookmarkSimple, CaretLeft, CaretRight, FilmStrip, Plus, Scissors, Stamp } from "@phosphor-icons/react";
import { useQueryClient } from "@tanstack/react-query";
import { gateway } from "../../data/gateway";
import { recordsKey, useJobs, useMediaUrls, useRecords, useRemove, useSave, useVoiceSpans } from "../../data/hooks";
import { aspectRatio } from "../../domain/labels";
import { clipsOf, coverPlace, cuttable, keepAfter, pinMarker, placeMarkers, trimmedLayer, type Clip } from "../../domain/clips";
import { PLAIN, WHOLE, arrange, fitIn, repose, type Arrangement } from "../../domain/picture";
import { coverKind, coverTitle, freeLane, guessTrack, isAnimated, isPicture, laneOf, lanesOf, placeCover, placeScenes, plainLane, positionBefore, totalDuration, type CoverKind } from "../../domain/timeline";
import { refitLayer, refitScene } from "../../domain/formats";
import { fitText } from "../../domain/card";
import { settledAt, type Range } from "../../domain/passages";
import { fitCode } from "../../domain/code";
import { placeSound, suggestSounds, type Suggestion } from "../../domain/suggestions";
import type { Aspect, Asset, Content, Cue, Framing, Lane, Layer, Look, Marker, Patch, Scene, Track } from "../../domain/types";
import { Button, IconButton } from "../../ui/controls";
import { Splitter, usePanel } from "../../ui/panels";
import { Empty, LoadError, Skeleton, useToast } from "../../ui/feedback";
import { LaneDetails, OutputDetails } from "../audio/LaneDetails";
import { MixerView } from "../audio/MixerView";
import { Mixer, busId } from "../audio/engine";
import { FilmDialog } from "../filming/FilmDialog";
import { Adjustments } from "../image/Adjustments";
import { Looks } from "../image/Looks";
import { ScreenDialog } from "../screen/ScreenDialog";
import { history } from "../history";
import { SuggestDialog, type Picked } from "../shelf/SuggestDialog";
import { fetchInto } from "../shelf/useKeep";
import { setPreferences, usePreferences } from "../../ui/preferences";
import { usePatch } from "../usePatch";
import { useUndoableRemove } from "../useUndoableRemove";
import { FormatView } from "./FormatView";
import type { Subject } from "./FramingPad";
import { Inspector } from "./Inspector";
import { ARROW_CARD, TEXT_CARD, figurePatch, pace, CODE_CARD } from "./figures";
import { LayerHandles } from "./LayerHandles";
import { LayerSettings } from "./LayerSettings";
import { LibraryPanel } from "./LibraryPanel";
import { MarkerSettings } from "./MarkerSettings";
import { MusicDialog } from "./MusicDialog";
import { crossingMs } from "./crossing";
import type { Probe } from "./Picture";
import { SpeechPanel } from "./SpeechPanel";
import { usePlayback, usePlaybackValue } from "./playback";
import { FileViewer, RenderStage, Stage } from "./Stage";
import { Timeline, laneId, type Selection } from "./Timeline";
import { SaveTemplate, UseTemplate } from "./TemplateDialogs";
import { toolFor, type Tool } from "./Tools";
import { useCut } from "./useCut";
import { useImport } from "./useImport";

/** Quatre façons de travailler sur la même ligne de temps. */
export type Page = "atelier" | "speech" | "image" | "sound";

interface Props {
  content: Content;
  page: Page;
  onPage: (page: Page) => void;
  onRecord: () => void;
  /** Plan à montrer, demandé depuis l’export. */
  asked: { id: string } | null;
  onShown: () => void;
}

export function Atelier(props: Props) {
  const scenes = useRecords("scene");
  const cueRecords = useRecords("cue");
  const assetRecords = useRecords("asset");
  const layers = useRecords("layer");
  const failed = [scenes, cueRecords, assetRecords, layers].find((q) => q.isError);
  if (failed) {
    return <div className="view-body"><LoadError error={failed.error} retry={() => void failed.refetch()} /></div>;
  }
  if (!scenes.data || !cueRecords.data || !assetRecords.data || !layers.data) {
    return (
      <div className="atelier" role="status" aria-label="Chargement">
        <div className="library"><Skeleton height={34} /><Skeleton height={64} /><Skeleton height={64} /></div>
        <div className="viewer"><div className="viewer-space"><Skeleton width={220} height={390} /></div></div>
        <div className="inspector"><Skeleton height={34} /><Skeleton height={120} /></div>
      </div>
    );
  }
  return <Workshop {...props} data={{ scenes: scenes.data, cues: cueRecords.data, assets: assetRecords.data, layers: layers.data }} />;
}

interface Data {
  scenes: Scene[];
  cues: Cue[];
  assets: Asset[];
  layers: Layer[];
}

function montageOf(content: Content, data: Data) {
  const placed = placeScenes(content.id, data.scenes, data.assets);
  const cues = data.cues.filter((c) => c.contentId === content.id);
  const assets = data.assets.filter((a) => a.contentId === content.id);
  const models = data.assets.filter((a) => a.blend !== null).sort((a, b) => a.title.localeCompare(b.title, "fr"));
  const layers = data.layers.filter((l) => l.contentId === content.id);
  const tables = data.assets.filter((a) => a.contentId === null && /\.cube$/i.test(a.title)).sort((a, b) => a.title.localeCompare(b.title, "fr"));
  return { placed, cues, assets, models, layers, tables, total: totalDuration(placed, cues) };
}

/** Un réglage en cours de geste : visible tout de suite, enregistré au relâchement. */
type Draft = { kind: "scene"; id: string; change: Patch<"scene"> } | { kind: "layer"; id: string; change: Patch<"layer"> };

function Workshop({ content, data, page, onPage, onRecord, asked, onShown }: Props & { data: Data }) {
  const { placed, cues, assets, models, layers, tables, total } = montageOf(content, data);
  const urls = useMediaUrls();
  const jobs = useJobs().filter((j) => j.contentId === content.id);
  const playback = usePlayback(total);
  const toast = useToast();
  const [selection, setSelection] = useState<Selection>(null);
  const [tool, setTool] = useState<Tool>("select");
  const [whole, setWhole] = useState(0);
  const copied = useRef<Clip | null>(null);
  const { magnet } = usePreferences();
  const { cut, extract } = useCut(content.id);
  const clips = clipsOf(placed, cues, layers, assets);
  /** À leur place dans le montage, même ceux qui suivent un bloc. */
  const markers = placeMarkers(content.markers, clips);
  const [templating, setTemplating] = useState<"save" | "use" | null>(null);
  const [composing, setComposing] = useState(false);
  const [suggestions, setSuggestions] = useState<Suggestion[] | null>(null);
  const client = useQueryClient();
  const [filming, setFilming] = useState<string | null>(null);
  const [viewing, setViewing] = useState<string | null>(null);
  const [renderHidden, setRenderHidden] = useState(false);
  const [capturing, setCapturing] = useState(false);
  const [draft, setDraft] = useState<Draft | null>(null);
  const [laneDraft, setLaneDraft] = useState<Lane | null>(null);
  const [comparing, setComparing] = useState(false);
  const [strip, setStrip] = useState(busId("voice", 0));
  const [solo, setSolo] = useState<ReadonlySet<string>>(new Set());
  const [mixer] = useState(() => new Mixer());
  const probe = useRef<Probe>(null);
  const importer = useImport(content.id, urls);
  const voice = useVoiceSpans(content.id, cues, content.lanes);
  const [library, inspector, timeline, speech] = [usePanel("library"), usePanel("inspector"), usePanel("timeline"), usePanel("speech")];

  const saveScene = useSave("scene");
  const saveCue = useSave("cue");
  const patchScene = usePatch("scene");
  const patchCue = usePatch("cue");
  const patchContent = usePatch("content");
  const saveLayer = useSave("layer");
  const patchLayer = usePatch("layer");
  const removeLayer = useUndoableRemove("layer");
  const drawnLayers = useRemove("layer");
  const removeScene = useUndoableRemove("scene");
  const removeCue = useUndoableRemove("cue");
  const soundCues = useRemove("cue");
  const drawnScenes = useRemove("scene");
  useEffect(() => history.clear, [content.id]);

  const report = (e: unknown) => toast({ text: String(e), tone: "error" });
  const scene = selection?.type === "scene" ? placed.find((p) => p.scene.id === selection.id) : undefined;
  const cue = selection?.type === "cue" ? cues.find((c) => c.id === selection.id) : undefined;
  const layer = selection?.type === "layer" ? layers.find((l) => l.id === selection.id) : undefined;
  const marker = selection?.type === "marker" ? markers.find((m) => m.id === selection.id) : undefined;
  useEffect(() => {
    const wanted = asked && placed.find((p) => p.scene.id === asked.id);
    if (!asked) return;
    onShown();
    if (!wanted) return;
    playback.pause();
    playback.seek(wanted.start);
    setSelection({ type: "scene", id: asked.id });
  }, [asked]);
  /** Format regardé, quand ce n’est pas celui de la vidéo. */
  const [seen, setSeen] = useState<Aspect>(content.aspect);
  useEffect(() => setSeen(content.aspect), [content.aspect]);
  const elsewhere = seen !== content.aspect;
  const frame = { w: aspectRatio[content.aspect], h: 1 };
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

  // Le son passe par la table de mixage, réveillée par le bouton Lire.
  useEffect(() => {
    playback.wake = () => mixer.resume();
    return () => mixer.close();
  }, [mixer, playback]);
  const lanes = laneDraft ? [...content.lanes.filter((l) => laneId(l) !== laneId(laneDraft)), laneDraft] : content.lanes;
  useEffect(() => mixer.configure({ lanes, masterVolume: content.masterVolume }, solo));

  /** Garde le brouillon à l'écran jusqu'à ce que la valeur soit enregistrée. */
  const commit = (next: Draft) => {
    setDraft(next);
    const saved = next.kind === "scene" ? patchScene(next.id, next.change) : patchLayer(next.id, next.change);
    void saved.then(() => setDraft((now) => (now === next ? null : now)));
  };
  const current = usePlaybackValue(playback, (p) => Math.max(0, placed.findIndex((s) => p.time < s.end)));
  /** Ce que règle la page Image : le calque ou le plan choisi, sinon le plan affiché. */
  const target = layer ? { kind: "layer" as const, id: layer.id, name: coverTitle(layer), asset: assets.find((a) => a.id === layer.assetId) } : ((p) => p && { kind: "scene" as const, id: p.scene.id, name: `Plan ${p.number}`, asset: p.asset })(scene ?? placed[current]);
  const targetId = target?.id;
  useEffect(() => setComparing(false), [targetId, page]);
  useEffect(() => {
    // On règle ce qu'on voit : le curseur rejoint le plan ou le calque choisi.
    if (page !== "image") return;
    if (scene && (playback.time < scene.start || playback.time >= scene.end)) playback.seek(Math.min(scene.start + crossingMs(scene), scene.end - 1));
    if (layer && (playback.time < layer.startMs || playback.time >= layer.startMs + layer.durationMs)) playback.seek(layer.startMs + layer.durationMs / 2);
  }, [page, targetId]);
  const original = comparing && target ? ({ kind: target.kind, id: target.id, change: { grade: PLAIN, effects: [] } } as Draft) : null;
  const applied = <T extends { id: string }>(kind: Draft["kind"], record: T): T =>
    [draft, original].reduce((all, d) => (d?.kind === kind && d.id === record.id ? { ...all, ...d.change } : all), record);
  const shownPlaced = draft || original ? placed.map((p) => ({ ...p, scene: applied("scene", p.scene) })) : placed;
  const shownLayers = draft || original ? layers.map((l) => applied("layer", l)) : layers;
  const drafted = draft && target && draft.id === target.id ? draft.change : {};
  const looked = layer ?? scene?.scene ?? placed[current]?.scene;
  const look: Look | null = target?.asset && isPicture(target.asset) && looked ? { grade: looked.grade, effects: looked.effects, ...drafted } : null;
  const lookDraft = (change: Partial<Look>) => target && setDraft({ kind: target.kind, id: target.id, change } as Draft);
  const lookSave = (change: Partial<Look>) => target && commit({ kind: target.kind, id: target.id, change } as Draft);
  const lookEverywhere = () => {
    if (!look) return;
    void history.together(async () => {
      for (const p of placed) if (p.scene.id !== targetId && isPicture(p.asset)) await patchScene(p.scene.id, { grade: look.grade, effects: look.effects });
    });
    toast({ text: "Réglages appliqués à tous les plans", action: { label: "Annuler", run: () => void history.undo().catch(report) } });
  };
  const show = useCallback<Probe>((picture) => probe.current?.(picture), []);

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
  const newLayer = (patch: Patch<"layer">) =>
    saveLayer.mutateAsync({ id: null, patch }).then((created) => {
      history.add({ undo: () => drawnLayers.remove.mutateAsync(created.id), redo: () => drawnLayers.restore.mutateAsync(created.id) });
      setSelection({ type: "layer", id: created.id });
    }, report);
  const addLayer = (asset: Asset, startMs: number, lane?: number) => {
    if (!isPicture(asset)) return toast({ text: "Un calque attend une image ou une vidéo", tone: "error" });
    const left = total - startMs;
    const natural = asset.category === "video" ? asset.durationMs : 4000;
    const durationMs = Math.max(500, left > 500 ? Math.min(natural, left) : natural);
    void addCover(lane, "media", {
      title: asset.title,
      assetId: asset.id,
      startMs,
      durationMs,
      volume: asset.hasAudio ? 1 : 0,
      repeat: isAnimated(asset),
      ...fitIn({ w: asset.width, h: asset.height }, frame, 0.6),
    });
  };
  /** Sans piste demandée, l'élément rejoint ses semblables. */
  const addCover = async (lane: number | undefined, kind: CoverKind, patch: Patch<"layer"> & { startMs: number; durationMs: number }) => {
    const { startMs, durationMs } = patch;
    const place = lane === undefined ? placeCover(layers, kind, startMs, startMs + durationMs) : { lane, shift: false };
    await history.together(async () => {
      if (place.shift) for (const l of layers) if (l.lane >= place.lane) await patchLayer(l.id, { lane: l.lane + 1 });
      await newLayer({ contentId: content.id, lane: place.lane, ...patch });
    });
    // Juste après son arrivée : à sa première image, il est encore invisible.
    const seen = startMs + Math.min(durationMs / 2, (patch.motionMs ?? 300) + 100);
    if (playback.time < seen || playback.time >= startMs + durationMs) playback.seek(seen);
  };
  const addCard = async (kind: "text" | "drawing" | "code") => {
    playback.pause();
    const startMs = Math.round(playback.time >= total ? Math.max(0, total - 3000) : playback.time);
    const left = total - startMs;
    const wanted = kind === "code" ? 9000 : 3000;
    const durationMs = left > 500 ? Math.min(wanted, left) : wanted;
    const base = { startMs, durationMs, exit: "fade" as const };
    if (kind === "code") {
      const { size, ...place } = fitCode(CODE_CARD.code!, CODE_CARD.text, frame);
      return addCover(undefined, kind, { ...base, title: "Code", card: { ...CODE_CARD, size }, ...place });
    }
    if (kind === "drawing") return addCover(undefined, kind, { ...base, title: "Dessin", entrance: "write", motionMs: pace(ARROW_CARD, "write", durationMs), ...figurePatch(ARROW_CARD, "arrow", frame) });
    return addCover(undefined, kind, { ...base, title: "Texte", y: 0.3, entrance: "words", motionMs: pace(TEXT_CARD, "words", durationMs), ...(await fitText(TEXT_CARD, frame)) });
  };
  /** Sur un élément animé, le geste règle le point sous le curseur de lecture. */
  const pose = (target: Layer, change: Patch<"layer">, done: boolean) => {
    const next: Draft = { kind: "layer", id: target.id, change: repose(target, playback.time, change) };
    if (done) commit(next);
    else setDraft(next);
  };
  const arrangeLayer = (kind: Arrangement) => {
    if (!layer) return;
    const place = arrange(kind, frame);
    void history.together(async () => {
      await patchLayer(layer.id, { ...place.layer, rotation: 0, moves: [] });
      for (const p of placed) if (p.start < layer.startMs + layer.durationMs && p.end > layer.startMs) await patchScene(p.scene.id, { area: kind === "full" ? WHOLE : place.scene });
    });
  };
  /** Un plan qui n'a pas de texte prend la durée de sa vidéo. */
  const pictureOf = (asset: Asset, hasText: boolean): Patch<"scene"> => ({
    assetId: asset.id,
    state: "done",
    inMs: 0,
    ...(!hasText && asset.category === "video" && asset.durationMs > 0 ? { durationMs: asset.durationMs } : {}),
    speed: 1,
    framing: [],
  });
  /** Fichier que désigne un glisser-déposer. Ce qui vient d'ailleurs est d'abord copié dans la vidéo. */
  const obtain = async (reference: string, then: (asset: Asset) => unknown) => {
    const known = assets.find((a) => a.id === reference);
    if (known) return void then(known);
    if (!reference.includes("/")) return;
    try {
      const made = await fetchInto(content.id, reference);
      await client.invalidateQueries({ queryKey: recordsKey("asset") });
      then(made);
    } catch (e) {
      report(e);
    }
  };
  const assign = (sceneId: string, asset: Asset) => {
    const target = placed.find((p) => p.scene.id === sceneId);
    if (!target) return;
    if (!isPicture(asset)) return toast({ text: "Un plan attend une vidéo ou une image. Pose les sons sur les pistes du bas.", tone: "error" });
    patchScene(sceneId, pictureOf(asset, target.scene.narration !== ""));
  };
  const addCue = (asset: Asset, track: Track, startMs: number, wanted?: number, volume?: number) => {
    if (!asset.hasAudio) return void toast({ text: "Ce fichier n’a pas de son", tone: "error" });
    const settings: Patch<"cue"> = track === "music" ? underVoice(asset, startMs, total) : volume === undefined ? {} : { volume };
    const lane = wanted ?? freeLane(cues, track, startMs, startMs + (settings.durationMs ?? asset.durationMs));
    return newCue({ title: asset.title, contentId: content.id, assetId: asset.id, track, lane, startMs, durationMs: asset.durationMs, ...settings });
  };
  /** Deux musiques ensemble ne s'écoutent pas : la nouvelle prend la place de l'ancienne. */
  const addMusic = async (asset: Asset) => {
    const former = cues.filter((c) => c.track === "music" && c.lane === 0);
    await history.together(async () => {
      if (!(await addCue(asset, "music", 0, 0))) return;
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
      return void addCue(asset, track, track === "sfx" ? Math.round(playback.time) : 0);
    }
    const target = scene ?? placed.find((p) => !p.asset);
    if (target) assign(target.scene.id, asset);
    else void addScene(placed.length, pictureOf(asset, false));
  };
  /** Place un bruitage, un fichier commun ou un résultat en ligne. */
  const take = (reference: string, overlay: boolean) =>
    obtain(reference, (asset) => {
      if (overlay) return addLayer(asset, Math.round(playback.time));
      if (asset.category !== "audio") return use(asset);
      // Une bibliothèque range des bruitages et des musiques, jamais ta voix.
      const effect = reference.startsWith("bruit/");
      const music = !effect && (guessTrack(asset.title, cues) === "music" || asset.durationMs > 45_000);
      return addCue(asset, music ? "music" : "sfx", music ? 0 : Math.round(playback.time), undefined, effect ? 0.5 : undefined);
    });
  const suggest = () => {
    playback.pause();
    const found = suggestSounds(placed, layers, cues, crossingMs);
    if (found.length === 0) return toast({ text: "Rien à proposer : ajoute une transition, un texte ou un dessin, ou retire un bruitage déjà posé." });
    setSuggestions(found);
  };
  const placeSounds = async (picked: Picked[]) => {
    try {
      const made = new Map<string, Asset>();
      for (const { effect } of picked) if (!made.has(effect.id)) made.set(effect.id, await gateway.takeEffect(content.id, effect.id));
      await client.invalidateQueries({ queryKey: recordsKey("asset") });
      await history.together(async () => {
        // `cues` ne voit pas encore les sons qui viennent d'être posés.
        const busy: Pick<Cue, "track" | "lane" | "startMs" | "durationMs">[] = [...cues];
        for (const { suggestion, effect, volume } of picked) {
          const asset = made.get(effect.id)!;
          const times = placeSound(suggestion, effect);
          const where = { ...times, track: "sfx" as const, lane: freeLane(busy, "sfx", times.startMs, times.startMs + times.durationMs) };
          if (await newCue({ title: asset.title, contentId: content.id, assetId: asset.id, volume, ...where })) busy.push(where);
        }
      });
      setSelection(null);
      toast({ text: picked.length > 1 ? `${picked.length} sons placés` : "Son placé", action: { label: "Annuler", run: () => void history.undo().catch(report) } });
    } catch (e) {
      report(e);
    }
  };
  const chosenClip = clips.find((c) => c.type === selection?.type && c.id === selection.id);
  /** Ce que visent les outils au curseur : le bloc choisi s'il y est, sinon le plan affiché. */
  const aimed = (time: number) => [chosenClip, ...clips.filter((c) => c.type === "scene")].find((c) => c && cuttable(c, time));
  const nothing = () => toast({ text: "Place d’abord le curseur à l’intérieur d’un bloc" });
  const split = async (everywhere: boolean) => {
    const time = Math.round(playback.time);
    const target = aimed(time);
    if (!target && !(everywhere && clips.some((c) => cuttable(c, time)))) return nothing();
    const made = await cut(time, (c) => everywhere || c.id === target?.id);
    if (made && !everywhere) setSelection(made);
  };
  const changeAspect = (aspect: Aspect) => {
    const from = content.aspect;
    void history.together(async () => {
      for (const p of placed) {
        const change = refitScene(p.scene, from, aspect);
        if (change.area) await patchScene(p.scene.id, change);
      }
      for (const l of layers) await patchLayer(l.id, refitLayer(l, from, aspect));
      await patchContent(content.id, { aspect });
    });
  };
  const follow = async (subject: Subject, everywhere: boolean) => {
    playback.pause();
    const targets = placed.filter((p) => p.asset?.category === "video" && (everywhere || p.scene.id === scene?.scene.id));
    const found: [string, Framing[]][] = [];
    let trouble: unknown = null;
    // Un plan où il n'y a rien à suivre garde son cadrage.
    for (const p of targets) await gateway.follow(p.scene.id, subject).then((framing) => found.push([p.scene.id, framing]), (e) => (trouble = e));
    if (found.length === 0) return report(trouble ?? "Aucune vidéo à regarder");
    await history.together(async () => {
      for (const [id, framing] of found) await patchScene(id, { framing });
    });
    toast({ text: everywhere ? `Cadrage posé sur ${found.length} plan${found.length > 1 ? "s" : ""} sur ${targets.length}` : "Cadrage posé. Chaque point reste modifiable.", action: { label: "Annuler", run: () => void history.undo().catch(report) } });
  };
  const removePassages = async (wanted: Range[]) => {
    playback.pause();
    const gone = await extract(wanted);
    if (gone.length === 0) return;
    setSelection(null);
    playback.seek(settledAt(Math.max(playback.time, gone[0].from), gone));
    const saved = gone.reduce((sum, r) => sum + r.to - r.from, 0);
    toast({ text: `${gone.length > 1 ? `${gone.length} passages retirés` : "Passage retiré"}, ${(saved / 1000).toFixed(1).replace(".", ",")} s de moins`, action: { label: "Annuler", run: () => void history.undo().catch(report) } });
  };
  const patchClip = (clip: Clip, change: ReturnType<typeof keepAfter>) => (clip.type === "scene" ? patchScene(clip.id, change) : clip.type === "cue" ? patchCue(clip.id, change) : patchLayer(clip.id, change));
  /** Garde ce qui est après ou avant le curseur. */
  const keep = (side: "after" | "before") => {
    const time = Math.round(playback.time);
    const clip = aimed(time);
    if (!clip) return nothing();
    void patchClip(clip, side === "after" ? keepAfter(clip, time) : { durationMs: Math.round(time - clip.start) });
    // Les plans suivants se recollent : le curseur reste sur la même image.
    if (side === "after" && clip.type === "scene") playback.seek(clip.start);
  };
  const slip = (type: Clip["type"], id: string, inMs: number, done: boolean) => {
    if (type === "cue") return void (done && patchCue(id, { inMs }));
    const next = { kind: type, id, change: { inMs } } as Draft;
    if (done) commit(next);
    else setDraft(next);
  };
  /** Pose une copie : un plan après `after`, le reste à cet instant, sur sa piste si elle est libre. */
  const putCopy = (clip: Clip, startMs: number, after: number) => {
    const durationMs = clip.end - clip.start;
    if (clip.type === "scene") {
      const { id: _id, createdAt: _date, position: _position, ...copy } = clip.record;
      return void addScene(after, copy);
    }
    const { id: _id, createdAt: _date, ...copy } = clip.record;
    const free = !clips.some((c) => c.place === clip.place && c.start < startMs + durationMs && startMs < c.end);
    if (clip.type === "cue") return void newCue({ ...(copy as Omit<Cue, "id" | "createdAt">), startMs, lane: free ? clip.record.lane : freeLane(cues, clip.record.track, startMs, startMs + durationMs) });
    const { lane, ...rest } = copy as Omit<Layer, "id" | "createdAt">;
    void addCover(free && clip.place === coverPlace(lane) ? lane : undefined, coverKind(clip.record), { ...rest, startMs });
  };
  const duplicate = () => chosenClip && putCopy(chosenClip, chosenClip.end, scene?.number ?? placed.length);
  const paste = () => copied.current && putCopy(copied.current, Math.round(playback.time), Math.min(placed.length, current + 1));
  const nameOf = (id: string) => {
    const clip = clips.find((c) => c.id === id);
    if (!clip) return null;
    return clip.type === "scene" ? `le plan ${placed.findIndex((p) => p.scene.id === id) + 1}` : `« ${clip.type === "cue" ? clip.record.title : coverTitle(clip.record)} »`;
  };
  /** Le son quitte l'image et devient un morceau de la piste voix. */
  const detach = () => {
    const asset = scene?.asset;
    if (!scene || !asset) return;
    if (scene.scene.speed !== 1) return toast({ text: "Remets d’abord la vitesse du plan à « Normale » : le son détaché ne serait plus calé" });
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
    if (!change) setSelection(null);
    return patchContent(content.id, { lanes: change ? [...others, { ...target, ...change }] : others });
  };
  const addLane = (track: Track) => {
    const index = rows.filter((l) => l.track === track).length;
    const added = plainLane(track, index);
    void patchContent(content.id, { lanes: [...content.lanes, added] });
    setSelection({ type: "lane", id: laneId(added) });
  };
  const saveMarkers = (all: Marker[]) => patchContent(content.id, { markers: all.sort((a, b) => a.startMs - b.startMs) });
  /** `change` compte dans le montage. */
  const changeMarker = (id: string, change: Partial<Marker>) => {
    const shown = markers.find((m) => m.id === id);
    if (!shown) return;
    const timed = "startMs" in change || "durationMs" in change;
    const next = pinMarker({ ...shown, ...change }, clips.find((c) => c.id === shown.on));
    void saveMarkers(content.markers.map((m) => (m.id !== id ? m : timed ? next : { ...m, ...change })));
  };
  /** Sur un bloc, le repère le suivra. */
  const placeMarker = (startMs: number, durationMs: number, clip: Clip | undefined, quiet: boolean) => {
    const near = markers.find((m) => m.on === (clip?.id ?? "") && Math.abs(m.startMs - startMs) < 100);
    if (near && durationMs === 0) return setSelection({ type: "marker", id: near.id });
    const taken = new Set(markers.map((m) => m.title));
    let n = 1;
    while (taken.has(`Repère ${n}`)) n++;
    const added = pinMarker({ id: crypto.randomUUID(), title: `Repère ${n}`, startMs, durationMs, on: "" }, clip);
    void saveMarkers([...content.markers, added]);
    if (!quiet) setSelection({ type: "marker", id: added.id });
  };
  const addMarker = () => {
    const time = Math.round(playback.time);
    // En lecture, on pose des repères sans s'arrêter ni changer de volet.
    placeMarker(time, 0, clips.find((c) => c.id === selection?.id && c.start <= time && time < c.end), playback.playing);
  };
  /** Va au repère d'avant (-1) ou d'après (1). */
  const jump = (way: 1 | -1) => {
    const next = way > 0 ? markers.filter((m) => m.startMs > playback.time + 20).sort((a, b) => a.startMs - b.startMs)[0] : markers.filter((m) => m.startMs < playback.time - 20).sort((a, b) => b.startMs - a.startMs)[0];
    if (next) playback.seek(next.startMs);
  };
  /** Pages où l’on règle le bloc choisi. */
  const edits = page === "atelier" || page === "speech";
  const strips = [laneOf(content.lanes, "film", 0), ...rows];
  const shownStrips = strips.map((l) => (laneDraft && laneId(l) === laneId(laneDraft) ? laneDraft : l));
  const chosen = shownStrips.find((l) => laneId(l) === strip);
  const deleteSelection = () => {
    if (scene) removeScene(scene.scene.id, `Plan ${scene.number}`);
    if (cue) removeCue(cue.id, cue.title);
    if (layer) removeLayer(layer.id, coverTitle(layer));
    if (marker) void saveMarkers(content.markers.filter((m) => m.id !== marker.id));
    if (scene || cue || layer || marker) setSelection(null);
  };

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      const target = e.target as HTMLElement;
      if (target.closest("input, textarea, select, dialog, video, audio, [role=separator], [role=slider]")) return;
      if ((e.ctrlKey || e.metaKey) && ["z", "y"].includes(e.key.toLowerCase())) {
        e.preventDefault();
        void (e.shiftKey || e.key.toLowerCase() === "y" ? history.redo() : history.undo()).catch(report);
      } else if (e.key === " ") {
        // Sur un bouton, Espace garde son rôle, sauf dans la ligne de temps.
        if (target.closest("button") && !target.closest(".timeline")) return;
        e.preventDefault();
        playback.toggle();
      } else if ((e.ctrlKey || e.metaKey) && ["c", "d", "v"].includes(e.key.toLowerCase())) {
        const key = e.key.toLowerCase();
        // Du texte sélectionné se copie normalement.
        if (key === "c" && (!chosenClip || String(window.getSelection()))) return;
        if (key === "v" && !copied.current) return;
        e.preventDefault();
        if (key === "c") copied.current = chosenClip ?? null;
        else if (key === "d") duplicate();
        else paste();
      } else if (e.ctrlKey || e.metaKey || e.altKey) {
        return;
      } else if (e.key.toLowerCase() === "s") {
        split(e.shiftKey);
      } else if (e.key === "Escape" && tool !== "select") {
        setTool("select");
      } else if (toolFor(e.key) && placed.length > 0) {
        setTool(toolFor(e.key)!);
      } else if (e.key.toLowerCase() === "q" || e.key.toLowerCase() === "w") {
        keep(e.key.toLowerCase() === "q" ? "after" : "before");
      } else if (e.key.toLowerCase() === "n") {
        setPreferences({ magnet: !magnet });
      } else if (e.key.toLowerCase() === "f") {
        setWhole((n) => n + 1);
      } else if (e.key.toLowerCase() === "t" && !e.ctrlKey && !e.metaKey && !e.altKey && page === "atelier" && placed.length > 0) {
        e.preventDefault();
        void addCard("text");
      } else if (e.key.toLowerCase() === "m" && !e.ctrlKey && !e.metaKey && !e.altKey && placed.length > 0) {
        addMarker();
      } else if (e.key === "PageUp" || e.key === "PageDown") {
        e.preventDefault();
        jump(e.key === "PageDown" ? 1 : -1);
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
      className={`atelier page-${page} ${importer.over ? "receiving" : ""}`}
      style={{ "--library": `${library.open ? library.size : 0}px`, "--inspector": `${inspector.open ? inspector.size : 0}px`, "--speech": `${speech.size}px`, "--timeline": `${timeline.size}px` } as CSSProperties}
      {...importer.dropZone}
    >
      {filming && <FilmDialog contentId={content.id} placed={placed} first={filming} onClose={() => setFilming(null)} />}
      {templating === "save" && <SaveTemplate content={content} placed={placed} urls={urls} onClose={() => setTemplating(null)} />}
      {templating === "use" && <UseTemplate content={content} filled={placed.length > 0} onClose={() => setTemplating(null)} />}
      {composing && (
        <MusicDialog
          contentId={content.id}
          total={total}
          urls={urls}
          onUse={(asset) => void addMusic(asset)}
          onClose={() => setComposing(false)}
        />
      )}
      {suggestions && (
        <SuggestDialog suggestions={suggestions} urls={urls} onPlace={placeSounds} onShow={(ms) => playback.seek(ms)} onClose={() => setSuggestions(null)} />
      )}
      {capturing && (
        <ScreenDialog contentId={content.id} target={scene ? { id: scene.scene.id, number: scene.number, filled: scene.asset !== undefined } : null} onClose={() => setCapturing(false)} />
      )}
      {page === "image" && library.open && look && <Looks look={look} asset={target?.asset} tables={tables} urls={urls} onDraft={lookDraft} onSave={lookSave} />}
      {page === "image" && library.open && !look && <section className="library" />}
      {page === "sound" && (
        <MixerView
          content={content}
          lanes={shownStrips}
          mixer={mixer}
          playback={playback}
          selected={strip}
          solo={solo}
          onSelect={setStrip}
          onLane={(target, change) => void setLane(target, change)}
          onMaster={(masterVolume) => void patchContent(content.id, { masterVolume })}
          onSolo={(id) => setSolo(new Set(solo.has(id) ? [...solo].filter((s) => s !== id) : [...solo, id]))}
        />
      )}
      {page === "atelier" && library.open && <LibraryPanel
        content={content}
        assets={assets}
        used={new Set([...placed.map((p) => p.scene.assetId), ...cues.map((c) => c.assetId), ...layers.map((l) => l.assetId)])}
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
        onScreen={() => {
          playback.pause();
          setCapturing(true);
        }}
        onOverlay={(asset) => addLayer(asset, Math.round(playback.time))}
        onImport={() => void importer.choose()}
        onUse={use}
        onTake={take}
        onSuggest={suggest}
        onView={(asset) => {
          playback.pause();
          setViewing(asset.id);
        }}
      />}
      {page === "speech" && <SpeechPanel content={content} clips={clips} assets={assets} playback={playback} onRemove={removePassages} />}
      {page === "speech" && <Splitter panel="speech" />}
      {library.open && (page === "atelier" || page === "image") && <Splitter panel="library" />}
      {render && !renderHidden ? (
        <RenderStage job={render} aspect={content.aspect} urls={urls} onHide={() => setRenderHidden(true)} />
      ) : viewed ? (
        <FileViewer key={viewed.hash} asset={viewed} aspect={content.aspect} urls={urls} onClose={() => setViewing(null)} />
      ) : placed.length === 0 ? (
        <NoScenes content={content} onTemplate={() => setTemplating("use")} onAdd={() => void addScene(0)} />
      ) : (
        <Stage
          content={elsewhere ? { ...content, aspect: seen } : content}
          placed={elsewhere ? shownPlaced.map((p) => ({ ...p, scene: { ...p.scene, ...refitScene(p.scene, content.aspect, seen) } })) : shownPlaced}
          cues={cues}
          assets={assets}
          models={models}
          voice={voice}
          urls={urls}
          playback={playback}
          layers={elsewhere ? shownLayers.map((l) => ({ ...l, ...refitLayer(l, content.aspect, seen) })) : shownLayers}
          mixer={mixer}
          probe={page === "image" && look ? show : undefined}
          probed={layer?.id}
          onPick={(id) => setSelection({ type: "layer", id })}
          tools={
            <>
              <FormatView own={content.aspect} seen={seen} onSee={setSeen} />
              <IconButton label="Poser un repère ici (M)" icon={BookmarkSimple} onClick={addMarker} />
              {markers.length > 0 && <IconButton label="Repère précédent (Page haut)" icon={CaretLeft} onClick={() => jump(-1)} />}
              {markers.length > 0 && <IconButton label="Repère suivant (Page bas)" icon={CaretRight} onClick={() => jump(1)} />}
            </>
          }
          handles={layer && !elsewhere && page === "atelier" && (
            <LayerHandles layer={shownLayers.find((l) => l.id === layer.id)!} playback={playback} onDraft={(change) => (change ? pose(layer, change, false) : setDraft(null))} onSave={(change) => pose(layer, change, true)} />
          )}
        />
      )}
      {inspector.open && <Splitter panel="inspector" />}
      {inspector.open && page === "image" && (
        <Adjustments name={target?.name ?? null} look={look} probe={probe} comparing={comparing} onCompare={setComparing} onDraft={lookDraft} onSave={lookSave} onEverywhere={target?.kind === "scene" && placed.length > 1 ? lookEverywhere : null} />
      )}
      {inspector.open && page === "sound" && (chosen ? (
        <LaneDetails
          key={strip}
          lane={chosen}
          lanes={shownStrips}
          mixer={mixer}
          onDraft={(change) => setLaneDraft(change && { ...chosen, ...change })}
          onSave={(change) => {
            const next = { ...chosen, ...change };
            setLaneDraft(next);
            void setLane(next, {}).then(() => setLaneDraft((now) => (now === next ? null : now)));
          }}
        />
      ) : (
        <OutputDetails content={content} onMaster={(masterVolume) => void patchContent(content.id, { masterVolume })} onLoudness={(loudness) => void patchContent(content.id, { loudness })} />
      ))}
      {inspector.open && edits && layer && (
        <aside className="inspector" aria-label="Réglages">
          <LayerSettings
            key={layer.id}
            layer={shownLayers.find((l) => l.id === layer.id)!}
            asset={assets.find((a) => a.id === layer.assetId)}
            frame={frame}
            total={total}
            playback={playback}
            placed={placed}
            onDraft={(change) => setDraft(change && { kind: "layer", id: layer.id, change })}
            onSave={(change) => commit({ kind: "layer", id: layer.id, change })}
            onPose={(change, done) => pose(layer, change, done)}
            onArrange={arrangeLayer}
            onLook={() => onPage("image")}
            onDelete={deleteSelection}
            onClose={() => setSelection(null)}
          />
        </aside>
      )}
      {inspector.open && edits && marker && (
        <aside className="inspector" aria-label="Réglages">
          <MarkerSettings key={marker.id} marker={marker} on={nameOf(marker.on)} onSave={(change) => changeMarker(marker.id, change)} onDelete={deleteSelection} onClose={() => setSelection(null)} onPlay={() => {
            playback.pause();
            playback.seek(marker.startMs);
            playback.playUntil(marker.startMs + marker.durationMs);
          }} />
        </aside>
      )}
      {inspector.open && edits && !layer && !marker && <Inspector
        content={content}
        scene={scene && shownPlaced[scene.number - 1]}
        urls={urls}
        onDraftScene={(change) => setDraft(scene && change ? { kind: "scene", id: scene.scene.id, change } : null)}
        onSaveScene={(change) => scene && commit({ kind: "scene", id: scene.scene.id, change })}
        onTemplate={(action) => {
          playback.pause();
          setTemplating(action);
        }}
        onAspect={changeAspect}
        onFollow={follow}
        onLook={() => onPage("image")}
        cue={cue}
        lane={lane}
        asked={selection?.transition ? selection : null}
        models={models}
        onDetach={detach}
        onEverywhere={transitionEverywhere}
        onLane={(target, change) => void setLane(target, change)}
        placed={placed}
        cues={cues}
        assets={assets}
        total={total}
        playback={playback}
        onAddAfter={() => scene && void addScene(scene.number)}
        onDuplicate={duplicate}
        onDelete={deleteSelection}
        onClose={() => setSelection(null)}
      />}
      <Splitter panel="timeline" />
      <Timeline
        placed={placed}
        cues={cues}
        layers={layers}
        markers={markers}
        clips={clips}
        tool={tool}
        whole={whole}
        onTool={setTool}
        onCut={(time, place) => void cut(time, (c) => place === null || c.place === place)}
        onMark={(startMs, durationMs, place) => placeMarker(startMs, durationMs, clips.find((c) => c.place === place && c.start <= startMs && startMs < c.end), true)}
        onKeep={keep}
        onDuplicate={duplicate}
        onDelete={deleteSelection}
        onSlip={slip}
        onChangeMarker={changeMarker}
        reveal={asked}
        onAddLayer={(id, startMs, lane) => void obtain(id, (asset) => addLayer(asset, startMs, lane))}
        onAddCard={(kind) => void addCard(kind)}
        onChangeLayer={(id, change) => {
          const former = layers.find((l) => l.id === id);
          void patchLayer(id, former ? trimmedLayer(former, change) : change);
        }}
        lanes={content.lanes}
        onAddLane={addLane}
        onMute={(target) => void setLane(target, { muted: !target.muted })}
        assets={assets}
        total={total}
        playback={playback}
        urls={urls}
        selection={selection}
        onSelect={(next) => {
          setViewing(null);
          setSelection(next);
          if (next?.type === "lane") setStrip(next.id);
          const played = next?.type === "cue" && cues.find((c) => c.id === next.id);
          if (played) setStrip(busId(played.track, played.lane));
        }}
        onMoveScene={(id, before) => {
          const from = placed.findIndex((p) => p.scene.id === id);
          if (from !== before && from + 1 !== before) void patchScene(id, { position: positionBefore(placed, before) });
        }}
        onTrimScene={(id, change) => void patchScene(id, change)}
        onAssign={(sceneId, id) => void obtain(id, (asset) => assign(sceneId, asset))}
        onAddScene={() => void addScene(placed.length)}
        onAddSceneWith={(id) => void obtain(id, (asset) => isPicture(asset) && addScene(placed.length, pictureOf(asset, false)))}
        onAddCue={(id, track, startMs, lane) => void obtain(id, (asset) => addCue(asset, track, startMs, lane, id.startsWith("bruit/") ? 0.5 : undefined))}
        onChangeCue={(id, change) => void patchCue(id, change)}
        onSplit={() => split(false)}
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

function NoScenes({ content, onAdd, onTemplate }: { content: Content; onAdd: () => void; onTemplate: () => void }) {
  const templates = useRecords("template").data ?? [];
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
          {templates.length > 0 && <Button icon={Stamp} onClick={onTemplate}>Partir d’un modèle</Button>}
          <Button icon={Plus} onClick={onAdd}>Ajouter un plan vide</Button>
        </div>
      </Empty>
    </div>
  );
}
