import { captionEffectLabel, captionPlaceLabel, captionStyleLabel } from "../../domain/labels";
import type { Content, Patch } from "../../domain/types";
import { RangeField, Select } from "../../ui/controls";
import { usePatch } from "../usePatch";

const COLORS: Record<string, string> = {
  "": "Couleur du style",
  "#FFFFFF": "Blanc",
  "#1B1C1E": "Noir",
  "#FFD23F": "Jaune",
  "#FF7A45": "Orange",
  "#FF5C5C": "Rouge",
  "#8FB4FF": "Bleu clair",
  "#2E4A96": "Bleu",
};

/** Style des sous-titres de toute la vidéo. */
export function CaptionLook({ content }: { content: Content }) {
  const patch = usePatch("content");
  const set = (change: Patch<"content">) => void patch(content.id, change);
  return (
    <>
      <div className="form-pair">
        <Select label="Sous-titres" value={content.captionStyle} options={captionStyleLabel} onChange={(captionStyle) => set({ captionStyle })} />
        <Select label="Position" value={content.captionPlace} options={captionPlaceLabel} onChange={(captionPlace) => set({ captionPlace })} />
      </div>
      {content.captionStyle !== "none" && (
        <>
          <Select label="Effet" value={content.captionEffect} options={captionEffectLabel} onChange={(captionEffect) => set({ captionEffect })} />
          <RangeField label="Taille" value={content.captionSize} min={60} max={180} step={5} format={(v) => `${v} %`} onSave={(captionSize) => set({ captionSize })} />
          <Swatches label="Couleur du texte" value={content.captionColor} onChange={(captionColor) => set({ captionColor })} />
          {content.captionEffect === "highlight" && <Swatches label="Couleur du mot dit" value={content.captionAccent} onChange={(captionAccent) => set({ captionAccent })} />}
        </>
      )}
    </>
  );
}

function Swatches({ label, value, onChange }: { label: string; value: string; onChange: (value: string) => void }) {
  return (
    <fieldset className="swatches">
      <legend className="legend">{label}</legend>
      {Object.entries(COLORS).map(([color, name]) => (
        <button key={color} type="button" aria-pressed={color === value} aria-label={name} title={name} className={color ? undefined : "auto"} style={color ? { background: color } : undefined} onClick={() => onChange(color)}>
          {!color && "Auto"}
        </button>
      ))}
    </fieldset>
  );
}
