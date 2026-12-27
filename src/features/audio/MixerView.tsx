import { useEffect, useRef, useState, type KeyboardEvent, type PointerEvent } from "react";
import { Headphones, SpeakerHigh, SpeakerSlash } from "@phosphor-icons/react";
import { busLabel } from "../../domain/labels";
import type { Content, Lane } from "../../domain/types";
import { IconButton } from "../../ui/controls";
import type { Playback } from "../atelier/playback";
import { busId, type Mixer } from "./engine";

export const MASTER = "master";

interface Props {
  content: Content;
  lanes: Lane[];
  mixer: Mixer;
  playback: Playback;
  selected: string;
  solo: ReadonlySet<string>;
  onSelect: (id: string) => void;
  onLane: (lane: Lane, change: Partial<Lane>) => void;
  onMaster: (volume: number) => void;
  onSolo: (id: string) => void;
}

export const laneName = (lane: Lane, all: Lane[]) => `${busLabel[lane.track]}${all.filter((l) => l.track === lane.track).length > 1 ? ` ${lane.index + 1}` : ""}`;

/** Table de mixage : une tranche par piste, puis la sortie. */
export function MixerView({ content, lanes, mixer, playback, selected, solo, onSelect, onLane, onMaster, onSolo }: Props) {
  return (
    <section className="mixer" aria-label="Table de mixage">
      {lanes.map((lane) => {
        const id = busId(lane.track, lane.index);
        const name = laneName(lane, lanes);
        const silent = lane.muted || (solo.size > 0 && !solo.has(id));
        return (
          <div className={`strip ${silent ? "silent" : ""}`} key={id}>
            <button type="button" className="strip-name ellipsis" aria-pressed={selected === id} title={`Régler ${name}`} onClick={() => onSelect(id)}>{name}</button>
            <button type="button" className="strip-curve" tabIndex={-1} aria-hidden onClick={() => onSelect(id)}><Curve lane={lane} mixer={mixer} /></button>
            <div className="strip-body">
              <Fader label={`Volume ${name}`} value={lane.volume} onSave={(volume) => onLane(lane, { volume })} />
              <Meter read={() => [mixer.level(id)]} playback={playback} />
            </div>
            <span className="strip-level">{decibels(lane.volume)}</span>
            <div className="strip-buttons">
              <IconButton label={lane.muted ? `Remettre le son de ${name}` : `Couper le son de ${name}`} aria-pressed={lane.muted} icon={lane.muted ? SpeakerSlash : SpeakerHigh} onClick={() => onLane(lane, { muted: !lane.muted })} />
              <IconButton label={solo.has(id) ? `Réentendre les autres pistes` : `Écouter seulement ${name}`} aria-pressed={solo.has(id)} icon={Headphones} onClick={() => onSolo(id)} />
            </div>
          </div>
        );
      })}
      <div className="strip output">
        <button type="button" className="strip-name ellipsis" aria-pressed={selected === MASTER} onClick={() => onSelect(MASTER)}>Sortie</button>
        <div className="strip-body">
          <Fader label="Volume de toute la vidéo" value={content.masterVolume} onSave={onMaster} />
          <Meter read={mixer.masterLevels} playback={playback} />
        </div>
        <span className="strip-level">{decibels(content.masterVolume)}</span>
      </div>
    </section>
  );
}

export const decibels = (volume: number) => {
  if (volume <= 0.001) return "coupé";
  const db = 20 * Math.log10(volume);
  return `${db > 0.05 ? "+" : ""}${db.toFixed(1).replace(".", ",").replace("-0,0", "0,0")} dB`;
};

/** Volume selon la hauteur : fin en bas, 0 dB aux deux tiers. */
const volumeAt = (height: number) => 2 * height * height;
const heightOf = (volume: number) => Math.sqrt(volume / 2);

function Fader({ label, value, onSave }: { label: string; value: number; onSave: (value: number) => void }) {
  const ref = useRef<HTMLDivElement>(null);
  const [draft, setDraft] = useState<number | null>(null);
  const shown = draft ?? value;
  const read = (e: PointerEvent) => {
    const box = ref.current!.getBoundingClientRect();
    const volume = volumeAt(Math.min(1, Math.max(0, (box.bottom - 10 - e.clientY) / (box.height - 20))));
    // 0 dB s'attrape facilement.
    return Math.abs(volume - 1) < 0.04 ? 1 : Math.round(volume * 100) / 100;
  };
  const onKeyDown = (e: KeyboardEvent) => {
    const step = { ArrowUp: 0.05, ArrowRight: 0.05, ArrowDown: -0.05, ArrowLeft: -0.05 }[e.key];
    if (step === undefined) return;
    e.preventDefault();
    e.stopPropagation();
    onSave(Math.min(2, Math.max(0, Math.round((value + step) * 100) / 100)));
  };
  return (
    <div
      ref={ref}
      className="fader"
      role="slider"
      tabIndex={0}
      aria-label={label}
      aria-orientation="vertical"
      aria-valuemin={0}
      aria-valuemax={200}
      aria-valuenow={Math.round(shown * 100)}
      aria-valuetext={decibels(shown)}
      title="Double-clique pour revenir à 0 dB"
      onMouseDown={(e) => e.preventDefault()}
      onPointerDown={(e) => {
        if (e.button !== 0) return;
        e.currentTarget.setPointerCapture(e.pointerId);
        e.currentTarget.focus();
        setDraft(read(e));
      }}
      onPointerMove={(e) => draft !== null && setDraft(read(e))}
      onPointerUp={(e) => {
        if (draft === null) return;
        const next = read(e);
        setDraft(null);
        if (next !== value) onSave(next);
      }}
      onPointerCancel={() => setDraft(null)}
      onDoubleClick={() => onSave(1)}
      onKeyDown={onKeyDown}
    >
      <span className="fader-zero" style={{ bottom: `calc(10px + (100% - 20px) * ${heightOf(1)})` }} />
      <span className="fader-knob" style={{ bottom: `calc(10px + (100% - 20px) * ${heightOf(shown)})` }} />
      {draft !== null && <span className="fader-value">{decibels(draft)}</span>}
    </div>
  );
}

const LOW = -48;

/** Niveau du moment. La barre redescend doucement, comme sur une vraie table. */
function Meter({ read, playback }: { read: () => number[]; playback: Playback }) {
  const ref = useRef<HTMLDivElement>(null);
  const reader = useRef(read);
  useEffect(() => {
    reader.current = read;
  });
  useEffect(() => {
    let shown: number[] = [];
    let frame = 0;
    const draw = () => {
      frame = 0;
      const levels = playback.playing ? reader.current() : shown.map(() => LOW);
      shown = levels.map((level, i) => Math.max(level, (shown[i] ?? LOW) - 0.8));
      const bars = ref.current?.children;
      shown.forEach((level, i) => {
        const bar = bars?.[Math.min(i, bars.length - 1)] as HTMLElement | undefined;
        if (!bar) return;
        bar.style.setProperty("--level", String(Math.min(1, Math.max(0, 1 - level / LOW))));
        bar.classList.toggle("loud", level > -0.5);
      });
      if (playback.playing || shown.some((level) => level > LOW)) frame = requestAnimationFrame(draw);
    };
    const wake = () => {
      if (!frame && playback.playing) frame = requestAnimationFrame(draw);
    };
    wake();
    const stop = playback.subscribe(wake);
    return () => {
      stop();
      cancelAnimationFrame(frame);
    };
  }, [playback]);
  const count = useRef(read().length).current;
  return <div className="vu" ref={ref} aria-hidden>{Array.from({ length: count }, (_, i) => <span key={i} />)}</div>;
}

const POINTS = 60;
export const [LOWEST, HIGHEST] = [20, 18_000];
export const RANGE = 18;
const FREQUENCIES = Float32Array.from({ length: POINTS }, (_, i) => LOWEST * (HIGHEST / LOWEST) ** (i / (POINTS - 1)));

/** Courbe de l'égaliseur sur un dessin de 100 par 100. */
export function Curve({ lane, mixer }: { lane: Lane; mixer: Mixer }) {
  const levels = mixer.curve(lane, FREQUENCIES);
  const path = levels.map((db, i) => `${i ? "L" : "M"}${((i / (POINTS - 1)) * 100).toFixed(1)} ${(50 - (Math.max(-RANGE, Math.min(RANGE, db)) / RANGE) * 48).toFixed(1)}`).join("");
  return (
    <svg viewBox="0 0 100 100" preserveAspectRatio="none" aria-hidden>
      <path d="M0 50H100" className="axis" />
      <path d={path} className="curve" />
    </svg>
  );
}
