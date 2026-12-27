import { useDeferredValue, useState } from "react";
import { useFonts } from "../../data/hooks";
import { Input } from "../../ui/controls";
import { Dialog } from "../../ui/Dialog";
import { SkeletonRows } from "../../ui/feedback";

/** Au-delà, afficher chaque nom dans sa police ralentirait la liste. */
const SHOWN = 60;

interface Props {
  value: string | null;
  onChoose: (font: string | null) => void;
  onClose: () => void;
}

/** Le choix s'applique tout de suite : l'application entière sert d'aperçu. */
export function FontPicker({ value, onChoose, onClose }: Props) {
  const { data, isError, error } = useFonts();
  const [search, setSearch] = useState("");
  const needle = useDeferredValue(search).trim().toLowerCase();
  const found = data?.filter((name) => name.toLowerCase().includes(needle)) ?? [];
  const option = (name: string | null) => (
    <li key={name ?? ""}>
      <button type="button" aria-pressed={value === name} style={name ? { fontFamily: JSON.stringify(name) } : undefined} onClick={() => onChoose(name)}>
        {name ?? "Police de Régie"}
      </button>
    </li>
  );
  return (
    <Dialog title="Choisir une police" onClose={onClose}>
      <div className="form">
        <Input label="Rechercher" type="search" value={search} onChange={(e) => setSearch(e.target.value)} />
        {isError && <p className="form-error">{String(error)}</p>}
        {!data && !isError && <SkeletonRows count={5} />}
        {data && (
          <ul className="fonts">
            {!needle && option(null)}
            {found.slice(0, SHOWN).map(option)}
          </ul>
        )}
        <p className="muted">
          {data && found.length === 0 && "Aucune police de ce nom. Installe-la sur ce PC, puis rouvre cette fenêtre."}
          {found.length > SHOWN && `${SHOWN} polices affichées sur ${found.length}. Cherche par nom pour voir les autres.`}
        </p>
      </div>
    </Dialog>
  );
}
