import { useState, type FormEvent } from "react";
import { useSave } from "../../data/hooks";
import { formatLabel, platformLabel } from "../../domain/labels";
import type { Format, Platform } from "../../domain/types";
import { Button, Input, Select } from "../../ui/controls";
import { DateInput } from "../../ui/DateInput";
import { usePreferences } from "../../ui/preferences";
import { Dialog } from "../../ui/Dialog";

interface Props {
  date: string;
  onClose: () => void;
  onCreated: (id: string) => void;
}

export function NewContentDialog({ date, onClose, onCreated }: Props) {
  const save = useSave("content");
  const defaults = usePreferences();
  const [title, setTitle] = useState("");
  const [scheduledFor, setScheduledFor] = useState<string | null>(date || null);
  const [platform, setPlatform] = useState<Platform>(defaults.platform);
  const [format, setFormat] = useState<Format>(defaults.format);
  const submit = (e: FormEvent) => {
    e.preventDefault();
    save.mutate(
      { id: null, patch: { title: title.trim(), platform, format, style: defaults.style, scheduledFor } },
      { onSuccess: (content) => onCreated(content.id) },
    );
  };
  return (
    <Dialog title="Nouveau contenu" onClose={onClose}>
      <form className="form" onSubmit={submit}>
        <Input label="Titre" required value={title} onChange={(e) => setTitle(e.target.value)} />
        <div className="form-pair">
          <Select label="Plateforme" value={platform} options={platformLabel} onChange={setPlatform} />
          <Select label="Format" value={format} options={formatLabel} onChange={setFormat} />
        </div>
        <DateInput label="Date prévue (facultatif)" value={scheduledFor} onChange={setScheduledFor} />
        {save.isError && <p className="form-error">{String(save.error)}</p>}
        <div className="form-actions">
          <Button onClick={onClose}>Annuler</Button>
          <Button variant="primary" type="submit" disabled={!title.trim() || save.isPending}>
            Créer
          </Button>
        </div>
      </form>
    </Dialog>
  );
}
