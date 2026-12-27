import { Fragment, useEffect, useLayoutEffect, useMemo, useRef, useState, type CSSProperties } from "react";
import { DownloadSimple, FolderOpen, Pause, Play, SkipBack, X } from "@phosphor-icons/react";
import { useStrip, useTreated, type MediaUrls } from "../../data/hooks";
import { aspectRatio, sceneStateLabel } from "../../domain/labels";
import { clock, laneVolume, type Placed } from "../../domain/timeline";
import { gainAt, positionIn } from "../../domain/mix";
import { placeCaptions, wordsOf } from "../../domain/captions";
import { dress } from "../../domain/transitions";
import { RAW } from "../../domain/voice";
import type { Aspect, Asset, CaptionEffect, Content, Cue, Job, Span } from "../../domain/types";
import { Button, IconButton, Progress } from "../../ui/controls";
import { gateway } from "../../data/gateway";
import { useToast } from "../../ui/feedback";
import { crossingMs, draw } from "./crossing";
import { usePlaybackValue, type Playback } from "./playback";

interface Props {
  content: Content;
  placed: Placed[];
  cues: Cue[];
  assets: Asset[];
  /** Transitions importées. */
  models: Asset[];
  /** Moments où quelqu'un parle. */
  voice: Span[];
  urls: MediaUrls;
  playback: Playback;
}

/** Le montage tel qu'il est maintenant : plans prêts en vidéo, les autres en texte. */
export function Stage({ content, placed, cues, assets, models, voice, urls, playback }: Props) {
  const playing = usePlaybackValue(playback, (p) => p.playing);
  return (
    <div className="viewer">
      <Frame aspect={content.aspect}>
        <Film content={content} placed={placed} models={models} urls={urls} playing={playing} playback={playback} />
        <CaptionLayer content={content} placed={placed} cues={cues} assets={assets} playback={playback} />
        <Curtain length={content.endingMs} playback={playback} />
      </Frame>
      {cues.map((cue) => {
        const asset = assets.find((a) => a.id === cue.assetId);
        const lane = laneVolume(content.lanes, cue.track, cue.lane);
        return asset && urls.has(asset.hash) && <Sound key={cue.id} cue={cue} lane={lane} asset={asset} urls={urls} voice={voice} playing={playing} playback={playback} />;
      })}
      <Transport playback={playback} playing={playing} />
    </div>
  );
}

type FilmProps = Pick<Props, "content" | "placed" | "models" | "urls" | "playback"> & { playing: boolean };

/** Les plans, et le passage de l'un à l'autre. */
function Film({ content, placed, models, urls, playing, playback }: FilmProps) {
  const current = usePlaybackValue(playback, (p) => indexAt(placed, p.time));
  const crossing = usePlaybackValue(playback, (p) => {
    const scene = placed[indexAt(placed, p.time)];
    return scene !== undefined && p.time - scene.start < crossingMs(scene);
  });
  const layers = useRef(new Map<string, HTMLDivElement>());
  const behind = useRef<HTMLDivElement>(null);
  const nothing = useRef<HTMLDivElement>(null);
  const over = useRef<HTMLDivElement>(null);
  const shown = placed[current];
  const model = models.find((m) => m.id === shown?.scene.transitionAsset);
  const nextModel = models.find((m) => m.id === placed[current + 1]?.scene.transitionAsset);
  const strip = urls.strip(useStrip(model, content.aspect));
  const nextStrip = urls.strip(useStrip(nextModel, content.aspect));
  useEffect(() => {
    // Le modèle suivant est chargé avant qu'on en ait besoin.
    if (!nextStrip) return;
    const image = new Image();
    image.crossOrigin = "anonymous";
    image.src = nextStrip;
  }, [nextStrip]);

  useLayoutEffect(() => {
    const kind = shown?.scene.transition ?? "none";
    const look = kind === "none" ? null : kind !== "custom" ? { native: kind } : strip && model?.blend ? { strip, blend: model.blend } : null;
    const apply = () => {
      if (!shown) return;
      const at = playback.time - shown.start;
      const length = crossingMs(shown);
      const before = placed[current - 1];
      for (const layer of layers.current.values()) dress(layer, {});
      draw(
        {
          behind: behind.current,
          from: before ? (layers.current.get(before.scene.id) ?? null) : nothing.current,
          to: layers.current.get(shown.scene.id) ?? null,
          over: over.current,
        },
        at >= 0 && at < length ? look : null,
        at / length,
      );
    };
    apply();
    return playback.subscribe(apply);
  });

  return (
    <div className="film">
      <div className="layer" ref={behind} />
      <div className="layer nothing" ref={nothing} style={{ visibility: crossing && current === 0 ? "visible" : "hidden" }} />
      {/* Le plan suivant est déjà chargé, pour enchaîner sans coupure. */}
      {placed.slice(crossing ? Math.max(0, current - 1) : current, current + 2).map((p) => {
        const role = p === shown ? "current" : p === placed[current - 1] ? "leaving" : "next";
        return (
          <div
            key={p.scene.id}
            className="layer"
            style={{ visibility: role === "next" ? "hidden" : "visible" }}
            ref={(element) => {
              if (element) layers.current.set(p.scene.id, element);
              else layers.current.delete(p.scene.id);
            }}
          >
            <Plan placed={p} role={role} playing={playing} urls={urls} playback={playback} />
          </div>
        );
      })}
      <div className="layer" ref={over} style={{ visibility: "hidden" }} />
    </div>
  );
}

/** Fondu au noir final. */
function Curtain({ length, playback }: { length: number; playback: Playback }) {
  const ref = useRef<HTMLDivElement>(null);
  useEffect(() => {
    const apply = () => {
      const left = playback.total - playback.time;
      if (ref.current) ref.current.style.opacity = length > 0 && left < length ? String(1 - left / length) : "0";
    };
    apply();
    return playback.subscribe(apply);
  }, [length, playback]);
  return <div ref={ref} className="nothing curtain" />;
}

type CaptionProps = Pick<Props, "content" | "placed" | "cues" | "assets" | "playback">;

function CaptionLayer({ content, placed, cues, assets, playback }: CaptionProps) {
  const { captionStyle: style, captionEffect: effect, captionPlace: place, lanes } = content;
  const lines = useMemo(() => placeCaptions(placed, cues, assets, lanes).map((line) => ({ line, words: wordsOf(line) })), [placed, cues, assets, lanes]);
  const byWord = effect === "words" || effect === "highlight" || effect === "solo";
  const current = usePlaybackValue(playback, ({ time }) => {
    const index = lines.findIndex(({ line }) => line.startMs <= time && time < line.endMs);
    if (index === -1) return "";
    return `${index}:${byWord ? Math.max(0, lines[index].words.findIndex((w) => time < w.endMs)) : 0}`;
  });
  const layer = useRef<HTMLDivElement>(null);
  const text = useRef<HTMLParagraphElement>(null);
  const [width, setWidth] = useState(0);
  useEffect(() => {
    // Les unités `cqw` sont fausses dans WebKit quand le texte est agrandi : on mesure.
    const watch = new ResizeObserver(([entry]) => setWidth(entry.contentRect.width));
    if (layer.current) watch.observe(layer.current);
    return () => watch.disconnect();
  }, []);
  const unit = (width * 4) / (content.aspect === "landscape" ? 1920 : 1080);
  const [index, now] = current.split(":").map(Number);
  const shown = current && width > 0 && style !== "none" ? lines[index] : undefined;
  useLayoutEffect(() => {
    // Mêmes durées que `subtitles.rs`.
    const apply = () => {
      if (!text.current || !shown) return;
      const { startMs, endMs } = effect === "solo" ? shown.words[now] : shown.line;
      const since = playback.time - startMs;
      const part = (length: number) => Math.min(1, Math.max(0, since / length));
      const { style: css } = text.current;
      css.opacity = String(effect === "fade" ? Math.min(part(180), Math.max(0, (endMs - playback.time) / 120)) : effect === "rise" ? part(120) : 1);
      css.transform = effect === "pop" || effect === "solo" ? `scale(${0.7 + 0.3 * part(120)})` : effect === "rise" ? `translateY(${60 * unit * (1 - part(180))}px)` : "";
    };
    apply();
    return playback.subscribe(apply);
  }, [shown, now, effect, unit, playback]);
  const look = {
    "--unit": `${unit}px`,
    "--size": content.captionSize / 100,
    ...(content.captionColor && { "--caption-color": content.captionColor }),
    ...(content.captionAccent && { "--caption-accent": content.captionAccent }),
  } as CSSProperties;
  return (
    <div ref={layer} className="caption-layer">
      {shown && (
        <div className={`caption ${style} ${place} ${content.aspect}`} style={look}>
          <p ref={text}><CaptionText words={shown.words.map((w) => w.text)} text={shown.line.text.trim()} effect={effect} now={now} /></p>
        </div>
      )}
    </div>
  );
}

function CaptionText({ words, text, effect, now }: { words: string[]; text: string; effect: CaptionEffect; now: number }) {
  if (effect === "solo") return <span>{words[now]}</span>;
  if (effect === "words") {
    // Les mots à venir gardent leur place : la ligne ne bouge pas.
    const [said, left] = [words.slice(0, now + 1).join(" "), words.slice(now + 1).join(" ")];
    return <><span>{said}</span>{left && <> <span className="unsaid">{left}</span></>}</>;
  }
  if (effect === "highlight") {
    return <span>{words.map((word, i) => <Fragment key={i}>{i > 0 && " "}{i === now ? <b>{word}</b> : word}</Fragment>)}</span>;
  }
  return <span>{text}</span>;
}

export function Frame({ aspect, children }: { aspect: Aspect; children: React.ReactNode }) {
  return (
    <div className="viewer-space">
      <div className="viewer-frame" style={{ "--ratio": aspectRatio[aspect] } as CSSProperties}>
        {children}
      </div>
    </div>
  );
}

function indexAt(placed: Placed[], time: number): number {
  const index = placed.findIndex((p) => time < p.end);
  return index === -1 ? Math.max(0, placed.length - 1) : index;
}

/** Le plan à l'écran, celui qu'une transition fait partir, ou le suivant qui se prépare. */
type Role = "current" | "leaving" | "next";

interface PlanProps {
  placed: Placed;
  role: Role;
  playing: boolean;
  urls: MediaUrls;
  playback: Playback;
}

function Plan({ placed, role, playing, urls, playback }: PlanProps) {
  const { scene, asset, number, start } = placed;
  const style = { objectFit: scene.fit };
  const film = asset?.category === "video" ? urls.film(asset.hash) : undefined;
  if (film) {
    return <PlanFilm key={film} url={film} hash={asset!.hash} urls={urls} style={style} volume={scene.volume} start={start} inMs={scene.inMs} role={role} playing={playing} playback={playback} />;
  }
  const image = asset?.category === "image" ? urls.file(asset.hash) : undefined;
  if (image) return <img src={image} alt="" style={style} />;
  return (
    <div className="viewer-card">
      <small>
        Plan {number}, {asset ? "fichier en route depuis l’autre PC" : sceneStateLabel[scene.state].toLowerCase()}
      </small>
      <p>{unbreakable(scene.narration || scene.direction || "Plan sans texte")}</p>
      {scene.narration && scene.direction && <small>{scene.direction}</small>}
    </div>
  );
}

/** Empêche un signe double de se retrouver seul en début de ligne. */
const unbreakable = (text: string) => text.replace(/ (?=[:;!?»])/g, "\u00a0");

/** Garde un lecteur calé sur l'horloge du montage. */
function useFollow(
  ref: React.RefObject<HTMLMediaElement | null>,
  playback: Playback,
  target: (time: number) => number | null,
  playing: boolean,
) {
  const wanted = useRef(target);
  useEffect(() => {
    wanted.current = target;
  });
  useEffect(() => {
    const media = ref.current;
    if (!media) return;
    const follow = () => {
      const at = wanted.current(playback.time);
      if (at === null || media.readyState === 0) {
        if (!media.paused) media.pause();
        return;
      }
      const seconds = Math.min(at / 1000, Math.max(0, (media.duration || 0) - 0.04));
      const drift = Math.abs(media.currentTime - seconds);
      // En lecture, un petit écart est inaudible ; un saut, lui, s'entend.
      if (drift > (playing ? 0.25 : 0.02) && !media.seeking) media.currentTime = seconds;
      const finished = at / 1000 >= (media.duration || 0) - 0.04;
      if (playing && media.paused && !finished) void media.play().catch(() => {});
      if ((!playing || finished) && !media.paused) media.pause();
    };
    follow();
    const stop = playback.subscribe(follow);
    media.addEventListener("loadedmetadata", follow);
    media.addEventListener("seeked", follow);
    return () => {
      stop();
      media.removeEventListener("loadedmetadata", follow);
      media.removeEventListener("seeked", follow);
    };
  }, [ref, playback, playing]);
}

interface PlanFilmProps {
  url: string;
  hash: string;
  urls: MediaUrls;
  style: CSSProperties;
  volume: number;
  start: number;
  inMs: number;
  role: Role;
  playing: boolean;
  playback: Playback;
}

function PlanFilm({ url, hash, urls, style, volume, start, inMs, role, playing, playback }: PlanFilmProps) {
  const ref = useRef<HTMLVideoElement>(null);
  const active = role === "current";
  // Au-delà de 100 %, le son vient d'une copie deux fois plus forte.
  const loud = useTreated({ ...RAW, loud: volume > 1 }, hash);
  useFollow(ref, playback, (time) => (role === "next" ? inMs : inMs + time - start), playing && role !== "next");
  useEffect(() => {
    if (ref.current) ref.current.volume = Math.min(1, volume);
  }, [volume]);
  useEffect(() => {
    if (!active) return;
    playback.isReady = () => {
      const video = ref.current;
      return !video || video.error !== null || video.ended || video.readyState >= 2;
    };
    return () => {
      playback.isReady = () => true;
    };
  }, [active, playback]);
  return (
    <>
      <video ref={ref} src={url} poster={urls.poster(hash)} style={style} muted={volume === 0 || !active || !!loud} preload="auto" playsInline />
      {loud && active && <LoudSound url={urls.voice(loud)} volume={volume / 2} at={(time) => inMs + time - start} playing={playing} playback={playback} />}
    </>
  );
}

interface LoudProps {
  url: string | undefined;
  volume: number;
  at: (time: number) => number;
  playing: boolean;
  playback: Playback;
}

function LoudSound({ url, volume, at, playing, playback }: LoudProps) {
  const ref = useRef<HTMLAudioElement>(null);
  useFollow(ref, playback, at, playing);
  useEffect(() => {
    if (ref.current) ref.current.volume = Math.min(1, volume);
  }, [volume]);
  return <audio ref={ref} src={url} preload="auto" />;
}

interface SoundProps {
  cue: Cue;
  /** Volume de sa piste. */
  lane: number;
  asset: Asset;
  urls: MediaUrls;
  voice: Span[];
  playing: boolean;
  playback: Playback;
}

function Sound({ cue, lane, asset, urls, voice, playing, playback }: SoundProps) {
  const ref = useRef<HTMLAudioElement>(null);
  const original = usePlaybackValue(playback, (p) => p.original);
  const loud = cue.volume * lane > 1;
  const treated = useTreated({ ...(cue.track === "voice" && !original ? cue.treatment : RAW), loud }, asset.hash);
  const url = treated ? urls.voice(treated) : urls.file(asset.hash);
  const share = loud && treated ? 0.5 : 1;
  useFollow(ref, playback, (time) => positionIn(cue, asset.durationMs, time), playing);
  useEffect(() => {
    const adjust = () => {
      if (ref.current) ref.current.volume = Math.min(1, gainAt(cue, playback.time, voice) * lane * share);
    };
    adjust();
    return playback.subscribe(adjust);
  }, [cue, lane, share, voice, playback]);
  return <audio ref={ref} src={url} preload="auto" />;
}

function Transport({ playback, playing }: { playback: Playback; playing: boolean }) {
  const now = usePlaybackValue(playback, (p) => clock(p.time));
  const total = usePlaybackValue(playback, (p) => clock(p.total));
  return (
    <div className="transport">
      <IconButton label="Revenir au début" icon={SkipBack} onClick={() => playback.seek(0)} />
      <button type="button" className="play" aria-label={playing ? "Pause" : "Lire"} title="Espace" onClick={() => playback.toggle()}>
        {playing ? <Pause size={20} weight="fill" aria-hidden /> : <Play size={20} weight="fill" aria-hidden />}
      </button>
      <span className="time">
        {now} <span className="muted">sur {total}</span>
      </span>
    </div>
  );
}

/** Lecture d'un seul fichier, hors du montage. */
export function FileViewer({ asset, aspect, urls, onClose }: { asset: Asset; aspect: Aspect; urls: MediaUrls; onClose: () => void }) {
  const url = urls.file(asset.hash);
  const toast = useToast();
  const report = (e: unknown) => toast({ text: String(e), tone: "error" });
  const keep = async () => {
    const path = await gateway.chooseCopy(asset.title);
    if (!path) return;
    await gateway.saveCopy(asset.id, path);
    toast({ text: "Copie enregistrée" });
  };
  return (
    <div className="viewer">
      <Frame aspect={aspect}>
        {asset.category === "image" ? (
          <img src={url} alt={asset.title} style={{ objectFit: "contain" }} />
        ) : asset.category === "audio" ? (
          <div className="viewer-card"><p>{asset.title}</p><audio src={url} controls autoPlay /></div>
        ) : (
          <video src={url} controls autoPlay style={{ objectFit: "contain" }} />
        )}
      </Frame>
      <div className="transport">
        <span className="time ellipsis">{asset.title}</span>
        <Button icon={DownloadSimple} onClick={() => void keep().catch(report)}>Enregistrer sous</Button>
        {asset.origin === "render" && <Button icon={FolderOpen} onClick={() => void gateway.showExport(asset.contentId!).catch(report)}>Ouvrir le dossier</Button>}
        <Button icon={X} onClick={onClose}>Revenir au montage</Button>
      </div>
    </div>
  );
}

/** La vidéo pendant qu'elle s'exporte, image après image. */
export function RenderStage({ job, aspect, urls, onHide }: { job: Job; aspect: Aspect; urls: MediaUrls; onHide: () => void }) {
  const percent = Math.round((job.progress ?? 0) * 100);
  return (
    <div className="viewer">
      <Frame aspect={aspect}>
        <LiveImage contentId={job.contentId!} step={percent} urls={urls} />
      </Frame>
      <div className="transport">
        <span className="time">Export {percent} %</span>
        <Progress value={job.progress} label="Export" />
        <Button onClick={onHide}>Continuer le montage</Button>
        <Button variant="danger" onClick={() => void gateway.cancelRender(job.contentId!)}>Annuler</Button>
      </div>
    </div>
  );
}

/** Garde l'image précédente tant que la suivante n'est pas chargée. */
export function LiveImage({ contentId, step, urls }: { contentId: string; step: number; urls: MediaUrls }) {
  const ref = useRef<HTMLImageElement>(null);
  useEffect(() => {
    const url = urls.live(contentId, step);
    if (!url) return;
    const next = new Image();
    next.onload = () => {
      if (ref.current) {
        ref.current.src = url;
        ref.current.style.visibility = "visible";
      }
    };
    next.src = url;
  }, [contentId, step, urls]);
  return <img ref={ref} alt="Dernière image exportée" style={{ visibility: "hidden" }} />;
}
