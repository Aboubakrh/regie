import { useId } from "react";
import { X } from "@phosphor-icons/react";
import { IconButton } from "./controls";

interface Props {
  label: string;
  value: string | null;
  onChange: (value: string | null) => void;
}

/** WebKitGTK affiche la date du jour dans un champ vide : on l'indique donc clairement. */
export function DateInput({ label, value, onChange }: Props) {
  const id = useId();
  return (
    <div className="field">
      <label htmlFor={id}>{label}</label>
      <div className={`date ${value ? "" : "is-empty"}`}>
        <input id={id} type="date" value={value ?? ""} onChange={(e) => onChange(e.target.value || null)} />
        {value ? (
          <IconButton label="Effacer la date" icon={X} onClick={() => onChange(null)} />
        ) : (
          <span aria-hidden>Aucune date</span>
        )}
      </div>
    </div>
  );
}
