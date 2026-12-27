import { useEffect, useRef, useState, type DragEvent, type PointerEvent as ReactPointerEvent } from "react";
import { MagnifyingGlassMinus, MagnifyingGlassPlus, Plus } from "@phosphor-icons/react";
import { useWaveform, type MediaUrls } from "../../data/hooks";
import { trackLabel } from "../../domain/labels";
import { clock, type Placed } from "../../domain/timeline";
import type { Asset, Cue, Track } from "../../domain/types";
import { Button, IconButton } from "../../ui/controls";
import type { Playback } from "./playback";

export type Selection = { type: "scene" | "cue"; id: string } | null;

/** Glisser-déposer interne : « scene:id » ou « asset:id ». */
export const dragData = (type: "scene" | "asset", id: string) => `${type}:${id}`;
const parseDrag = (e: DragEvent) => {
  const [type, id] = e.dataTransfer.getData("text/plain").split(":");
  return { type, id };
};

const TRACKS: Track[] = ["voice", "music", "sfx"];
const WAVE_RATE = 25;
const SHORTEST = 300;

interface Props {
  placed: Placed[];
  cues: Cue[];
  assets: Asset[];
  total: number;
  playback: Playback;
  urls: MediaUrls;
  selection: Selection;
  onSelect: (selection: Selection) => void;
  onMoveScene: (id: string, before: number) => void;
  onResizeScene: (id: string, durationMs: number) => void;
  onAssign: (sceneId: string, assetId: string) => void;
  onAddScene: () => void;
  onAddSceneWith: (assetId: string) => void;
  onAddCue: (assetId: string, track: Track, startMs: number) => void;
  onMoveCue: (id: string, startMs: number) => void;
}

export function Timeline(props: Props) {
  const { placed, cues, assets, total, playback, urls, selection, onSelect } = props;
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

  return (
    <section className="timeline" aria-label="Ligne de temps">
      <div className="track-names">
        <div className="ruler-tools">
          <IconButton label="Réduire l’échelle" icon={MagnifyingGlassMinus} disabled={zoom <= 1} onClick={() => setZoom(Math.max(1, zoom / 1.6))} />
          <IconButton label="Agrandir l’échelle" icon={MagnifyingGlassPlus} disabled={zoom >= 16} onClick={() => setZoom(Math.min(16, zoom * 1.6))} />
        </div>
        <div className="track-name plans">
          Plans
          <Button icon={Plus} onClick={props.onAddScene}>Plan</Button>
        </div>
        {TRACKS.map((track) => <div className="track-name" key={track}>{trackLabel[track]}</div>)}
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
                onResize={(ms) => props.onResizeScene(p.scene.id, ms)}
                onDropItem={(type, id, after) => {
                  if (type === "scene") props.onMoveScene(id, after ? i + 1 : i);
                  if (type === "asset") props.onAssign(p.scene.id, id);
                }}
              />
            ))}
          </div>
          {TRACKS.map((track) => (
            <div
              className="track"
              key={track}
              onDragOver={(e) => e.preventDefault()}
              onDrop={(e) => {
                e.preventDefault();
                const { type, id } = parseDrag(e);
                if (type === "asset") props.onAddCue(id, track, Math.round(timeAt(e.clientX)));
              }}
            >
              {cues.filter((c) => c.track === track).map((cue) => (
                <CueBlock
                  key={cue.id}
                  cue={cue}
                  asset={assets.find((a) => a.id === cue.assetId)}
                  scale={scale}
                  selected={selection?.type === "cue" && selection.id === cue.id}
                  onSelect={() => onSelect({ type: "cue", id: cue.id })}
                  onMove={(ms) => props.onMoveCue(cue.id, ms)}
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
function usePointerDrag(onEnd: (dx: number) => void) {
  const [dx, setDx] = useState<number | null>(null);
  const origin = useRef(0);
  return {
    dx: dx ?? 0,
    handlers: {
      onPointerDown: (e: ReactPointerEvent<HTMLElement>) => {
        if (e.button !== 0) return;
        e.currentTarget.setPointerCapture(e.pointerId);
        origin.current = e.clientX;
        setDx(0);
      },
      onPointerMove: (e: ReactPointerEvent<HTMLElement>) => dx !== null && setDx(e.clientX - origin.current),
      onPointerUp: () => {
        if (dx) onEnd(dx);
        setDx(null);
      },
      onPointerCancel: () => setDx(null),
    },
  };
}

interface SceneBlockProps {
  placed: Placed;
  scale: number;
  poster: string | undefined;
  selected: boolean;
  onSelect: () => void;
  onResize: (durationMs: number) => void;
  onDropItem: (type: string, id: string, after: boolean) => void;
}

function SceneBlock({ placed, scale, poster, selected, onSelect, onResize, onDropItem }: SceneBlockProps) {
  const { scene, number, start } = placed;
  const [over, setOver] = useState(false);
  const duration = (dx: number) => Math.max(SHORTEST, Math.round(scene.durationMs + dx / scale));
  const { dx, handlers } = usePointerDrag((d) => onResize(duration(d)));
  return (
    <div
      className={`plan ${scene.state} ${placed.asset ? "filled" : ""} ${over ? "over" : ""}`}
      style={{ left: start * scale, width: Math.max(10, duration(dx) * scale - 2) }}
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
      {/* Sans preventDefault, WebKit commence une sélection et coupe le geste. */}
      <span className="handle" title="Changer la durée" onMouseDown={(e) => e.preventDefault()} {...handlers} />
    </div>
  );
}

interface CueBlockProps {
  cue: Cue;
  asset: Asset | undefined;
  scale: number;
  selected: boolean;
  onSelect: () => void;
  onMove: (startMs: number) => void;
}

function CueBlock({ cue, asset, scale, selected, onSelect, onMove }: CueBlockProps) {
  const wave = useWaveform(asset?.hash);
  const start = (dx: number) => Math.max(0, Math.round(cue.startMs + dx / scale));
  const { dx, handlers } = usePointerDrag((d) => onMove(start(d)));
  const width = Math.max(8, cue.durationMs * scale);
  return (
    <button
      type="button"
      className="cue"
      aria-pressed={selected}
      aria-label={`${trackLabel[cue.track]}, ${cue.title}`}
      title={cue.title}
      style={{ left: start(dx) * scale, width }}
      onClick={onSelect}
      {...handlers}
    >
      {wave && wave.length > 0 ? <Wave levels={wave} cue={cue} width={width} /> : <span className="ellipsis">{cue.title}</span>}
    </button>
  );
}

const HEIGHT = 28;

function Wave({ levels, cue, width }: { levels: number[]; cue: Cue; width: number }) {
  const from = (cue.inMs / 1000) * WAVE_RATE;
  const span = (cue.durationMs / 1000) * WAVE_RATE;
  const bars = Math.min(1500, Math.max(1, Math.floor(width / 3)));
  let path = "";
  for (let i = 0; i < bars; i++) {
    const a = Math.floor(from + (i / bars) * span);
    const b = Math.max(a + 1, Math.floor(from + ((i + 1) / bars) * span));
    const level = Math.max(0, ...levels.slice(a, b)) / 255;
    const half = Math.max(0.6, level * (HEIGHT / 2 - 1));
    path += `M${((i + 0.5) / bars) * width} ${HEIGHT / 2 - half}V${HEIGHT / 2 + half}`;
  }
  return (
    <svg width={width} height={HEIGHT} aria-hidden>
      <path d={path} stroke="currentColor" strokeWidth={1.6} />
    </svg>
  );
}
