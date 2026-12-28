import { DeviceMobile, Monitor, Square, type Icon } from "@phosphor-icons/react";
import { aspectLabel } from "../../domain/labels";
import type { Aspect } from "../../domain/types";

const ICONS: Record<Aspect, Icon> = { portrait: DeviceMobile, square: Square, landscape: Monitor };

/** Regarde le montage dans un autre format, sans rien changer. */
export function FormatView({ own, seen, onSee }: { own: Aspect; seen: Aspect; onSee: (aspect: Aspect) => void }) {
  return (
    <div className="format-view" role="group" aria-label="Format regardé">
      {(Object.keys(ICONS) as Aspect[]).map((aspect) => {
        const Glyph = ICONS[aspect];
        const label = aspect === own ? `${aspectLabel[aspect]}, le format de la vidéo` : `Voir en ${aspectLabel[aspect].toLowerCase()}. Rien ne change dans la vidéo`;
        return <button type="button" key={aspect} className="icon-button" aria-pressed={seen === aspect} aria-label={label} data-tip={label} onClick={() => onSee(aspect)}><Glyph size={18} aria-hidden /></button>;
      })}
    </div>
  );
}
