import { useEffect, useRef, useState, type PointerEvent } from "react";
import { ArrowCounterClockwise, ArrowsIn, Crosshair, CursorClick, Trash, UserFocus } from "@phosphor-icons/react";
import { useJobs, type MediaUrls } from "../../data/hooks";
import { CENTERED, windowAt, windowOf, type Size } from "../../domain/picture";
import { clock, type Placed } from "../../domain/timeline";
import type { Framing, Patch } from "../../domain/types";
import { Button, Hint, IconButton, Progress, RangeField } from "../../ui/controls";
import { useBoxSize } from "./Picture";
import { usePlaybackValue, type Playback } from "./playback";

/** Deux points plus proches que cela n'en font qu'un. */
const NEAR = 120;

interface Props {
  placed: Placed;
  /** Forme de l'endroit occupé par le plan. */
  target: Size;
  urls: MediaUrls;
  playback: Playback;
  onDraft: (change: Patch<"scene"> | null) => void;
  onSave: (change: Patch<"scene">) => void;
  /** Cherche où regarder, dans ce plan ou dans tous. */
  onFollow: (subject: Subject, everywhere: boolean) => Promise<void>;
  /** D'autres plans sont aussi des vidéos. */
  several: boolean;
}

export type Subject = "action" | "face";

/** Montre le fichier entier et le cadre à déplacer dessus. Plusieurs points font bouger le cadre pendant le plan. */
export function FramingPad({ placed, target, urls, playback, onDraft, onSave, onFollow, several }: Props) {
  const { scene, start } = placed;
  const asset = placed.asset!;
  const box = useRef<HTMLDivElement>(null);
  const size = useBoxSize(box);
  const film = useRef<HTMLVideoElement>(null);
  const at = usePlaybackValue(playback, (p) => Math.min(scene.durationMs, Math.max(0, Math.round((p.time - start) / 40) * 40)));
  const playing = usePlaybackValue(playback, (p) => p.playing);
  const [everywhere, setEverywhere] = useState(false);
  const looking = useJobs().find((j) => j.kind === "watch");
  const [moving, setMoving] = useState<{ x: number; y: number } | null>(null);
  const points = [...scene.framing].sort((a, b) => a.atMs - b.atMs);
  const follows = points.length > 1;
  const source = { w: asset.width || 16, h: asset.height || 9 };

  useEffect(() => {
    // L'image du moment, seulement à l'arrêt : deux lecteurs en même temps ralentiraient le PC.
    if (!playing && film.current) film.current.currentTime = (scene.inMs + at * scene.speed) / 1000;
  }, [at, playing, scene.inMs, scene.speed]);

  const view = windowAt(points, scene.fit, source, target, at);
  const whole = windowOf(CENTERED, scene.fit, source, target);
  const now: Framing = { atMs: follows ? at : 0, x: view.x + view.w / 2, y: view.y + view.h / 2, zoom: whole.w / view.w };
  const current = follows ? points.find((p) => Math.abs(p.atMs - at) <= NEAR) : points[0];
  /** Change le point sous le curseur, ou en crée un. */
  const placedAt = (change: Partial<Framing>): Framing[] => {
    if (!follows) return [{ ...now, ...change, atMs: 0 }];
    const others = points.filter((p) => p !== current);
    return [...others, { ...now, ...change, atMs: current?.atMs ?? at }].sort((a, b) => a.atMs - b.atMs);
  };
  const dragged = (e: PointerEvent) => {
    const free = (side: number, value: number) => (side >= 1 ? 0.5 : Math.min(1 - side / 2, Math.max(side / 2, value)));
    return { x: free(view.w, now.x + (e.clientX - moving!.x) / size.w), y: free(view.h, now.y + (e.clientY - moving!.y) / size.h) };
  };
  // Pendant le geste, `view` suit déjà le brouillon : l'écart se mesure depuis le dernier mouvement.
  const move = (e: PointerEvent, done: boolean) => {
    if (!moving) return;
    const framing = placedAt(dragged(e));
    if (done) {
      setMoving(null);
      onSave({ framing });
    } else {
      setMoving({ x: e.clientX, y: e.clientY });
      onDraft({ framing });
    }
  };
  const percent = (v: number) => `${Math.min(1, Math.max(0, v)) * 100}%`;
  const index = current ? points.indexOf(current) : -1;
  return (
    <div className="framing">
      <span className="legend">Partie montrée<Hint>{follows && index === -1 ? "Déplace le cadre ici pour créer un point." : "Tire le cadre. Pour suivre l’action à la main : avance le curseur de lecture, ajoute un point, puis déplace le cadre."}</Hint></span>
      <div
        ref={box}
        className="framing-pad"
        // Un fichier vertical reste entier, sans prendre toute la hauteur.
        style={{ aspectRatio: `${source.w} / ${source.h}`, width: `min(100%, ${Math.round((260 * source.w) / source.h)}px)` }}
        onMouseDown={(e) => e.preventDefault()}
        onPointerDown={(e) => {
          if (e.button !== 0) return;
          playback.pause();
          e.currentTarget.setPointerCapture(e.pointerId);
          setMoving({ x: e.clientX, y: e.clientY });
        }}
        onPointerMove={(e) => move(e, false)}
        onPointerUp={(e) => move(e, true)}
        onPointerCancel={() => {
          setMoving(null);
          onDraft(null);
        }}
      >
        {asset.category === "video" ? <video ref={film} src={urls.film(asset.hash)} poster={urls.poster(asset.hash)} muted preload="auto" playsInline /> : <img src={urls.file(asset.hash)} alt="" draggable={false} />}
        <div className="framing-window" style={{ left: percent(view.x), top: percent(view.y), width: `calc(${percent(view.x + view.w)} - ${percent(view.x)})`, height: `calc(${percent(view.y + view.h)} - ${percent(view.y)})` }} />
      </div>
      <RangeField label="Zoom" value={Math.round(now.zoom * 20) / 20} min={1} max={6} step={0.05} format={(v) => `${Math.round(v * 100)} %`} onDraft={(zoom) => onDraft({ framing: placedAt({ zoom }) })} onSave={(zoom) => onSave({ framing: placedAt({ zoom }) })} />
      {follows && (
        <ul className="points" aria-label="Points de cadrage">
          {points.map((p, i) => (
            <li key={p.atMs}>
              <button type="button" aria-pressed={i === index} title="Aller à ce point" onClick={() => playback.seek(start + p.atMs)}>{(p.atMs / 1000).toFixed(1).replace(".", ",")} s</button>
            </li>
          ))}
          {index >= 0 && <li><IconButton label="Retirer ce point" icon={Trash} onClick={() => onSave({ framing: points.filter((p) => p !== current) })} /></li>}
        </ul>
      )}
      <div className="buttons">
        <Button
          icon={Crosshair}
          disabled={follows ? current !== undefined : at < NEAR}
          title="Le cadre glisse d’un point au suivant"
          onClick={() => onSave({ framing: follows ? placedAt({}) : [{ ...now, atMs: 0 }, { ...now, atMs: at }] })}
        >
          Point à {clock(start + at)}
        </Button>
        <Button icon={ArrowsIn} title="Avance doucement vers l’image pendant tout le plan" onClick={() => onSave({ framing: [{ ...now, atMs: 0 }, { ...now, zoom: Math.min(12, now.zoom * 1.25), atMs: scene.durationMs }] })}>Zoom lent</Button>
        {points.length > 0 && <Button icon={ArrowCounterClockwise} onClick={() => onSave({ framing: [] })}>Recentrer</Button>}
      </div>
      {asset.category === "video" && (
        <div className="follow">
          <span className="legend">Cadrage automatique</span>
          {looking ? (
            <Progress value={looking.progress} label="Régie regarde la vidéo" />
          ) : (
            <div className="buttons">
              <Button icon={CursorClick} title="Pour un écran filmé : l’image s’approche là où quelque chose se passe, puis revient" onClick={() => void onFollow("action", everywhere)}>Suivre l’action</Button>
              <Button icon={UserFocus} title="Face caméra : ton visage reste dans l’image, dans tous les formats" onClick={() => void onFollow("face", everywhere)}>Suivre le visage</Button>
            </div>
          )}
          {several && !looking && <label className="check"><input type="checkbox" checked={everywhere} onChange={(e) => setEverywhere(e.target.checked)} /> Tous les plans filmés</label>}
        </div>
      )}
    </div>
  );
}
