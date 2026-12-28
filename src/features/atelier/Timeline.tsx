import { useCallback, useEffect, useLayoutEffect, useMemo, useRef, useState, type CSSProperties, type DragEvent, type PointerEvent as ReactPointerEvent, type ReactNode } from "react";
import { BookmarkSimple, Code, FilmStrip, ImageSquare, Intersect, Microphone, MusicNotes, PencilLine, Plus, SpeakerHigh, SpeakerSlash, Stack, TextT, Waveform, type Icon } from "@phosphor-icons/react";
import { useWaveform, type MediaUrls } from "../../data/hooks";
import { effectLabel, entranceLabel, filterLabel, idleLabel, modeLabel, trackLabel, transitionLabel } from "../../domain/labels";
import { clock, coverKind, coverNames, coverTitle, laneVolume, lanesOf, type CoverKind, type Placed, isFilled } from "../../domain/timeline";
import { coverPlace, cuttable, soundPlace, type Clip as Piece, type PlacedMarker } from "../../domain/clips";
import { gainAt } from "../../domain/mix";
import { shiftFraming } from "../../domain/picture";
import type { Asset, Cue, Lane, Layer, Marker, Patch, Span, Track } from "../../domain/types";
import { Button, IconButton } from "../../ui/controls";
import { usePanel } from "../../ui/panels";
import { usePreferences } from "../../ui/preferences";
import { crossingMs } from "./crossing";
import type { Playback } from "./playback";
import { Aim, ToolBar, type Tool, type ToolActions } from "./Tools";

/** Une piste se nomme « voice:0 ». */
export type Selection = { type: "scene" | "cue" | "lane" | "layer" | "marker"; id: string; /** Ouvre les réglages de transition du plan. */ transition?: boolean } | null;
export const laneId = (lane: Lane) => `${lane.track}:${lane.index}`;

/** Glisser-déposer interne : « scene:id » ou « asset:id ». L’identifiant peut dire d’où vient le fichier : « bruit/pop ». */
export const dragData = (type: "scene" | "asset", id: string) => `${type}:${id}`;
const parseDrag = (e: DragEvent) => {
  const [type, id] = e.dataTransfer.getData("text/plain").split(":");
  return { type, id };
};

const WAVE_RATE = 25;
const SHORTEST = 300;
const ROW = 34;
/** Barre d'outils. */
const BAR = 38;
/** Hauteur des pistes d'images : toutes la même, plans compris. */
const TALL = { min: 40, usual: 52, max: 96 };
/** Distance à laquelle un bord s'aimante, en pixels. */
const MAGNET = 10;
/** Zoom le plus fort, en pixels par milliseconde : une image occupe alors 13 pixels. */
const CLOSEST = 0.4;
/** Pas du morceau dessiné autour de ce qui est visible, en pixels. */
const CHUNK = 600;
/** Près d'un bord, la ligne de temps défile toute seule. */
const EDGE = 36;

/** Partie de la ligne de temps à dessiner, en pixels. */
const TRACK_ICONS: Record<Track, Icon> = { voice: Microphone, music: MusicNotes, sfx: Waveform };

/** « Texte 2 » : l'icône du texte, puis 2. */
function CoverGlyph({ name }: { name: string }) {
  const [, word, number] = name.match(/^(.*?)(?: (\d+))?$/)!;
  const kind = (Object.keys(coverNames) as CoverKind[]).find((k) => coverNames[k] === word);
  const Glyph = kind ? COVER_ICONS[kind] : Stack;
  return <span className="lane-name"><Glyph size={18} aria-label={name} />{number && <small>{number}</small>}</span>;
}

interface View {
  from: number;
  to: number;
}

interface Props extends ToolActions {
  tool: Tool;
  clips: Piece[];
  placed: Placed[];
  cues: Cue[];
  layers: Layer[];
  markers: PlacedMarker[];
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
  onAddLayer: (assetId: string, startMs: number, lane: number) => void;
  /** Pose un texte ou un dessin au curseur. */
  onAddCard: (kind: "text" | "drawing" | "code") => void;
  onChangeLayer: (id: string, change: Patch<"layer">) => void;
  onChangeMarker: (id: string, change: Partial<Marker>) => void;
  /** Plan à montrer en grand, même très court. */
  reveal: { id: string } | null;
  onAddLane: (track: Track) => void;
  onMute: (lane: Lane) => void;
  onChangeCue: (id: string, change: Patch<"cue">) => void;
  /** Sans piste : toutes. */
  onCut: (time: number, place: string | null) => void;
  onMark: (startMs: number, durationMs: number, place: string) => void;
  /** Autre passage du même fichier : montré pendant le geste, gardé à la fin. */
  onSlip: (type: "scene" | "cue" | "layer", id: string, inMs: number, done: boolean) => void;
  /** Montre tout le montage à chaque changement. */
  whole: number;
  voice: Span[];
}

export function Timeline(props: Props) {
  const { tool, clips, placed, cues, layers, markers, lanes, assets, total, playback, urls, selection, onSelect } = props;
  const rows = lanesOf(lanes, cues);
  // Le calque du dessus est aussi en haut de la ligne de temps.
  // Une piste libre attend toujours au-dessus des autres.
  const covers = Array.from({ length: Math.max(0, ...layers.map((l) => l.lane)) + 2 }, (_, i) => i).reverse();
  const { size } = usePanel("timeline");
  const { magnet } = usePreferences();
  const free = markers.filter((m) => !m.on);
  const area = useRef<HTMLDivElement>(null);
  const spare = size - BAR - 13 - 26 - (free.length > 0 ? 24 : 0) - ROW;
  // Tout montrer si possible, sinon au moins les images jusqu'aux plans : les sons se font défiler.
  const roomy = Math.floor((spare - ROW * rows.length) / covers.length);
  const tall = Math.min(TALL.max, Math.max(TALL.min, roomy, Math.min(TALL.usual, Math.floor(spare / covers.length))));
  const coverTop = (row: number) => (row === 0 ? 0 : ROW + (row - 1) * tall);
  const activeCover = selection?.type === "layer" ? (layers.find((l) => l.id === selection.id)?.lane ?? -1) : -1;
  const chosenCue = selection?.type === "cue" ? cues.find((c) => c.id === selection.id) : undefined;
  const names = coverTracks(layers, covers.length - 1);
  const scroller = useRef<HTMLDivElement>(null);
  const [width, setWidth] = useState(800);
  const [zoom, setZoom] = useState(1);
  useEffect(() => {
    const element = scroller.current!;
    const look = () => {
      const from = Math.max(0, Math.floor(element.scrollLeft / CHUNK) - 1) * CHUNK;
      const to = (Math.ceil((element.scrollLeft + element.clientWidth) / CHUNK) + 1) * CHUNK;
      setView((now) => (now.from === from && now.to === to ? now : { from, to }));
    };
    const observer = new ResizeObserver(() => {
      setWidth(element.clientWidth);
      look();
    });
    observer.observe(element);
    element.addEventListener("scroll", look, { passive: true });
    return () => {
      observer.disconnect();
      element.removeEventListener("scroll", look);
    };
  }, []);
  const [view, setView] = useState<View>({ from: 0, to: 2 * CHUNK });
  // À l'échelle 1, tout le montage tient dans la largeur.
  const whole = Math.max(200, width - 60) / Math.max(total, 5000);
  const closest = Math.max(1, CLOSEST / whole);
  const scale = Math.min(zoom, closest) * whole;

  /** Instant qui doit rester au même endroit de l'écran pendant un zoom. */
  const anchor = useRef<{ time: number; x: number } | null>(null);
  const latest = useRef({ scale, closest, whole });
  useLayoutEffect(() => {
    latest.current = { scale, closest, whole };
    const [held, box] = [anchor.current, scroller.current];
    anchor.current = null;
    if (held && box) box.scrollLeft = held.time * scale - held.x;
  }, [scale, closest, whole]);
  /** Sans endroit donné, le zoom se fait autour du curseur s'il est visible. */
  const zoomBy = useCallback((factor: number, clientX?: number) => {
    const box = scroller.current!;
    const { scale: now, closest: most } = latest.current;
    const head = playback.time * now - box.scrollLeft;
    const x = clientX !== undefined ? clientX - box.getBoundingClientRect().left : head >= 0 && head <= box.clientWidth ? head : box.clientWidth / 2;
    const next = Math.min(most, Math.max(1, (now / latest.current.whole) * factor));
    if (Math.abs(next * latest.current.whole - now) < now * 1e-4) return;
    anchor.current = { time: (box.scrollLeft + x) / now, x };
    setZoom(next);
  }, [playback]);
  useEffect(() => {
    // Plusieurs crans de molette dans la même image d'écran ne font qu'un seul dessin.
    const box = scroller.current!;
    let [frame, turned, at] = [0, 0, 0];
    const onWheel = (e: WheelEvent) => {
      const by = (e.deltaY || e.deltaX) * (e.deltaMode === 1 ? 32 : e.deltaMode === 2 ? 400 : 1);
      if (e.ctrlKey || e.metaKey) {
        e.preventDefault();
        turned += by;
        at = e.clientX;
        frame ||= requestAnimationFrame(() => {
          zoomBy(Math.exp(-Math.min(400, Math.max(-400, turned)) * 0.0022), at);
          [frame, turned] = [0, 0];
        });
      } else if (e.shiftKey) {
        e.preventDefault();
        box.scrollLeft += by;
      }
    };
    box.addEventListener("wheel", onWheel, { passive: false });
    return () => {
      cancelAnimationFrame(frame);
      box.removeEventListener("wheel", onWheel);
    };
  }, [zoomBy]);
  // Avec beaucoup de pistes, la ligne de temps s'ouvre sur les plans, tout en bas des images.
  useEffect(() => {
    const plans = scroller.current?.querySelector<HTMLElement>(".track.plans");
    const box = scroller.current?.parentElement;
    if (plans && box) box.scrollTop = Math.max(0, BAR + plans.offsetTop + plans.offsetHeight + 13 - box.clientHeight);
  }, []);
  const { reveal, whole: asked } = props;
  useEffect(() => setZoom(1), [asked]);
  useEffect(() => {
    const p = placed.find((s) => s.scene.id === reveal?.id);
    if (!p) return;
    anchor.current = { time: (p.start + p.end) / 2, x: scroller.current!.clientWidth / 2 };
    setZoom(Math.min(latest.current.closest, Math.max(1, 120 / (p.end - p.start) / latest.current.whole)));
  }, [reveal]);

  const timeAt = (clientX: number) => {
    const box = scroller.current!.getBoundingClientRect();
    return Math.max(0, (clientX - box.left + scroller.current!.scrollLeft) / scale);
  };
  const scrub = useScrub(playback, scroller, latest);

  /** Aimante un instant au bord le plus proche. */
  const snapped = (time: number, points: number[]) => {
    if (!magnet) return Math.round(time);
    const near = points.reduce((best, p) => (Math.abs(p - time) < Math.abs(best - time) ? p : best), Infinity);
    return Math.abs(near - time) * scale <= MAGNET ? Math.round(near) : Math.round(time);
  };
  const edges = (except?: string) => [0, playback.time, ...placed.map((p) => p.end), ...markers.filter((m) => m.id !== except).flatMap((m) => [m.startMs, m.startMs + m.durationMs]), ...[...cues, ...layers].filter((c) => c.id !== except).flatMap((c) => [c.startMs, c.startMs + c.durationMs])];
  const marksOn = (id: string) => (origin: number) => markers.filter((m) => m.on === id).map((marker) => markBlock(marker, origin));
  const markBlock = (marker: PlacedMarker, origin = 0) => (
    <MarkBlock
      key={marker.id}
      marker={marker}
      origin={origin}
      scale={scale}
      selected={selection?.type === "marker" && selection.id === marker.id}
      snap={(time) => snapped(time, edges(marker.id))}
      onSelect={() => {
        onSelect({ type: "marker", id: marker.id });
        playback.seek(marker.startMs);
      }}
      onChange={(change) => props.onChangeMarker(marker.id, change)}
    />
  );
  const slip = tool === "slip";

  return (
    <section className="timeline" aria-label="Ligne de temps" style={{ "--rows": rows.length, "--covers": covers.length - 1, "--tall": `${tall}px`, "--marks": free.length > 0 ? "24px" : "0px" } as CSSProperties}>
      <ToolBar
        tool={tool}
        chosen={selection !== null && ["scene", "cue", "layer"].includes(selection.type)}
        deletable={selection !== null && selection.type !== "lane"}
        zoomed={zoom > 1}
        closest={zoom >= closest}
        onZoom={(factor) => (factor === null ? setZoom(1) : zoomBy(factor))}
        onTool={props.onTool}
        onSplit={props.onSplit}
        onKeep={props.onKeep}
        onDuplicate={props.onDuplicate}
        onDelete={props.onDelete}
      />
      <div className="track-names">
        <div className="ruler-tools"></div>
        <div className="mark-name">{free.length > 0 && <span data-tip="Repères"><BookmarkSimple size={15} aria-label="Repères" /></span>}</div>
        <div className="track-name adds">
          <Button icon={TextT} title="Poser un texte au curseur (T)" onClick={() => props.onAddCard("text")}>Texte</Button>
          <Button icon={PencilLine} title="Poser une flèche, un cadre ou un pictogramme au curseur" onClick={() => props.onAddCard("drawing")}>Dessin</Button>
          <Button icon={Code} title="Poser un éditeur où ton code se tape tout seul" onClick={() => props.onAddCard("code")}>Code</Button>
        </div>
        {covers.slice(1).map((lane) => (
          <div className={`track-name tall ${lane === activeCover ? "active" : ""}`} key={lane} data-tip={`${names[lane]}. Une piste plus haute passe devant les autres`}><CoverGlyph name={names[lane]} /></div>
        ))}
        <div className={`track-name plans ${selection?.type === "scene" ? "active" : ""}`}>
          <span data-tip="Plans"><FilmStrip size={18} aria-label="Plans" /></span>
          <IconButton label="Ajouter un plan" icon={Plus} onClick={props.onAddScene} />
        </div>
        {rows.map((lane) => {
          const Glyph = TRACK_ICONS[lane.track];
          const several = rows.filter((l) => l.track === lane.track).length > 1;
          const name = `${trackLabel[lane.track]}${several ? ` ${lane.index + 1}` : ""}`;
          return (
            <div className="track-name" key={laneId(lane)}>
              <button type="button" className="lane-name" aria-pressed={selection?.type === "lane" && selection.id === laneId(lane)} aria-label={`Régler la piste ${name}`} data-tip={`Régler la piste ${name}`} onClick={() => onSelect({ type: "lane", id: laneId(lane) })}><Glyph size={18} aria-hidden />{several && <small>{lane.index + 1}</small>}</button>
              {lane.index === 0 && <IconButton label={`Ajouter une piste ${trackLabel[lane.track]}`} icon={Plus} onClick={() => props.onAddLane(lane.track)} />}
              <IconButton label={lane.muted ? `Remettre le son de ${name}` : `Couper le son de ${name}`} aria-pressed={lane.muted} icon={lane.muted ? SpeakerSlash : SpeakerHigh} onClick={() => props.onMute(lane)} />
            </div>
          );
        })}
      </div>
      <div className="track-scroll" ref={scroller}>
        <div
          className="tracks"
          ref={area}
          data-tool={tool}
          style={{ width: Math.max(width, total * scale + 60) }}
          onPointerDown={(e) => {
            // Un clic dans le vide déplace le curseur et ferme les réglages.
            const target = e.target as HTMLElement;
            if (e.button !== 0 || !target.classList.contains("track")) return;
            onSelect(null);
            scrub(e);
          }}
        >
          <Ruler total={total} scale={scale} view={view} onScrub={scrub} />
          <div className="marks" data-place="">
            {free.map((marker) => markBlock(marker))}
          </div>
          {covers.map((lane, row) => (
            <div
              data-place={coverPlace(lane)}
              className={`track covers ${row > 0 ? "tall" : ""} ${lane === activeCover ? "active" : ""}`}
              key={lane}
              onDragOver={(e) => e.preventDefault()}
              onDrop={(e) => {
                e.preventDefault();
                const { type, id } = parseDrag(e);
                if (type === "asset") props.onAddLayer(id, snapped(timeAt(e.clientX), edges()), lane);
              }}
            >
              {lane === 0 && layers.length === 0 && <span className="track-hint">Glisse ici une image, un GIF ou une vidéo à poser par-dessus les plans</span>}
              {layers.filter((l) => l.lane === lane).map((layer) => {
                const asset = assets.find((a) => a.id === layer.assetId);
                const [kind, name] = [coverKind(layer), coverTitle(layer)];
                const Glyph = COVER_ICONS[kind];
                const last = layer.repeat ? 0 : layer.inMs + layer.durationMs;
                return (
                  <Block
                    key={layer.id}
                    tone={kind}
                    item={kind !== "media" || asset?.category === "image" ? { ...layer, repeat: true } : layer}
                    label={`${coverNames[kind]}, ${name}`}
                    title={name}
                    file={asset?.durationMs ?? 0}
                    scale={scale}
                    selected={selection?.type === "layer" && selection.id === layer.id}
                    onSelect={() => {
                      onSelect({ type: "layer", id: layer.id });
                      if (playback.time < layer.startMs || playback.time >= layer.startMs + layer.durationMs) playback.seek(layer.startMs + Math.min(layer.motionMs, layer.durationMs / 2));
                    }}
                    snap={(time) => snapped(time, edges(layer.id))}
                    rowAt={(dy) => {
                      const y = coverTop(row) + tall / 2 + dy;
                      const target = y < ROW ? 0 : Math.min(covers.length - 1, 1 + Math.floor((y - ROW) / tall));
                      return { shift: coverTop(target) - coverTop(row), place: { lane: covers.length - 1 - target } };
                    }}
                    onChange={(change) => props.onChangeLayer(layer.id, change)}
                    marks={marksOn(layer.id)}
                    onSlip={slip ? (inMs, done) => props.onSlip("layer", layer.id, inMs, done) : undefined}
                  >
                    {(_, width) => (
                      <Footage
                        asset={asset}
                        poster={urls.poster(asset?.hash)}
                        first={asset?.category === "video" ? urls.moment(asset.hash, layer.inMs) : undefined}
                        last={asset?.category === "video" ? urls.moment(asset.hash, lastFrame(asset, last)) : undefined}
                        width={width}
                        height={tall}
                        icon={kind === "media" ? undefined : Glyph}
                        name={name}
                        note={[entranceLabel[layer.entrance], layer.idle !== "none" && idleLabel[layer.idle], ...looksOf(layer)].filter((t) => t && t !== entranceLabel.none).join(" / ")}
                        mode={layer.mode === "normal" ? undefined : modeLabel[layer.mode]}
                      />
                    )}
                  </Block>
                );
              })}
            </div>
          ))}
          <div
            data-place="plans"
            className={`track plans ${selection?.type === "scene" ? "active" : ""}`}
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
                urls={urls}
                tall={tall}
                selected={selection?.type === "scene" && selection.id === p.scene.id}
                onSelect={() => {
                  onSelect({ type: "scene", id: p.scene.id });
                  // Après la transition : on voit le plan choisi, pas le précédent.
                  if (playback.time < p.start || playback.time >= p.end) playback.seek(Math.min(p.start + crossingMs(p), p.end - 1));
                }}
                onCrossing={() => onSelect({ type: "scene", id: p.scene.id, transition: true })}
                snap={(time) => snapped(time, [playback.time, ...[...cues, ...layers, ...free].flatMap((c) => [c.startMs, c.startMs + c.durationMs])])}
                onTrim={(change) => props.onTrimScene(p.scene.id, change)}
                marks={marksOn(p.scene.id)}
                onSlip={slip ? (inMs, done) => props.onSlip("scene", p.scene.id, inMs, done) : undefined}
                onDropItem={(type, id, after) => {
                  if (type === "scene") props.onMoveScene(id, after ? i + 1 : i);
                  if (type === "asset") props.onAssign(p.scene.id, id);
                }}
              />
            ))}
          </div>
          {rows.map((lane, row) => (
            <div
              data-place={soundPlace(lane.track, lane.index)}
              className={`track ${chosenCue?.track === lane.track && chosenCue.lane === lane.index ? "active" : ""} ${laneVolume(lanes, lane.track, lane.index) === 0 ? "muted-lane" : ""}`}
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
                  view={view}
                  selected={selection?.type === "cue" && selection.id === cue.id}
                  onSelect={() => onSelect({ type: "cue", id: cue.id })}
                  voice={props.voice}
                  snap={(time) => snapped(time, edges(cue.id))}
                  rowAt={(dy) => {
                    const target = rows[Math.min(rows.length - 1, Math.max(0, row + Math.round(dy / ROW)))];
                    return { shift: (rows.indexOf(target) - row) * ROW, place: { track: target.track, lane: target.index } };
                  }}
                  onChange={(change) => props.onChangeCue(cue.id, change)}
                  marks={marksOn(cue.id)}
                  onSlip={slip ? (inMs, done) => props.onSlip("cue", cue.id, inMs, done) : undefined}
                />
              ))}
            </div>
          ))}
          <Playhead playback={playback} scale={scale} scroller={scroller} onScrub={scrub} />
          {(tool === "blade" || tool === "marker") && (
            <Aim
              tool={tool}
              area={area}
              scale={scale}
              timeAt={(x) => snapped(timeAt(x), edges())}
              cuts={(time, place) => clips.some((c) => (place === null || c.place === place) && cuttable(c, time))}
              onCut={props.onCut}
              onMark={props.onMark}
            />
          )}
        </div>
      </div>
    </section>
  );
}

/** Encre lisible sur cette couleur. */
const contrast = (hex: string) => {
  const [r, g, b] = [1, 3, 5].map((i) => parseInt(hex.slice(i, i + 2), 16));
  return 0.3 * r + 0.59 * g + 0.11 * b > 140 ? "#1E1C1B" : "#FBFAF6";
};

/** L'image juste avant la coupe, sans dépasser la fin du fichier. */
const lastFrame = (asset: Asset, endMs: number) => Math.max(0, Math.min(endMs, asset.durationMs - 100) - 100);
const looksOf = ({ grade, effects }: Pick<Layer, "grade" | "effects">) => [grade.filter !== "none" && filterLabel[grade.filter], ...effects.map((e) => effectLabel[e.kind])];

interface FootageProps {
  asset: Asset | undefined;
  poster: string | undefined;
  first: string | undefined;
  last: string | undefined;
  width: number;
  height: number;
  icon?: Icon;
  name: string;
  /** Effets posés dessus. */
  note: string;
  mode?: string;
}

/** Un bloc d'images : la première et la dernière à chaque bout, son nom et ses effets en haut, son mélange en bas. */
function Footage({ asset, poster, first, last, width, height, icon: Glyph, name, note, mode }: FootageProps) {
  // Une image pas encore faite laisse voir celle du dessous.
  const paint = (url: string | undefined) => ({ backgroundImage: [url, poster].filter(Boolean).map((u) => `url("${u}")`).join(", ") || undefined });
  const wide = Math.round(height * (asset && asset.height > 0 ? Math.min(2, asset.width / asset.height) : 9 / 16));
  const both = width >= wide * 2;
  return (
    <span className="footage">
      {poster && <span className="frame" style={{ width: both ? wide : "100%", ...paint(first) }} />}
      {poster && both && <span className="frame end" style={{ width: wide, ...paint(last) }} />}
      {width >= 24 && <span className="footage-name">{Glyph && <Glyph size={12} aria-hidden />}<span>{name}</span></span>}
      {width >= 24 && note && (!mode || height >= 48) && <span className="footage-note">{note}</span>}
      {width >= 24 && mode && <span className="footage-mode">{mode}</span>}
    </span>
  );
}

const COVER_ICONS: Record<CoverKind, Icon> = { media: ImageSquare, text: TextT, drawing: PencilLine, code: Code };

/** Nom de chaque piste au-dessus des plans, d'après ce qu'elle contient. */
function coverTracks(layers: Layer[], count: number): string[] {
  const kinds = Array.from({ length: count }, (_, lane) => {
    const found = new Set(layers.filter((l) => l.lane === lane).map(coverKind));
    return found.size === 1 ? coverNames[[...found][0]] : found.size > 1 ? "Mélange" : count === 1 ? coverNames.media : "Piste libre";
  });
  return kinds.map((name, lane) => (kinds.filter((k) => k === name).length > 1 ? `${name} ${kinds.slice(0, lane + 1).filter((k) => k === name).length}` : name));
}

const STEPS = [100, 200, 500, 1000, 2000, 5000, 10_000, 15_000, 30_000, 60_000];

type Scrub = (e: ReactPointerEvent<HTMLElement>) => void;

/** Déplace le curseur avec la souris, au plus une fois par image d'écran, et défile près des bords. */
function useScrub(playback: Playback, scroller: React.RefObject<HTMLDivElement | null>, latest: React.RefObject<{ scale: number }>): Scrub {
  const stop = useRef(() => {});
  useEffect(() => () => stop.current(), []);
  return useCallback((e) => {
    const box = scroller.current;
    if (e.button !== 0 || !box) return;
    // Sans preventDefault, WebKit commence une sélection et coupe le geste.
    e.preventDefault();
    stop.current();
    const resume = playback.playing;
    if (resume) playback.pause();
    const { pointerId } = e;
    let [x, frame, moved] = [e.clientX, 0, false];
    const step = () => {
      const { left, width } = box.getBoundingClientRect();
      const at = x - left;
      // Un simple clic près du bord ne fait rien défiler.
      const over = !moved ? 0 : at < EDGE ? at - EDGE : at > width - EDGE ? at - width + EDGE : 0;
      if (over < 0 || (over > 0 && playback.time < playback.total)) box.scrollLeft += Math.max(-24, Math.min(24, over / 3));
      const time = Math.min(playback.total, Math.max(0, (Math.min(width, Math.max(0, at)) + box.scrollLeft) / latest.current.scale));
      if (Math.abs(time - playback.time) > 0.5) playback.seek(time);
      frame = requestAnimationFrame(step);
    };
    const move = (event: PointerEvent) => {
      if (event.pointerId !== pointerId) return;
      moved ||= Math.abs(event.clientX - x) > 2;
      x = event.clientX;
    };
    const end = () => {
      stop.current();
      if (resume) playback.play();
    };
    stop.current = () => {
      cancelAnimationFrame(frame);
      window.removeEventListener("pointermove", move);
      window.removeEventListener("pointerup", end);
      window.removeEventListener("pointercancel", end);
      document.body.classList.remove("scrubbing");
      stop.current = () => {};
    };
    e.currentTarget.setPointerCapture(pointerId);
    window.addEventListener("pointermove", move);
    window.addEventListener("pointerup", end);
    window.addEventListener("pointercancel", end);
    document.body.classList.add("scrubbing");
    // Tout de suite : un simple clic peut finir avant la prochaine image.
    step();
  }, [playback, scroller, latest]);
}

/** « 0:03 », ou « 0:03,5 » quand on regarde de très près. */
const mark = (ms: number, step: number) => clock(ms) + (step < 1000 ? `,${Math.floor((ms % 1000) / 100)}` : "");

function Ruler({ total, scale, view, onScrub }: { total: number; scale: number; view: View; onScrub: Scrub }) {
  const step = STEPS.find((s) => s * scale >= 56) ?? 120_000;
  const first = Math.floor(view.from / (step * scale));
  const last = Math.min(Math.floor(Math.max(total, 5000) / step), Math.ceil(view.to / (step * scale)));
  return (
    <div className="ruler" onPointerDown={onScrub}>
      {Array.from({ length: Math.max(0, last - first + 1) }, (_, i) => (first + i) * step).map((at) => (
        <span key={at} style={{ left: at * scale }}>{mark(at, step)}</span>
      ))}
    </div>
  );
}

function Playhead({ playback, scale, scroller, onScrub }: { playback: Playback; scale: number; scroller: React.RefObject<HTMLDivElement | null>; onScrub: Scrub }) {
  const [line, grip] = [useRef<HTMLDivElement>(null), useRef<HTMLDivElement>(null)];
  useLayoutEffect(() => {
    const draw = () => {
      const x = playback.time * scale;
      const box = scroller.current;
      if (playback.playing && box && (x < box.scrollLeft || x > box.scrollLeft + box.clientWidth - 40)) box.scrollLeft = x - 40;
      for (const part of [line.current, grip.current]) if (part) part.style.transform = `translateX(${x}px)`;
    };
    draw();
    return playback.subscribe(draw);
  }, [playback, scale, scroller]);
  return (
    <>
      <div className="playhead-grip" ref={grip} title="Tire pour parcourir la vidéo" onPointerDown={onScrub} />
      <div className="playhead" ref={line} aria-hidden />
    </>
  );
}

interface MarkProps {
  marker: PlacedMarker;
  /** Début du bloc qui le porte, sur la ligne de temps. */
  origin: number;
  scale: number;
  selected: boolean;
  snap: (time: number) => number;
  onSelect: () => void;
  onChange: (change: Partial<Marker>) => void;
}

/** Un repère : un point, ou un passage quand on tire son bord droit. */
function MarkBlock({ marker, origin, scale, selected, snap, onSelect, onChange }: MarkProps) {
  const moved = (dx: number) => ({ startMs: Math.abs(dx) < 4 ? marker.startMs : Math.max(0, snap(marker.startMs + dx / scale)) });
  const stretched = (dx: number) => {
    const durationMs = Math.max(0, snap(marker.startMs + marker.durationMs + dx / scale) - marker.startMs);
    return { durationMs: durationMs < 100 ? 0 : durationMs };
  };
  const body = usePointerDrag((dx) => Math.abs(dx) >= 4 && onChange(moved(dx)));
  const right = usePointerDrag((dx) => dx && onChange(stretched(dx)));
  const shown = { ...marker, ...(body.dx ? moved(body.dx) : right.dx ? stretched(right.dx) : {}) };
  return (
    <div className={`mark ${shown.durationMs > 0 ? "span" : ""} ${marker.on ? "pinned" : ""}`} style={{ left: (shown.startMs - origin) * scale, minWidth: shown.durationMs * scale }}>
      {shown.durationMs > 0 && <i style={{ width: shown.durationMs * scale }} aria-hidden />}
      <button type="button" aria-pressed={selected} title={`${marker.title}, ${clock(marker.startMs)}`} onClick={onSelect} {...body.handlers}>
        <BookmarkSimple size={13} weight="fill" aria-hidden />
        <span>{marker.title}</span>
      </button>
      <span className="handle" style={{ left: Math.max(18, shown.durationMs * scale) - 5, right: "auto" }} title="Tire pour marquer tout un passage" onMouseDown={(e) => e.preventDefault()} {...right.handlers} />
    </div>
  );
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

type Slip = (inMs: number, done: boolean) => void;

/** Début du passage montré quand on tire l'image vers la droite de `by`, sans sortir du fichier. Un bloc déjà plus long que son fichier ne saute pas. */
const slidTo = (inMs: number, by: number, latest: number) => Math.round(Math.max(0, Math.min(Math.max(latest, inMs), inMs - by)));

/** Fait défiler le fichier dans un bloc qui ne bouge pas. */
function useSlip(onSlip: Slip | undefined, at: (dx: number) => number) {
  const drag = usePointerDrag((dx) => dx && onSlip?.(at(dx), true));
  const shown = onSlip && drag.dx ? at(drag.dx) : null;
  useEffect(() => {
    if (shown !== null) onSlip?.(shown, false);
  }, [shown]);
  return { shown, handlers: drag.handlers };
}

interface SceneBlockProps {
  placed: Placed;
  scale: number;
  urls: MediaUrls;
  tall: number;
  selected: boolean;
  onSelect: () => void;
  onCrossing: () => void;
  snap: (time: number) => number;
  onTrim: (change: Patch<"scene">) => void;
  marks: (origin: number) => ReactNode;
  /** Présent quand l'outil Contenu est pris. */
  onSlip?: Slip;
  onDropItem: (type: string, id: string, after: boolean) => void;
}

function SceneBlock({ placed, scale, urls, tall, selected, snap, onSelect, onCrossing, onTrim, onDropItem, marks, onSlip }: SceneBlockProps) {
  const { scene, asset, number, start } = placed;
  const [over, setOver] = useState(false);
  const trimmedEnd = (dx: number) => ({ durationMs: Math.max(SHORTEST, snap(start + scene.durationMs + dx / scale) - start) });
  /** Retire le début du plan, ou le rend. Les plans suivants se recollent. */
  const trimmedStart = (dx: number) => {
    const film = asset?.category === "video";
    const by = Math.round(Math.min(scene.durationMs - SHORTEST, Math.max(film ? -scene.inMs / scene.speed : -Infinity, dx / scale)));
    return { durationMs: scene.durationMs - by, framing: shiftFraming(scene.framing, by), ...(film ? { inMs: Math.max(0, Math.round(scene.inMs + by * scene.speed)) } : {}) };
  };
  const right = usePointerDrag((dx) => dx && onTrim(trimmedEnd(dx)));
  const left = usePointerDrag((dx) => dx && onTrim(trimmedStart(dx)));
  const { durationMs } = right.dx ? trimmedEnd(right.dx) : left.dx ? trimmedStart(left.dx) : scene;
  const crossing = crossingMs(placed);
  const origin = left.dx ? start + scene.durationMs - durationMs : start;
  const slide = useSlip(asset?.category === "video" ? onSlip : undefined, (dx) => slidTo(scene.inMs, dx / scale * scene.speed, asset!.durationMs - scene.durationMs * scene.speed));
  return (
    <div
      className={`plan ${scene.state} ${isFilled(placed) ? "filled" : scene.narration ? "" : "vacant"} ${over ? "over" : ""}`}
      style={{ left: origin * scale, width: Math.max(8, durationMs * scale) }}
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
        title={isFilled(placed) ? undefined : `Plan ${number} : pas encore d’image`}
        draggable={!onSlip}
        {...(onSlip ? slide.handlers : {})}
        onDragStart={(e) => {
          e.dataTransfer.setData("text/plain", dragData("scene", scene.id));
          e.dataTransfer.effectAllowed = "move";
        }}
        onClick={onSelect}
      >
        {asset ? (
          <Footage
            asset={asset}
            poster={urls.poster(asset.hash)}
            first={asset.category === "video" ? urls.moment(asset.hash, scene.inMs) : undefined}
            last={asset.category === "video" ? urls.moment(asset.hash, lastFrame(asset, scene.inMs + scene.durationMs * scene.speed)) : undefined}
            width={durationMs * scale}
            height={tall}
            name={`${number}. ${scene.narration || asset.title}`}
            note={slide.shown !== null ? `Commence à ${mark(slide.shown, 100)}` : [scene.speed !== 1 && `Vitesse ${String(scene.speed).replace(".", ",")}`, ...looksOf(scene)].filter(Boolean).join(" / ")}
          />
        ) : (
          <span className="plan-text" style={isFilled(placed) ? { background: scene.backdrop, color: contrast(scene.backdrop) } : undefined}>{number}{scene.narration && `. ${scene.narration}`}</span>
        )}
      </button>
      {crossing > 0 && <span className="plan-crossing" title={transitionLabel[scene.transition]} style={{ width: Math.min(durationMs, crossing) * scale }} />}
      {number > 1 && (
        <button type="button" className="cut-button" aria-pressed={crossing > 0} aria-label={`Transition vers le plan ${number}`} title={`Transition : ${transitionLabel[scene.transition].toLowerCase()}`} onClick={onCrossing}>
          <Intersect size={14} weight={crossing > 0 ? "fill" : "regular"} aria-hidden />
        </button>
      )}
      {/* Sans preventDefault, WebKit commence une sélection et coupe le geste. */}
      <span className="handle start" title="Couper le début" onMouseDown={(e) => e.preventDefault()} {...left.handlers} />
      {marks(origin)}
      <span className="handle" title="Changer la durée" onMouseDown={(e) => e.preventDefault()} {...right.handlers} />
    </div>
  );
}

interface CueBlockProps {
  cue: Cue;
  asset: Asset | undefined;
  scale: number;
  selected: boolean;
  view: View;
  voice: Span[];
  snap: (time: number) => number;
  /** Piste visée par un déplacement vertical. */
  rowAt: (dy: number) => { shift: number; place: { track: Track; lane: number } };
  onSelect: () => void;
  onChange: (change: Patch<"cue">) => void;
  marks: (origin: number) => ReactNode;
  onSlip?: Slip;
}

function CueBlock({ cue, asset, voice, view, ...rest }: CueBlockProps) {
  const wave = useWaveform(asset?.hash);
  const file = asset?.durationMs ?? 0;
  return (
    <Block<Cue, { track: Track; lane: number }> item={cue} label={`${trackLabel[cue.track]}, ${cue.title}`} title={cue.title} file={file} {...rest}>
      {(shown, width) => (wave && wave.length > 0 ? <Wave levels={wave} cue={shown} file={file} voice={voice} width={width} view={view} scale={rest.scale} /> : <span className="ellipsis">{cue.title}</span>)}
    </Block>
  );
}

/** Ce qu'un son et un calque ont en commun sur la ligne de temps. */
interface Clip {
  startMs: number;
  inMs: number;
  durationMs: number;
  repeat: boolean;
}

interface BlockProps<T extends Clip, P> {
  item: T;
  label: string;
  title: string;
  /** Durée du fichier. */
  file: number;
  scale: number;
  selected: boolean;
  tone?: string;
  snap: (time: number) => number;
  /** Décalage à l'écran, en pixels, et piste visée. */
  rowAt: (dy: number) => { shift: number; place: P };
  onSelect: () => void;
  onChange: (change: Partial<Clip> & Partial<P>) => void;
  children: (shown: T, width: number) => ReactNode;
  marks: (origin: number) => ReactNode;
  onSlip?: Slip;
}

function Block<T extends Clip, P>({ item, label, title, file, scale, selected, tone, snap, rowAt, onSelect, onChange, children, marks, onSlip }: BlockProps<T, P>) {
  type Change = Partial<Clip>;
  const moved = (dx: number): Change => {
    if (Math.abs(dx) < 4) return {};
    // Le début s'aimante d'abord, sinon la fin.
    const start = Math.round(item.startMs + dx / scale);
    const [head, tail] = [snap(start), snap(start + item.durationMs) - item.durationMs];
    return { startMs: Math.max(0, head !== start ? head : tail) };
  };
  const trimmedStart = (dx: number): Change => {
    // Un son répété recommence toujours au même endroit du fichier.
    const earliest = -Math.min(item.startMs, item.repeat ? Infinity : item.inMs);
    const by = Math.round(Math.min(item.durationMs - SHORTEST, Math.max(earliest, snap(item.startMs + dx / scale) - item.startMs)));
    return { startMs: item.startMs + by, durationMs: item.durationMs - by, ...(item.repeat ? {} : { inMs: item.inMs + by }) };
  };
  const trimmedEnd = (dx: number): Change => ({
    durationMs: Math.round(Math.min(item.repeat ? Infinity : file - item.inMs, Math.max(SHORTEST, snap(item.startMs + item.durationMs + dx / scale) - item.startMs))),
  });
  const body = usePointerDrag((dx, dy) => {
    const { shift, place } = rowAt(dy);
    const change = { ...moved(dx), ...(shift ? place : {}) } as Partial<Clip> & Partial<P>;
    if (Object.keys(change).length > 0) onChange(change);
  });
  const left = usePointerDrag((dx) => dx && onChange(trimmedStart(dx) as Partial<Clip> & Partial<P>));
  const right = usePointerDrag((dx) => dx && onChange(trimmedEnd(dx) as Partial<Clip> & Partial<P>));
  const slide = useSlip(item.repeat ? undefined : onSlip, (dx) => slidTo(item.inMs, dx / scale, file - item.durationMs));
  const shown: T = { ...item, ...(slide.shown !== null ? { inMs: slide.shown } : body.dx ? moved(body.dx) : left.dx ? trimmedStart(left.dx) : right.dx ? trimmedEnd(right.dx) : {}) };
  const width = Math.max(8, shown.durationMs * scale);
  return (
    <div className="cue-box" style={{ left: shown.startMs * scale, width, transform: body.dy ? `translateY(${rowAt(body.dy).shift}px)` : undefined, zIndex: body.dy ? 1 : undefined }}>
      <button type="button" className="cue" data-tone={tone} aria-pressed={selected} aria-label={label} title={title} onClick={onSelect} {...(onSlip ? slide.handlers : body.handlers)}>
        {children(shown, width)}
      </button>
      <span className="handle start" title="Couper le début" onMouseDown={(e) => e.preventDefault()} {...left.handlers} />
      {marks(body.dx ? item.startMs : shown.startMs)}
      <span className="handle" title="Couper la fin" onMouseDown={(e) => e.preventDefault()} {...right.handlers} />
    </div>
  );
}

const HEIGHT = 32;

/** Un trait tous les 3 pixels. */
const PITCH = 3;

/** Niveaux tels qu'on les entend : les fondus et la place laissée à la voix se voient. Seule la partie visible est dessinée. */
function Wave({ levels, cue, file, voice, width, view, scale }: { levels: number[]; cue: Cue; file: number; voice: Span[]; width: number; view: View; scale: number }) {
  const start = cue.startMs * scale;
  const first = Math.max(0, Math.floor((view.from - start) / PITCH));
  const last = Math.min(Math.max(1, Math.floor(width / PITCH)), Math.ceil((view.to - start) / PITCH));
  const { startMs, inMs, durationMs, volume, fadeInMs, fadeOutMs, duck, repeat } = cue;
  const path = useMemo(() => {
    const step = PITCH / scale;
    const round = Math.max(100, file - inMs);
    let drawn = "";
    for (let i = first; i < last; i++) {
      const from = ((inMs + (repeat ? (i * step) % round : i * step)) / 1000) * WAVE_RATE;
      const a = Math.floor(from);
      const b = Math.max(a + 1, Math.floor(from + (step / 1000) * WAVE_RATE));
      const gain = volume > 0 ? gainAt(cue, startMs + (i + 0.5) * step, voice) / volume : 0;
      let peak = 0;
      for (let k = a; k < b && k < levels.length; k++) peak = Math.max(peak, levels[k]);
      const half = Math.max(0.6, (peak / 255) * gain * (HEIGHT / 2 - 1));
      drawn += `M${(i - first + 0.5) * PITCH} ${(HEIGHT / 2 - half).toFixed(1)}V${(HEIGHT / 2 + half).toFixed(1)}`;
    }
    return drawn;
  }, [levels, voice, file, scale, first, last, startMs, inMs, durationMs, volume, fadeInMs, fadeOutMs, duck, repeat]);
  if (last <= first) return null;
  return (
    <svg width={(last - first) * PITCH} height={HEIGHT} style={{ marginLeft: first * PITCH }} aria-hidden>
      <path d={path} stroke="currentColor" strokeWidth={1.6} />
    </svg>
  );
}
