import { TextAlignLeft, TextAlignCenter, TextAlignRight } from "@phosphor-icons/react";
import { useEffect, useRef } from "react";
import { cardSvg, fitText } from "../../domain/card";
import { alignLabel, backingLabel, figureLabel, fontLabel } from "../../domain/labels";
import type { Size } from "../../domain/picture";
import type { Align, Backing, Card, Figure, Layer, Patch } from "../../domain/types";
import { DraftArea, RangeField, Select, Tabs } from "../../ui/controls";
import { Swatches } from "../../ui/Swatches";
import { CodeSettings } from "./CodeSettings";
import type { Playback } from "./playback";
import { figurePatch, isStroke, PICTOGRAMS, TEXT_STYLES } from "./figures";

interface Props {
  layer: Layer;
  card: Card;
  frame: Size;
  playback: Playback;
  onDraft: (change: Patch<"layer"> | null) => void;
  onSave: (change: Patch<"layer">) => void;
}

const COLORS: Record<string, string> = { "#FFFFFF": "Blanc", "#1E1C1B": "Noir", "#FF5C5C": "Rouge", "#FF7A45": "Orange", "#FFD23F": "Jaune", "#3FA66B": "Vert", "#8FB4FF": "Bleu clair", "#2E4A96": "Bleu" };
const BACKS: Record<string, string> = { "#1E1C1B": "Noir", "#FBFAF6": "Papier", "#2E4A96": "Bleu", "#9E4230": "Brique", "#FFD23F": "Jaune" };
const percent = (v: number) => `${Math.round(v * 100)} %`;

/** Ce qui est écrit ou dessiné sur le calque. */
export function CardSettings(props: Props) {
  if (props.card.code) return <CodeSettings {...props} code={props.card.code} />;
  return props.card.figure === "text" ? <TextSettings {...props} /> : <DrawingSettings {...props} />;
}

function TextSettings({ layer, card, frame, onDraft, onSave }: Props) {
  const box = useRef<HTMLDivElement>(null);
  // Un geste lancé pendant une mesure garde le dernier mot.
  const latest = useRef(0);
  const fit = (change: Partial<Card>) => {
    const turn = ++latest.current;
    void fitText({ ...card, ...change }, frame).then((fitted) => turn === latest.current && onSave(fitted));
  };
  const sized = (size: number): Patch<"layer"> => ({ card: { ...card, size }, w: (layer.w * size) / card.size, h: (layer.h * size) / card.size });
  useEffect(() => {
    if (card.text !== "Ton texte") return;
    const area = box.current?.querySelector("textarea");
    area?.focus();
    area?.select();
  }, []);
  return (
    <>
      <div className="card-text" ref={box}>
        <DraftArea label="Texte" value={card.text} rows={2} placeholder="Ce qui s’affiche" onSave={(text) => fit({ text })} />
      </div>
      <div className="field">
        <span className="legend">Style</span>
        <div className="text-styles">
          {Object.entries(TEXT_STYLES).map(([name, style]) => (
            <button type="button" key={name} onClick={() => fit({ align: "center", ...style })} aria-label={`Style ${name}`} title={name}>
              <span dangerouslySetInnerHTML={{ __html: cardSvg({ ...card, align: "center", ...style, text: name, size: 0.44 }, { w: name.length * (style.font === "code" ? 16 : 13) + 18, h: 40 }, 54, "none", 1) }} />
            </button>
          ))}
        </div>
      </div>
      <div className="form-pair">
        <Select label="Écriture" value={card.font} options={fontLabel} onChange={(font) => fit({ font })} />
        <Select label="Derrière" value={card.backing} options={backingLabel} onChange={(backing) => fit({ backing })} />
      </div>
      <RangeField label="Taille" value={card.size} min={0.02} max={0.4} step={0.005} format={(v) => `${Math.round(v * 1000) / 10} %`} onDraft={(size) => onDraft(sized(size))} onSave={(size) => onSave(sized(size))} />
      <Swatches label="Couleur du texte" value={card.color} options={COLORS} free onChange={(color) => onSave({ card: { ...card, color } })} />
      {card.backing !== "none" && <Swatches label={card.backing === "plate" ? "Couleur de la plaque" : "Couleur du contour"} value={card.back} options={BACKS} free onChange={(back) => onSave({ card: { ...card, back } })} />}
      {card.text.includes("\n") && <Tabs<Align> label="Alignement" value={card.align} options={alignLabel} icons={{ left: TextAlignLeft, center: TextAlignCenter, right: TextAlignRight }} onChange={(align) => onSave({ card: { ...card, align } })} />}
    </>
  );
}

function DrawingSettings({ layer, card, frame, onDraft, onSave }: Props) {
  const figures = Object.keys(figureLabel) as (keyof typeof figureLabel)[];
  const backings: Partial<Record<Backing, string>> = card.figure === "icon" ? backingLabel : { none: backingLabel.none, outline: backingLabel.outline };
  const choose = (figure: Exclude<Figure, "text" | "code">, path?: string, title = "Dessin") => onSave({ ...figurePatch(card, figure, frame, path), title });
  const stroke = isStroke(card.figure);
  return (
    <>
      <div className="field">
        <span className="legend">Dessin</span>
        <div className="figures">
          {figures.map((figure) => (
            <button type="button" key={figure} aria-pressed={card.figure === figure} aria-label={figureLabel[figure]} title={figureLabel[figure]} onClick={() => choose(figure)}>
              <span dangerouslySetInnerHTML={{ __html: cardSvg({ ...card, figure, color: "#8D8C86", backing: "none", thickness: 0.09 }, { w: 30, h: figure === "line" ? 6 : figure === "block" || figure === "arrow" ? 14 : 22 }, 30, "none", 1) }} />
            </button>
          ))}
          {PICTOGRAMS.map(([name, Glyph]) => (
            <button
              type="button"
              key={name}
              aria-label={name}
              title={name}
              onClick={(e) => {
                const path = [...e.currentTarget.querySelectorAll("path")].map((p) => p.getAttribute("d")).join(" ");
                choose("icon", path, name);
              }}
            >
              <Glyph size={22} weight="fill" aria-hidden />
            </button>
          ))}
        </div>
      </div>
      <Swatches label="Couleur" value={card.color} options={COLORS} free onChange={(color) => onSave({ card: { ...card, color } })} />
      {card.figure !== "block" && <Select label="Derrière" value={card.backing} options={backings as Record<Backing, string>} onChange={(backing) => onSave({ card: { ...card, backing } })} />}
      {card.figure !== "block" && card.backing !== "none" && <Swatches label={card.backing === "plate" ? "Couleur de la plaque" : "Couleur du contour"} value={card.back} options={BACKS} free onChange={(back) => onSave({ card: { ...card, back } })} />}
      {stroke && <RangeField label="Épaisseur" value={card.thickness} min={0.003} max={0.05} step={0.001} format={(v) => `${Math.round(v * 1000) / 10} %`} onDraft={(thickness) => onDraft({ card: { ...card, thickness } })} onSave={(thickness) => onSave({ card: { ...card, thickness } })} />}
      {card.figure !== "icon" && (
        <>
          <RangeField label="Largeur" value={layer.w} min={0.03} max={1.2} step={0.01} format={percent} onDraft={(w) => onDraft({ w })} onSave={(w) => onSave({ w })} />
          <RangeField label="Hauteur" value={layer.h} min={0.02} max={1.2} step={0.01} format={percent} onDraft={(h) => onDraft({ h })} onSave={(h) => onSave({ h })} />
        </>
      )}
    </>
  );
}
