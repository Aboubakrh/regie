import { useState, type FormEvent } from "react";
import { ArrowSquareOut, CurrencyCircleDollar, PencilSimple, Plus, Trash } from "@phosphor-icons/react";
import { openUrl } from "@tauri-apps/plugin-opener";
import { useRecords, useSave } from "../../data/hooks";
import { resourceStateLabel, resourceTypeLabel } from "../../domain/labels";
import type { Resource } from "../../domain/types";
import { Button, IconButton, Input, Select } from "../../ui/controls";
import { Dialog } from "../../ui/Dialog";
import { Empty, LoadError, SkeletonRows, useToast } from "../../ui/feedback";
import { useUndoableRemove } from "../useUndoableRemove";

export function ResourcesView() {
  const { data, isError, error, refetch } = useRecords("resource");
  const remove = useUndoableRemove("resource");
  const toast = useToast();
  const [editing, setEditing] = useState<Resource | "new" | null>(null);
  return (
    <>
      <header className="view-head">
        <h1>Revenus</h1>
        <div className="end">
          <Button variant="primary" icon={Plus} onClick={() => setEditing("new")}>Nouvel élément</Button>
        </div>
      </header>
      <div className="view-body">
        <div className="column">
          {isError && <LoadError error={error} retry={() => void refetch()} />}
          {!data && !isError && <SkeletonRows count={4} />}
          {data?.length === 0 && (
            <Empty icon={CurrencyCircleDollar} title="Rien à proposer pour l’instant" text="Commence par une page de liens, puis un guide à offrir ou à vendre et un kit média pour les marques." />
          )}
          {data?.map((r) => (
            <div className="row" key={r.id}>
              <div className="grow">
                <strong>{r.title}</strong>
                <div className="muted">{[resourceTypeLabel[r.type], r.price].filter(Boolean).join(", ")}</div>
              </div>
              <span className={r.state === "live" ? "published" : "muted"}>{resourceStateLabel[r.state]}</span>
              {r.url && (
                <IconButton label={`Ouvrir ${r.title}`} icon={ArrowSquareOut} onClick={() => void openUrl(r.url).catch((e) => toast({ text: String(e), tone: "error" }))} />
              )}
              <IconButton label={`Modifier ${r.title}`} icon={PencilSimple} onClick={() => setEditing(r)} />
              <IconButton label={`Supprimer ${r.title}`} icon={Trash} onClick={() => remove(r.id, r.title)} />
            </div>
          ))}
        </div>
      </div>
      {editing && <ResourceDialog resource={editing === "new" ? null : editing} onClose={() => setEditing(null)} />}
    </>
  );
}

function ResourceDialog({ resource, onClose }: { resource: Resource | null; onClose: () => void }) {
  const save = useSave("resource");
  const [draft, setDraft] = useState({
    title: resource?.title ?? "",
    type: resource?.type ?? "links",
    state: resource?.state ?? "todo",
    url: resource?.url ?? "",
    price: resource?.price ?? "",
  });
  const set = (change: Partial<typeof draft>) => setDraft({ ...draft, ...change });
  const submit = (e: FormEvent) => {
    e.preventDefault();
    save.mutate({ id: resource?.id ?? null, patch: draft }, { onSuccess: onClose });
  };
  return (
    <Dialog title={resource ? "Modifier l’élément" : "Nouvel élément"} onClose={onClose}>
      <form className="form" onSubmit={submit}>
        <Input label="Nom" required value={draft.title} onChange={(e) => set({ title: e.target.value })} />
        <div className="form-pair">
          <Select label="Type" value={draft.type} options={resourceTypeLabel} onChange={(type) => set({ type })} />
          <Select label="État" value={draft.state} options={resourceStateLabel} onChange={(state) => set({ state })} />
        </div>
        <Input label="Lien" type="url" placeholder="https://" value={draft.url} onChange={(e) => set({ url: e.target.value })} />
        <Input label="Prix" placeholder="Gratuit, 5 000 FCFA" value={draft.price} onChange={(e) => set({ price: e.target.value })} />
        {save.isError && <p className="form-error">{String(save.error)}</p>}
        <div className="form-actions">
          <Button onClick={onClose}>Annuler</Button>
          <Button variant="primary" type="submit" disabled={!draft.title.trim() || save.isPending}>Enregistrer</Button>
        </div>
      </form>
    </Dialog>
  );
}
