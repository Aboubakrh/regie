import { Play, Trash, X } from "@phosphor-icons/react";
import type { Marker } from "../../domain/types";
import { Button, DraftArea, IconButton, SecondsField } from "../../ui/controls";

interface Props {
  /** À sa place dans le montage. */
  marker: Marker;
  /** Bloc qui le porte. */
  on: string | null;
  onSave: (change: Partial<Marker>) => void;
  onPlay: () => void;
  onDelete: () => void;
  onClose: () => void;
}

export function MarkerSettings({ marker, on, onSave, onPlay, onDelete, onClose }: Props) {
  return (
    <>
      <header>
        <h2 className="ellipsis">Repère</h2>
        <IconButton label="Fermer" icon={X} onClick={onClose} />
      </header>
      <DraftArea label="Nom" singleLine value={marker.title} onSave={(title) => title.trim() && onSave({ title: title.trim() })} />
      <div className="form-pair">
        <SecondsField label="Début (s)" value={marker.startMs} onSave={(startMs) => onSave({ startMs })} />
        <SecondsField label="Durée (s)" value={marker.durationMs} onSave={(durationMs) => onSave({ durationMs })} />
      </div>
      {on && <p className="muted">Posé sur {on} : il le suit quand tu le déplaces ou le coupes.</p>}
      <p className="muted">Pour marquer tout un passage, tire le bord droit du repère ou donne-lui une durée.</p>
      {marker.durationMs > 0 && <Button icon={Play} onClick={onPlay}>Lire ce passage</Button>}
      <Button variant="danger" icon={Trash} onClick={onDelete}>Supprimer le repère</Button>
    </>
  );
}
