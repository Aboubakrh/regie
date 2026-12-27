import { useEffect, useRef, useState, type CSSProperties, type DragEvent, type PointerEvent as ReactPointerEvent } from "react";
import { ArrowClockwise, ArrowCounterClockwise, Intersect, MagnifyingGlassMinus, MagnifyingGlassPlus, Plus, Scissors, SpeakerHigh, SpeakerSlash } from "@phosphor-icons/react";
import { useWaveform, type MediaUrls } from "../../data/hooks";
import { trackLabel, transitionLabel } from "../../domain/labels";
import { clock, laneVolume, lanesOf, type Placed } from "../../domain/timeline";
import { gainAt } from "../../domain/mix";
import type { Asset, Cue, Lane, Patch, Span, Track } from "../../domain/types";
import { Button, IconButton } from "../../ui/controls";
import { history, useHistory } from "../history";
import { crossingMs } from "./crossing";
import type { Playback } from "./playback";

/** Une piste se nomme « voice:0 ». */
export type Selection = { type: "scene" | "cue" | "lane"; id: string; /** Ouvre les réglages de transition du plan. */ transition?: boolean } | null;
export const laneId = (lane: Lane) => `${lane.track}:${lane.index}`;

/** Glisser-déposer interne : « scene:id » ou « asset:id ». */
export const dragData = (type: "scene" | "asset", id: string) => `${type}:${id}`;
const parseDrag = (e: DragEvent) => {
  const [type, id] = e.dataTransfer.getData("text/plain").split(":");
  return { type, id };
};

const WAVE_RATE = 25;
const SHORTEST = 300;
const ROW = 34;
/** Distance à laquelle un bord s'aimante, en pixels. */
const MAGNET = 8;

interface Props {
  placed: Placed[];
  cues: Cue[];
  lanes: Lane[];
  assets: Asset[];
  total: number;
  playback: Playback;
  urls: MediaUrls;
  selection: Selection;
  onSelect: (selection: Selection) => void;
  onMoveScene: (id: string, before: number) => void;
  onTrimScene: (id: string, change: Patch<"scene">) => void;
  onAssign: (sceneId: string, assetId: string) => void;
  onAddScene: () => void;
  onAddSceneWith: (assetId: string) => void;
  onAddCue: (assetId: string, track: Track, startMs: number, lane: number) => void;
  onAddLane: (track: Track) => void;
  onMute: (lane: Lane) => void;
  onChangeCue: (id: string, change: Patch<"cue">) => void;
  /** Coupe la sélection au curseur, si elle s'y trouve. */
  onSplit: () => void;
  voice: Span[];
}

export function Timeline(props: Props) {
  const { placed, cues, lanes, assets, total, playback, urls, selection, onSelect } = props;
  const rows = lanesOf(lanes, cues);
  const { undo, redo } = useHistory();
  const scroller = useRef<HTMLDivElement>(null);
  const [width, setWidth] = useState(800);
  const [zoom, setZoom] = useState(1);
  useEffect(() => {
    const element = scroller.current!;
    const observer = new ResizeObserver(() => setWidth(element.clientWidth));
    observer.observe(element);
    return () => observer.disconnect();
  }, []);
  // À l'échelle 1, tout le montage tient dans la largeur.
  const scale = (zoom * Math.max(200, width - 60)) / Math.max(total, 5000);
  const timeAt = (clientX: number) => {
    const box = scroller.current!.getBoundingClientRect();
    return Math.max(0, (clientX - box.left + scroller.current!.scrollLeft) / scale);
  };

  /** Aimante un instant au bord le plus proche. */
  const snapped = (time: number, points: number[]) => {
    const near = points.reduce((best, p) => (Math.abs(p - time) < Math.abs(best - time) ? p : best), Infinity);
    return Math.abs(near - time) * scale <= MAGNET ? Math.round(near) : Math.round(time);
  };
  const edges = (exceptCue?: string) => [0, playback.time, ...placed.map((p) => p.end), ...cues.filter((c) => c.id !== exceptCue).flatMap((c) => [c.startMs, c.startMs + c.durationMs])];

  return (
    <section className="timeline" aria-label="Ligne de temps" style={{ "--rows": rows.length } as CSSProperties}>
      <div className="track-names">
        <div className="ruler-tools">
          <IconButton label="Annuler (Ctrl Z)" icon={ArrowCounterClockwise} disabled={!undo} onClick={() => void history.undo()} />
          <IconButton label="Rétablir (Ctrl Maj Z)" icon={ArrowClockwise} disabled={!redo} onClick={() => void history.redo()} />
          <IconButton label="Couper au curseur (S)" icon={Scissors} disabled={!selection || selection.type === "lane"} onClick={props.onSplit} />
          <IconButton label="Réduire l’échelle" icon={MagnifyingGlassMinus} disabled={zoom <= 1} onClick={() => setZoom(Math.max(1, zoom / 1.6))} />
          <IconButton label="Agrandir l’échelle" icon={MagnifyingGlassPlus} disabled={zoom >= 16} onClick={() => setZoom(Math.min(16, zoom * 1.6))} />
        </div>
        <div className="track-name plans">
          Plans
          <Button icon={Plus} onClick={props.onAddScene}>Plan</Button>
        </div>
        {rows.map((lane) => {
          const several = rows.filter((l) => l.track === lane.track).length > 1;
          const name = `${trackLabel[lane.track]}${several ? ` ${lane.index + 1}` : ""}`;
          return (
            <div className="track-name" key={laneId(lane)}>
              <button type="button" className="ellipsis" aria-pressed={selection?.type === "lane" && selection.id === laneId(lane)} title={`Régler la piste ${name}`} onClick={() => onSelect({ type: "lane", id: laneId(lane) })}>{name}</button>
              {lane.index === 0 && <IconButton label={`Ajouter une piste ${trackLabel[lane.track]}`} icon={Plus} onClick={() => props.onAddLane(lane.track)} />}
              <IconButton label={lane.muted ? `Remettre le son de ${name}` : `Couper le son de ${name}`} aria-pressed={lane.muted} icon={lane.muted ? SpeakerSlash : SpeakerHigh} onClick={() => props.onMute(lane)} />
            </div>
          );
        })}
      </div>
      <div className="track-scroll" ref={scroller}>
        <div className="tracks" style={{ width: Math.max(width, total * scale + 60) }}>
          <Ruler total={total} scale={scale} onSeek={(x) => playback.seek(timeAt(x))} />
          <div
            className="track plans"
            onDragOver={(e) => e.preventDefault()}
            onDrop={(e) => {
              e.preventDefault();
              const { type, id } = parseDrag(e);
              if (type === "scene") props.onMoveScene(id, placed.length);
              if (type === "asset") props.onAddSceneWith(id);
            }}
          >
            {placed.map((p, i) => (
              <SceneBlock
                key={p.scene.id}
                placed={p}
                scale={scale}
                poster={urls.poster(p.asset?.hash)}
                selected={selection?.type === "scene" && selection.id === p.scene.id}
                onSelect={() => {
                  onSelect({ type: "scene", id: p.scene.id });
                  if (playback.time < p.start || playback.time >= p.end) playback.seek(p.start);
                }}
                onCrossing={() => onSelect({ type: "scene", id: p.scene.id, transition: true })}
                snap={(time) => snapped(time, [playback.time, ...cues.flatMap((c) => [c.startMs, c.startMs + c.durationMs])])}
                onTrim={(change) => props.onTrimScene(p.scene.id, change)}
                onDropItem={(type, id, after) => {
                  if (type === "scene") props.onMoveScene(id, after ? i + 1 : i);
                  if (type === "asset") props.onAssign(p.scene.id, id);
                }}
              />
            ))}
          </div>
          {rows.map((lane, row) => (
            <div
              className={`track ${laneVolume(lanes, lane.track, lane.index) === 0 ? "muted-lane" : ""}`}
              key={laneId(lane)}
              onDragOver={(e) => e.preventDefault()}
              onDrop={(e) => {
                e.preventDefault();
                const { type, id } = parseDrag(e);
                if (type === "asset") props.onAddCue(id, lane.track, snapped(timeAt(e.clientX), edges()), lane.index);
              }}
            >
              {cues.filter((c) => c.track === lane.track && c.lane === lane.index).map((cue) => (
                <CueBlock
                  key={cue.id}
                  cue={cue}
                  asset={assets.find((a) => a.id === cue.assetId)}
                  scale={scale}
                  selected={selection?.type === "cue" && selection.id === cue.id}
                  onSelect={() => onSelect({ type: "cue", id: cue.id })}
                  voice={props.voice}
                  snap={(time) => snapped(time, edges(cue.id))}
                  rowAt={(dy) => {
                    const target = rows[Math.min(rows.length - 1, Math.max(0, row + Math.round(dy / ROW)))];
                    return { offset: rows.indexOf(target) - row, track: target.track, lane: target.index };
                  }}
                  onChange={(change) => props.onChangeCue(cue.id, change)}
                />
              ))}
            </div>
          ))}
          <Playhead playback={playback} scale={scale} scroller={scroller} />
        </div>
      </div>
    </section>
  );
}

const STEPS = [1000, 2000, 5000, 10_000, 15_000, 30_000, 60_000];

function Ruler({ total, scale, onSeek }: { total: number; scale: number; onSeek: (x: number) => void }) {
  const step = STEPS.find((s) => s * scale >= 56) ?? 120_000;
  const count = Math.floor(Math.max(total, 5000) / step) + 1;
  return (
    <div
      className="ruler"
      onPointerDown={(e) => {
        e.currentTarget.setPointerCapture(e.pointerId);
        onSeek(e.clientX);
      }}
      onPointerMove={(e) => e.currentTarget.hasPointerCapture(e.pointerId) && onSeek(e.clientX)}
    >
      {Array.from({ length: count }, (_, i) => (
        <span key={i} style={{ left: i * step * scale }}>{clock(i * step)}</span>
      ))}
    </div>
  );
}

function Playhead({ playback, scale, scroller }: { playback: Playback; scale: number; scroller: React.RefObject<HTMLDivElement | null> }) {
  const ref = useRef<HTMLDivElement>(null);
  useEffect(() => {
    const draw = () => {
      const x = playback.time * scale;
      if (ref.current) ref.current.style.transform = `translateX(${x}px)`;
      const box = scroller.current;
      if (playback.playing && box && (x < box.scrollLeft || x > box.scrollLeft + box.clientWidth - 40)) box.scrollLeft = x - 40;
    };
    draw();
    return playback.subscribe(draw);
  }, [playback, scale, scroller]);
  return <div className="playhead" ref={ref} aria-hidden />;
}

/** Suit le pointeur et n'enregistre qu'au relâchement. */
function usePointerDrag(onEnd: (dx: number, dy: number) => void) {
  const [moved, setMoved] = useState<{ x: number; y: number } | null>(null);
  const origin = useRef({ x: 0, y: 0 });
  return {
    dx: moved?.x ?? 0,
    dy: moved?.y ?? 0,
    handlers: {
      onPointerDown: (e: ReactPointerEvent<HTMLElement>) => {
        if (e.button !== 0) return;
        e.currentTarget.setPointerCapture(e.pointerId);
        origin.current = { x: e.clientX, y: e.clientY };
        setMoved({ x: 0, y: 0 });
      },
      onPointerMove: (e: ReactPointerEvent<HTMLElement>) => moved && setMoved({ x: e.clientX - origin.current.x, y: e.clientY - origin.current.y }),
      onPointerUp: () => {
        if (moved && (moved.x || moved.y)) onEnd(moved.x, moved.y);
        setMoved(null);
      },
      onPointerCancel: () => setMoved(null),
    },
  };
}

interface SceneBlockProps {
  placed: Placed;
  scale: number;
  poster: string | undefined;
  selected: boolean;
  onSelect: () => void;
  onCrossing: () => void;
  snap: (time: number) => number;
  onTrim: (change: Patch<"scene">) => void;
  onDropItem: (type: string, id: string, after: boolean) => void;
}

function SceneBlock({ placed, scale, poster, selected, snap, onSelect, onCrossing, onTrim, onDropItem }: SceneBlockProps) {
  const { scene, asset, number, start } = placed;
  const [over, setOver] = useState(false);
  const trimmedEnd = (dx: number) => ({ durationMs: Math.max(SHORTEST, snap(start + scene.durationMs + dx / scale) - start) });
  /** Retire le début du plan, ou le rend. Les plans suivants se recollent. */
  const trimmedStart = (dx: number) => {
    const film = asset?.category === "video";
    const by = Math.round(Math.min(scene.durationMs - SHORTEST, Math.max(film ? -scene.inMs : -Infinity, dx / scale)));
    return { durationMs: scene.durationMs - by, ...(film ? { inMs: scene.inMs + by } : {}) };
  };
  const right = usePointerDrag((dx) => dx && onTrim(trimmedEnd(dx)));
  const left = usePointerDrag((dx) => dx && onTrim(trimmedStart(dx)));
  const { durationMs } = right.dx ? trimmedEnd(right.dx) : left.dx ? trimmedStart(left.dx) : scene;
  const crossing = crossingMs(placed);
  return (
    <div
      className={`plan ${scene.state} ${placed.asset ? "filled" : ""} ${over ? "over" : ""}`}
      style={{ left: (left.dx ? start + scene.durationMs - durationMs : start) * scale, width: Math.max(10, durationMs * scale - 2) }}
      onDragOver={(e) => {
        e.preventDefault();
        setOver(true);
      }}
      onDragLeave={() => setOver(false)}
      onDrop={(e) => {
        e.preventDefault();
        e.stopPropagation();
        setOver(false);
        const box = e.currentTarget.getBoundingClientRect();
        const { type, id } = parseDrag(e);
        onDropItem(type, id, e.clientX > box.left + box.width / 2);
      }}
    >
      <button
        type="button"
        aria-pressed={selected}
        aria-label={`Plan ${number}, ${clock(scene.durationMs)}. ${scene.narration}`}
        draggable
        onDragStart={(e) => {
          e.dataTransfer.setData("text/plain", dragData("scene", scene.id));
          e.dataTransfer.effectAllowed = "move";
        }}
        onClick={onSelect}
      >
        <span className="plan-image" style={poster ? { backgroundImage: `url("${poster}")` } : undefined} />
        <span className="plan-text">{number}{scene.narration && `. ${scene.narration}`}</span>
      </button>
      {crossing > 0 && <span className="plan-crossing" title={transitionLabel[scene.transition]} style={{ width: Math.min(durationMs, crossing) * scale }} />}
      {number > 1 && (
        <button type="button" className="cut-button" aria-pressed={crossing > 0} aria-label={`Transition vers le plan ${number}`} title={`Transition : ${transitionLabel[scene.transition].toLowerCase()}`} onClick={onCrossing}>
          <Intersect size={14} weight={crossing > 0 ? "fill" : "regular"} aria-hidden />
        </button>
      )}
      {/* Sans preventDefault, WebKit commence une sélection et coupe le geste. */}
      <span className="handle start" title="Couper le début" onMouseDown={(e) => e.preventDefault()} {...left.handlers} />
      <span className="handle" title="Changer la durée" onMouseDown={(e) => e.preventDefault()} {...right.handlers} />
    </div>
  );
}

interface CueBlockProps {
  cue: Cue;
  asset: Asset | undefined;
  scale: number;
  selected: boolean;
  voice: Span[];
  snap: (time: number) => number;
  /** Piste visée par un déplacement vertical. */
  rowAt: (dy: number) => { offset: number; track: Track; lane: number };
  onSelect: () => void;
  onChange: (change: Patch<"cue">) => void;
}

function CueBlock({ cue, asset, scale, selected, voice, snap, rowAt, onSelect, onChange }: CueBlockProps) {
  const wave = useWaveform(asset?.hash);
  const file = asset?.durationMs ?? 0;
  const moved = (dx: number): Patch<"cue"> => {
    if (Math.abs(dx) < 4) return {};
    // Le début s'aimante d'abord, sinon la fin.
    const start = Math.round(cue.startMs + dx / scale);
    const [head, tail] = [snap(start), snap(start + cue.durationMs) - cue.durationMs];
    return { startMs: Math.max(0, head !== start ? head : tail) };
  };
  const trimmedStart = (dx: number): Patch<"cue"> => {
    // Un son répété recommence toujours au même endroit du fichier.
    const earliest = -Math.min(cue.startMs, cue.repeat ? Infinity : cue.inMs);
    const by = Math.round(Math.min(cue.durationMs - SHORTEST, Math.max(earliest, snap(cue.startMs + dx / scale) - cue.startMs)));
    return { startMs: cue.startMs + by, durationMs: cue.durationMs - by, ...(cue.repeat ? {} : { inMs: cue.inMs + by }) };
  };
  const trimmedEnd = (dx: number): Patch<"cue"> => ({
    durationMs: Math.round(Math.min(cue.repeat ? Infinity : file - cue.inMs, Math.max(SHORTEST, snap(cue.startMs + cue.durationMs + dx / scale) - cue.startMs))),
  });
  const body = usePointerDrag((dx, dy) => {
    const { offset, track, lane } = rowAt(dy);
    const change = { ...moved(dx), ...(offset ? { track, lane } : {}) };
    if (Object.keys(change).length > 0) onChange(change);
  });
  const left = usePointerDrag((dx) => dx && onChange(trimmedStart(dx)));
  const right = usePointerDrag((dx) => dx && onChange(trimmedEnd(dx)));
  const shown: Cue = { ...cue, ...(body.dx ? moved(body.dx) : left.dx ? trimmedStart(left.dx) : right.dx ? trimmedEnd(right.dx) : {}) };
  const width = Math.max(8, shown.durationMs * scale);
  return (
    <div className="cue-box" style={{ left: shown.startMs * scale, width, transform: body.dy ? `translateY(${rowAt(body.dy).offset * ROW}px)` : undefined, zIndex: body.dy ? 1 : undefined }}>
      <button
        type="button"
        className="cue"
        aria-pressed={selected}
        aria-label={`${trackLabel[cue.track]}, ${cue.title}`}
        title={cue.title}
        onClick={onSelect}
        {...body.handlers}
      >
        {wave && wave.length > 0 ? <Wave levels={wave} cue={shown} file={file} voice={voice} width={width} /> : <span className="ellipsis">{cue.title}</span>}
      </button>
      <span className="handle start" title="Couper le début" onMouseDown={(e) => e.preventDefault()} {...left.handlers} />
      <span className="handle" title="Couper la fin" onMouseDown={(e) => e.preventDefault()} {...right.handlers} />
    </div>
  );
}

const HEIGHT = 28;

/** Niveaux tels qu'on les entend : les fondus et la place laissée à la voix se voient. */
function Wave({ levels, cue, file, voice, width }: { levels: number[]; cue: Cue; file: number; voice: Span[]; width: number }) {
  const bars = Math.min(1500, Math.max(1, Math.floor(width / 3)));
  const step = cue.durationMs / bars;
  const round = Math.max(100, file - cue.inMs);
  let path = "";
  for (let i = 0; i < bars; i++) {
    const from = ((cue.inMs + (cue.repeat ? (i * step) % round : i * step)) / 1000) * WAVE_RATE;
    const a = Math.floor(from);
    const b = Math.max(a + 1, Math.floor(from + (step / 1000) * WAVE_RATE));
    const gain = cue.volume > 0 ? gainAt(cue, cue.startMs + (i + 0.5) * step, voice) / cue.volume : 0;
    const level = (Math.max(0, ...levels.slice(a, b)) / 255) * gain;
    const half = Math.max(0.6, level * (HEIGHT / 2 - 1));
    path += `M${((i + 0.5) / bars) * width} ${HEIGHT / 2 - half}V${HEIGHT / 2 + half}`;
  }
  return (
    <svg width={width} height={HEIGHT} aria-hidden>
      <path d={path} stroke="currentColor" strokeWidth={1.6} />
    </svg>
  );
}
