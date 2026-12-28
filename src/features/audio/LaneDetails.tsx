import { useRef, useState, type PointerEvent } from "react";
import { ArrowCounterClockwise, Waveform } from "@phosphor-icons/react";
import { gateway } from "../../data/gateway";
import { FLAT, plainLane } from "../../domain/timeline";
import type { Band, Content, Lane, Loudness } from "../../domain/types";
import { Hint, IconButton, RangeField, Select, VolumeField } from "../../ui/controls";
import { useToast } from "../../ui/feedback";
import { Curve, HIGHEST, LOWEST, RANGE, decibels, laneName } from "./MixerView";
import type { Mixer } from "./engine";

type Tone = Pick<Lane, "eq" | "lowCut" | "compression">;
const bands = (...pairs: [number, number][]): Band[] => pairs.map(([freq, gain]) => ({ freq, gain }));
const PRESETS: Record<string, { label: string; tone: Tone }> = {
  flat: { label: "Naturel", tone: { eq: FLAT, lowCut: 0, compression: 0 } },
  clear: { label: "Voix claire", tone: { eq: bands([120, -2], [400, -3], [3000, 3], [9000, 2]), lowCut: 80, compression: 35 } },
  radio: { label: "Voix de radio", tone: { eq: bands([110, 4], [400, -2], [3500, 2], [10_000, 1]), lowCut: 60, compression: 60 } },
  phone: { label: "Au téléphone", tone: { eq: bands([300, -14], [700, 3], [1800, 6], [3400, -16]), lowCut: 350, compression: 70 } },
  behind: { label: "Musique derrière la voix", tone: { eq: bands([100, 0], [400, -2], [2500, -6], [9000, -1]), lowCut: 0, compression: 20 } },
  heavy: { label: "Basses fortes", tone: { eq: bands([90, 6], [350, -1], [2500, 0], [9000, 1]), lowCut: 0, compression: 25 } },
};
const same = (a: Tone, b: Tone) => a.lowCut === b.lowCut && a.compression === b.compression && a.eq.every((band, i) => band.freq === b.eq[i].freq && band.gain === b.eq[i].gain);

interface LaneProps {
  lane: Lane;
  lanes: Lane[];
  mixer: Mixer;
  onDraft: (change: Partial<Lane> | null) => void;
  onSave: (change: Partial<Lane>) => void;
}

/** Réglages d'une piste : égaliseur, compression, place entre gauche et droite. */
export function LaneDetails({ lane, lanes, mixer, onDraft, onSave }: LaneProps) {
  const known = Object.entries(PRESETS).find(([, { tone }]) => same(lane, tone))?.[0] ?? "own";
  const options = { ...Object.fromEntries(Object.entries(PRESETS).map(([key, { label }]) => [key, label])), ...(known === "own" ? { own: "Mes réglages" } : {}) };
  return (
    <aside className="inspector" aria-label="Réglages de la piste">
      <header>
        <h2>{laneName(lane, lanes)}<Hint>La compression rapproche les passages faibles et les passages forts : la voix reste au même niveau.</Hint></h2>
        <IconButton label="Remettre la piste à zéro" icon={ArrowCounterClockwise} onClick={() => onSave({ ...plainLane(lane.track, lane.index) })} />
      </header>
      <Select label="Son prêt à l’emploi" value={known} options={options} onChange={(key) => PRESETS[key] && onSave(PRESETS[key].tone)} />
      <Equalizer lane={lane} mixer={mixer} onDraft={onDraft} onSave={onSave} />
      <RangeField label="Retirer les graves sous" value={lane.lowCut} min={0} max={400} step={5} format={(v) => (v === 0 ? "non" : `${v} Hz`)} onDraft={(lowCut) => onDraft({ lowCut })} onSave={(lowCut) => onSave({ lowCut })} />
      <RangeField label="Compression" value={lane.compression} min={0} max={100} step={1} format={(v) => (v === 0 ? "non" : `${v} %`)} onDraft={(compression) => onDraft({ compression })} onSave={(compression) => onSave({ compression })} />
      <RangeField label="Gauche ou droite" value={lane.pan} min={-100} max={100} step={5} format={(v) => (v === 0 ? "au centre" : v < 0 ? `${-v} % à gauche` : `${v} % à droite`)} onDraft={(pan) => onDraft({ pan })} onSave={(pan) => onSave({ pan })} />
      <VolumeField label="Volume" value={lane.volume} onSave={(volume) => onSave({ volume })} />
    </aside>
  );
}

const span = Math.log(HIGHEST / LOWEST);
const hertz = (freq: number) => (freq >= 1000 ? `${(freq / 1000).toFixed(1).replace(".", ",")} kHz` : `${Math.round(freq)} Hz`);
const NAMES = ["Graves", "Bas médiums", "Hauts médiums", "Aigus"];

/** Quatre points à tirer : de côté pour la hauteur du son, en haut ou en bas pour sa force. */
function Equalizer({ lane, mixer, onDraft, onSave }: Omit<LaneProps, "lanes">) {
  const ref = useRef<HTMLDivElement>(null);
  const [held, setHeld] = useState<number | null>(null);
  const [last, setLast] = useState(1);
  const moved = useRef(false);
  const read = (e: PointerEvent, i: number): Band[] => {
    const box = ref.current!.getBoundingClientRect();
    const share = (v: number) => Math.min(1, Math.max(0, v));
    const freq = Math.round(LOWEST * Math.exp(span * share((e.clientX - box.left) / box.width)));
    const gain = Math.round((0.5 - share((e.clientY - box.top) / box.height)) * 2 * RANGE * 2) / 2;
    return lane.eq.map((band, n) => (n === i ? { freq, gain } : band));
  };
  const band = lane.eq[held ?? last];
  return (
    <div className="field">
      <div className="field-head">
        <span className="legend">Égaliseur</span>
        <span className="muted readout">Point {(held ?? last) + 1} : {hertz(band.freq)}, {band.gain > 0 ? "+" : ""}{String(band.gain).replace(".", ",")} dB</span>
      </div>
      <div className="equalizer" ref={ref}>
        <Curve lane={lane} mixer={mixer} />
        {lane.eq.map(({ freq, gain }, i) => (
          <button
            type="button"
            key={i}
            aria-label={`${NAMES[i]}, ${hertz(freq)}, ${gain} dB`}
            title="Tire le point. Double-clique pour l’annuler."
            style={{ left: `${(Math.log(freq / LOWEST) / span) * 100}%`, top: `${50 - (gain / RANGE) * 50}%` }}
            onMouseDown={(e) => e.preventDefault()}
            onPointerDown={(e) => {
              if (e.button !== 0) return;
              e.currentTarget.setPointerCapture(e.pointerId);
              moved.current = false;
              setHeld(i);
              setLast(i);
            }}
            onPointerMove={(e) => {
              if (held !== i) return;
              moved.current = true;
              onDraft({ eq: read(e, i) });
            }}
            onPointerUp={(e) => {
              if (held !== i) return;
              setHeld(null);
              if (moved.current) onSave({ eq: read(e, i) });
            }}
            onPointerCancel={() => {
              setHeld(null);
              onDraft(null);
            }}
            onDoubleClick={() => onSave({ eq: lane.eq.map((b, n) => (n === i ? { ...b, gain: 0 } : b)) })}
            onKeyDown={(e) => {
              const by = { ArrowUp: 1, ArrowDown: -1 }[e.key];
              if (!by) return;
              e.preventDefault();
              e.stopPropagation();
              onSave({ eq: lane.eq.map((b, n) => (n === i ? { ...b, gain: Math.max(-RANGE, Math.min(RANGE, b.gain + by)) } : b)) });
            }}
          >
            {i + 1}
          </button>
        ))}
      </div>
      <div className="field-head muted"><span>20 Hz</span><span>600 Hz</span><span>18 kHz</span></div>
    </div>
  );
}

const TARGETS = { none: "Ne pas y toucher", "-14": "Réseaux sociaux (-14 LUFS)", "-11": "Très fort (-11 LUFS)", "-16": "Podcast (-16 LUFS)", "-23": "Télévision (-23 LUFS)" };

/** Sortie : volume général et volume perçu, mesuré comme le font les plateformes. */
export function OutputDetails({ content, onMaster, onLoudness }: { content: Content; onMaster: (volume: number) => void; onLoudness: (target: number | null) => void }) {
  const toast = useToast();
  const [measured, setMeasured] = useState<Loudness | null>(null);
  const [busy, setBusy] = useState(false);
  const measure = async () => {
    setBusy(true);
    try {
      setMeasured(await gateway.loudness(content.id));
    } catch (e) {
      toast({ text: String(e), tone: "error" });
    }
    setBusy(false);
  };
  const number = (v: number) => v.toFixed(1).replace(".", ",");
  const target = content.loudness === null ? "none" : String(content.loudness);
  return (
    <aside className="inspector" aria-label="Réglages de la sortie">
      <header>
        <h2>Sortie<Hint>Les réseaux ramènent toutes les vidéos à peu près au même volume. En visant -14 LUFS, la tienne n’est ni trop faible ni écrasée. Ce réglage s’applique à l’export, pas pendant la lecture ici.</Hint></h2>
        <IconButton label={busy ? "Mesure en cours" : "Mesurer le volume de la vidéo"} icon={Waveform} disabled={busy} onClick={() => void measure()} />
      </header>
      <RangeField label="Volume de toute la vidéo" value={content.masterVolume} min={0} max={2} step={0.05} format={decibels} onSave={onMaster} />
      <Select label="Volume visé à l’export" value={target} options={target in TARGETS ? TARGETS : { ...TARGETS, [target]: `${target} LUFS` }} onChange={(key) => onLoudness(key === "none" ? null : Number(key))} />
      {measured && (
        <dl className="measure" role="status">
          <div><dt>Volume perçu</dt><dd>{measured.lufs <= -69 ? "silence" : `${number(measured.lufs)} LUFS`}</dd></div>
          <div><dt>Crête</dt><dd>{measured.peak <= -69 ? "silence" : `${number(measured.peak)} dB`}</dd></div>
        </dl>
      )}
    </aside>
  );
}
