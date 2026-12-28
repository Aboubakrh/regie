import { Play, Trash, X } from "@phosphor-icons/react";
import type { Marker } from "../../domain/types";
import { DraftArea, Hint, IconButton, SecondsField } from "../../ui/controls";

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
        <h2>Repère<Hint>{`${on ? `Posé sur ${on} : il le suit quand tu le déplaces ou le coupes. ` : ""}Pour marquer tout un passage, tire son bord droit ou donne-lui une durée.`}</Hint></h2>
        <span className="head-tools">
          {marker.durationMs > 0 && <IconButton label="Lire ce passage" icon={Play} onClick={onPlay} />}
          <IconButton label="Supprimer (Suppr)" icon={Trash} onClick={onDelete} />
          <IconButton label="Fermer" icon={X} onClick={onClose} />
        </span>
      </header>
      <DraftArea label="Nom" singleLine value={marker.title} onSave={(title) => title.trim() && onSave({ title: title.trim() })} />
      <div className="form-pair">
        <SecondsField label="Début (s)" value={marker.startMs} onSave={(startMs) => onSave({ startMs })} />
        <SecondsField label="Durée (s)" value={marker.durationMs} onSave={(durationMs) => onSave({ durationMs })} />
      </div>
    </>
  );
}
