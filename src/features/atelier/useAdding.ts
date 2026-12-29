import { useRemove, useSave } from "../../data/hooks";
import { fitCode } from "../../domain/code";
import { fitText } from "../../domain/card";
import { coverPlace, type Clip } from "../../domain/clips";
import { refitLayer, refitScene } from "../../domain/formats";
import { aspectRatio } from "../../domain/labels";
import { fitIn } from "../../domain/picture";
import { coverKind, freeLane, isAnimated, isPicture, placeCover, positionBefore, type CoverKind, type Placed } from "../../domain/timeline";
import type { Aspect, Asset, Content, Cue, Layer, Patch, Track } from "../../domain/types";
import { useToast } from "../../ui/feedback";
import { history } from "../history";
import { usePatch } from "../usePatch";
import { ARROW_CARD, CODE_CARD, figurePatch, pace, TEXT_CARD } from "./figures";
import type { Playback } from "./playback";

interface Montage {
  content: Content;
  placed: Placed[];
  cues: Cue[];
  layers: Layer[];
  clips: Clip[];
  total: number;
  playback: Playback;
  /** L'élément créé devient l'élément choisi. */
  onMade: (made: { type: Clip["type"]; id: string }) => void;
}

/** Ajoute, copie et change de format, sur le PC comme sur le téléphone. Chaque geste s'annule. */
export function useAdding({ content, placed, cues, layers, clips, total, playback, onMade }: Montage) {
  const toast = useToast();
  const saveScene = useSave("scene");
  const saveCue = useSave("cue");
  const saveLayer = useSave("layer");
  const drawnScenes = useRemove("scene");
  const soundCues = useRemove("cue");
  const drawnLayers = useRemove("layer");
  const patchScene = usePatch("scene");
  const patchLayer = usePatch("layer");
  const patchContent = usePatch("content");
  const report = (e: unknown) => toast({ text: String(e), tone: "error" });
  const frame = { w: aspectRatio[content.aspect], h: 1 };

  const addScene = (before: number, extra: Patch<"scene"> = {}) =>
    saveScene
      .mutateAsync({ id: null, patch: { title: "Plan", contentId: content.id, position: positionBefore(placed, before), ...extra } })
      .then((created) => {
        history.add({ undo: () => drawnScenes.remove.mutateAsync(created.id), redo: () => drawnScenes.restore.mutateAsync(created.id) });
        onMade({ type: "scene", id: created.id });
      }, report);
  const newCue = (patch: Patch<"cue">) =>
    saveCue.mutateAsync({ id: null, patch }).then((created) => {
      history.add({ undo: () => soundCues.remove.mutateAsync(created.id), redo: () => soundCues.restore.mutateAsync(created.id) });
      onMade({ type: "cue", id: created.id });
      return created.id;
    }, report);
  const newLayer = (patch: Patch<"layer">) =>
    saveLayer.mutateAsync({ id: null, patch }).then((created) => {
      history.add({ undo: () => drawnLayers.remove.mutateAsync(created.id), redo: () => drawnLayers.restore.mutateAsync(created.id) });
      onMade({ type: "layer", id: created.id });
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
  /** Un plan qui n'a pas de texte prend la durée de sa vidéo. */
  const pictureOf = (asset: Asset, hasText: boolean): Patch<"scene"> => ({
    assetId: asset.id,
    state: "done",
    inMs: 0,
    ...(!hasText && asset.category === "video" && asset.durationMs > 0 ? { durationMs: asset.durationMs } : {}),
    speed: 1,
    framing: [],
  });
  const assign = (sceneId: string, asset: Asset) => {
    const target = placed.find((p) => p.scene.id === sceneId);
    if (!target) return;
    if (!isPicture(asset)) return toast({ text: "Un plan attend une vidéo ou une image. Pose les sons sur les pistes du bas.", tone: "error" });
    return patchScene(sceneId, pictureOf(asset, target.scene.narration !== ""));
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

  return { addScene, newCue, addLayer, addCover, addCard, pictureOf, assign, addCue, addMusic, changeAspect, putCopy };
}

/** Une musique accompagne : discrète, sous la voix, jusqu'à la fin de la vidéo. */
function underVoice(asset: Asset, startMs: number, total: number): Patch<"cue"> {
  const left = total - startMs;
  const durationMs = left > 1000 ? left : asset.durationMs;
  return { volume: 0.35, duck: 0.6, fadeInMs: 0, fadeOutMs: 1500, durationMs, repeat: durationMs > asset.durationMs };
}
