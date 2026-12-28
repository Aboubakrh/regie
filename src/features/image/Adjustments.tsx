import { useEffect, useRef, type RefObject } from "react";
import { ArrowCounterClockwise, CopySimple, Eye } from "@phosphor-icons/react";
import { PLAIN, isPlain } from "../../domain/picture";
import type { Grade, Look } from "../../domain/types";
import { IconButton, RangeField } from "../../ui/controls";
import { Empty } from "../../ui/feedback";
import { ImageSquare } from "@phosphor-icons/react";
import type { Probe } from "../atelier/Picture";

type Slider = Exclude<keyof Grade, "filter" | "strength" | "lut">;
const LIGHT: [Slider, string][] = [
  ["exposure", "Luminosité"],
  ["contrast", "Contraste"],
  ["highlights", "Hautes lumières"],
  ["shadows", "Ombres"],
  ["fade", "Noirs délavés"],
];
const COLOR: [Slider, string][] = [
  ["saturation", "Saturation"],
  ["vibrance", "Couleurs ternes"],
  ["temperature", "Froid ou chaud"],
  ["tint", "Vert ou magenta"],
];

interface Props {
  /** « Plan 3 », ou le nom du calque. */
  name: string | null;
  look: Look | null;
  probe: RefObject<Probe | null>;
  comparing: boolean;
  onCompare: (comparing: boolean) => void;
  onDraft: (change: Partial<Look>) => void;
  onSave: (change: Partial<Look>) => void;
  /** `null` sur un calque ou un plan seul. */
  onEverywhere: (() => void) | null;
}

/** À droite de la page Image : lumière et couleurs, avec la répartition des tons. */
export function Adjustments({ name, look, probe, comparing, onCompare, onDraft, onSave, onEverywhere }: Props) {
  if (!look || !name) {
    return <aside className="inspector" aria-label="Réglages de l’image"><Empty icon={ImageSquare} title="Aucune image" text="Place une vidéo ou une image sur un plan pour régler ses couleurs." /></aside>;
  }
  const { grade } = look;
  const slider = ([key, label]: [Slider, string]) => (
    <RangeField
      key={key}
      label={label}
      value={grade[key]}
      min={key === "fade" ? 0 : -100}
      max={100}
      step={1}
      format={(v) => (v > 0 ? `+${v}` : `${v}`)}
      onDraft={(v) => onDraft({ grade: { ...grade, [key]: v } })}
      onSave={(v) => onSave({ grade: { ...grade, [key]: v } })}
    />
  );
  const plain = isPlain(grade) && look.effects.length === 0;
  return (
    <aside className="inspector" aria-label="Réglages de l’image">
      <header>
        <h2 className="ellipsis">{name}</h2>
        <span className="head-tools">
          <IconButton label={comparing ? "Voir le résultat" : "Voir l’original"} icon={Eye} aria-pressed={comparing} disabled={plain && !comparing} onClick={() => onCompare(!comparing)} />
          {onEverywhere && <IconButton label="Appliquer à tous les plans" icon={CopySimple} onClick={onEverywhere} />}
          <IconButton label="Tout remettre à zéro" icon={ArrowCounterClockwise} disabled={plain} onClick={() => onSave({ grade: PLAIN, effects: [] })} />
        </span>
      </header>
      <Histogram probe={probe} />
      <h3>Lumière</h3>
      {LIGHT.map(slider)}
      <h3>Couleur</h3>
      {COLOR.map(slider)}
    </aside>
  );
}

const [WIDE, TALL, BINS] = [256, 72, 64];
const TONES = [["#c2563f", 0], ["#4c8a5d", 1], ["#5272c4", 2]] as const;

/** Des ombres, à gauche, aux lumières, à droite, pour chaque couleur. */
function Histogram({ probe }: { probe: RefObject<Probe | null> }) {
  const ref = useRef<HTMLCanvasElement>(null);
  useEffect(() => {
    const small = Object.assign(document.createElement("canvas"), { width: 96, height: 96 });
    const reader = small.getContext("2d", { willReadFrequently: true });
    let last = 0;
    let later = 0;
    const draw = (picture: CanvasImageSource) => {
      const now = performance.now();
      window.clearTimeout(later);
      const context = ref.current?.getContext("2d");
      if (!context || !reader) return;
      reader.clearRect(0, 0, 96, 96);
      reader.drawImage(picture, 0, 0, 96, 96);
      const show = () => {
        last = performance.now();
        const { data } = reader.getImageData(0, 0, 96, 96);
        const counts = TONES.map(() => new Float32Array(BINS));
        for (let i = 0; i < data.length; i += 4) for (const [, c] of TONES) counts[c][data[i + c] >> 2]++;
        // Un fond uni ne doit pas écraser le reste de la courbe.
        const most = Math.max(1, ...counts.map((c) => [...c].sort((a, b) => b - a)[3]));
        context.clearRect(0, 0, WIDE, TALL);
        context.globalAlpha = 0.6;
        for (const [color, c] of TONES) {
          context.fillStyle = color;
          context.beginPath();
          context.moveTo(0, TALL);
          counts[c].forEach((n, i) => context.lineTo((i / (BINS - 1)) * WIDE, TALL - Math.min(1, n / most) * (TALL - 4)));
          context.lineTo(WIDE, TALL);
          context.fill();
        }
      };
      if (now - last > 150) show();
      else later = window.setTimeout(show, 150);
    };
    probe.current = draw;
    return () => {
      probe.current = null;
      window.clearTimeout(later);
    };
  }, [probe]);
  return <canvas ref={ref} className="histogram" width={WIDE} height={TALL} role="img" aria-label="Répartition des tons, des ombres aux lumières" />;
}
