import { Eyedropper } from "@phosphor-icons/react";

interface Props {
  label: string;
  value: string;
  /** Une clé vide s'affiche « Auto ». */
  options: Record<string, string>;
  /** Ajoute le choix d'une couleur libre. */
  free?: boolean;
  onChange: (value: string) => void;
}

export function Swatches({ label, value, options, free, onChange }: Props) {
  const own = value !== "" && !(value in options);
  return (
    <fieldset className="swatches">
      <legend className="legend">{label}</legend>
      {Object.entries(options).map(([color, name]) => (
        <button key={color} type="button" aria-pressed={color === value} aria-label={name} title={name} className={color ? undefined : "auto"} style={color ? { background: color } : undefined} onClick={() => onChange(color)}>
          {!color && "Auto"}
        </button>
      ))}
      {free && (
        <label className="free" title="Autre couleur" data-chosen={own || undefined} style={own ? { background: value } : undefined}>
          {!own && <Eyedropper size={16} aria-hidden />}
          <input type="color" aria-label={`${label} : autre couleur`} value={value || "#FFFFFF"} onChange={(e) => onChange(e.target.value.toUpperCase())} />
        </label>
      )}
    </fieldset>
  );
}
