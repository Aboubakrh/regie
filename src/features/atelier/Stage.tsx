import { useEffect, useRef, useState, type CSSProperties } from "react";
import { Pause, Play, SkipBack, X } from "@phosphor-icons/react";
import { useTreatedVoice, type MediaUrls } from "../../data/hooks";
import { aspectRatio, sceneStateLabel } from "../../domain/labels";
import { clock, type Placed } from "../../domain/timeline";
import { gainAt, positionIn } from "../../domain/mix";
import { captionAt } from "../../domain/captions";
import type { Aspect, Asset, Content, Cue, Job, Span } from "../../domain/types";
import { Button, IconButton, Progress } from "../../ui/controls";
import { gateway } from "../../data/gateway";
import { usePlaybackValue, type Playback } from "./playback";

interface Props {
  content: Content;
  placed: Placed[];
  cues: Cue[];
  assets: Asset[];
  /** Moments où quelqu'un parle. */
  voice: Span[];
  urls: MediaUrls;
  playback: Playback;
}

/** Le montage tel qu'il est maintenant : plans prêts en vidéo, les autres en texte. */
export function Stage({ content, placed, cues, assets, voice, urls, playback }: Props) {
  const current = usePlaybackValue(playback, (p) => indexAt(placed, p.time));
  const playing = usePlaybackValue(playback, (p) => p.playing);
  return (
    <div className="viewer">
      <Frame aspect={content.aspect}>
        {/* Le plan suivant est déjà chargé, pour enchaîner sans coupure. */}
        {placed.slice(current, current + 2).map((p) => (
          <Layer key={p.scene.id} placed={p} active={p === placed[current]} playing={playing} urls={urls} playback={playback} />
        ))}
        <CaptionLayer content={content} placed={placed} cues={cues} assets={assets} playback={playback} />
      </Frame>
      {cues.map((cue) => {
        const asset = assets.find((a) => a.id === cue.assetId);
        return asset && urls.has(asset.hash) && <Sound key={cue.id} cue={cue} asset={asset} urls={urls} voice={voice} playing={playing} playback={playback} />;
      })}
      <Transport playback={playback} playing={playing} />
    </div>
  );
}

function CaptionLayer({ content, placed, cues, assets, playback }: Pick<Props, "content" | "placed" | "cues" | "assets" | "playback">) {
  const text = usePlaybackValue(playback, (p) => captionAt(placed, cues, assets, p.time));
  const layer = useRef<HTMLDivElement>(null);
  const [width, setWidth] = useState(0);
  useEffect(() => {
    // Les unités `cqw` sont fausses dans WebKit quand le texte est agrandi : on mesure.
    const watch = new ResizeObserver(([entry]) => setWidth(entry.contentRect.width));
    if (layer.current) watch.observe(layer.current);
    return () => watch.disconnect();
  }, []);
  const unit = `${(width * 4) / (content.aspect === "landscape" ? 1920 : 1080)}px`;
  return (
    <div ref={layer} className="caption-layer">
      {text && width > 0 && content.captionStyle !== "none" && (
        <div className={`caption ${content.captionStyle} ${content.captionPlace} ${content.aspect}`} style={{ "--unit": unit } as CSSProperties}>
          <p><span>{text}</span></p>
        </div>
      )}
    </div>
  );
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

interface LayerProps {
  placed: Placed;
  active: boolean;
  playing: boolean;
  urls: MediaUrls;
  playback: Playback;
}

function Layer({ placed, active, playing, urls, playback }: LayerProps) {
  const { scene, asset, number, start } = placed;
  const style = { objectFit: scene.fit, visibility: active ? "visible" : "hidden" } as const;
  const film = asset?.category === "video" ? urls.film(asset.hash) : undefined;
  if (film) {
    return <Film key={film} url={film} poster={urls.poster(asset?.hash)} style={style} volume={scene.volume} start={start} inMs={scene.inMs} active={active} playing={playing} playback={playback} />;
  }
  const image = asset?.category === "image" ? urls.file(asset.hash) : undefined;
  if (image) return <img src={image} alt="" style={style} />;
  return (
    <div className="viewer-card" style={{ visibility: style.visibility }}>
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

interface FilmProps {
  url: string;
  poster: string | undefined;
  style: CSSProperties;
  volume: number;
  start: number;
  inMs: number;
  active: boolean;
  playing: boolean;
  playback: Playback;
}

function Film({ url, poster, style, volume, start, inMs, active, playing, playback }: FilmProps) {
  const ref = useRef<HTMLVideoElement>(null);
  useFollow(ref, playback, (time) => (active ? inMs + time - start : inMs), playing && active);
  useEffect(() => {
    if (ref.current) ref.current.volume = volume;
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
  return <video ref={ref} src={url} poster={poster} style={style} muted={volume === 0} preload="auto" playsInline />;
}

interface SoundProps {
  cue: Cue;
  asset: Asset;
  urls: MediaUrls;
  voice: Span[];
  playing: boolean;
  playback: Playback;
}

function Sound({ cue, asset, urls, voice, playing, playback }: SoundProps) {
  const ref = useRef<HTMLAudioElement>(null);
  const treated = useTreatedVoice(cue, asset.hash);
  const original = usePlaybackValue(playback, (p) => p.original);
  const url = treated && !original ? urls.voice(treated) : urls.file(asset.hash);
  useFollow(ref, playback, (time) => positionIn(cue, asset.durationMs, time), playing);
  useEffect(() => {
    const adjust = () => {
      if (ref.current) ref.current.volume = Math.min(1, gainAt(cue, playback.time, voice));
    };
    adjust();
    return playback.subscribe(adjust);
  }, [cue, voice, playback]);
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
        <Button icon={X} onClick={onClose}>Revenir au montage</Button>
      </div>
    </div>
  );
}

/** La vidéo pendant qu'elle s'assemble, image après image. */
export function RenderStage({ job, aspect, urls, onHide }: { job: Job; aspect: Aspect; urls: MediaUrls; onHide: () => void }) {
  const percent = Math.round((job.progress ?? 0) * 100);
  return (
    <div className="viewer">
      <Frame aspect={aspect}>
        <LiveImage contentId={job.contentId!} step={percent} urls={urls} />
      </Frame>
      <div className="transport">
        <span className="time">Assemblage {percent} %</span>
        <Progress value={job.progress} label="Assemblage" />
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
  return <img ref={ref} alt="Dernière image assemblée" style={{ visibility: "hidden" }} />;
}
