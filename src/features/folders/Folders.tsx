/** Dossiers pour ranger les contenus, ou les fichiers d'une vidéo. Un dossier existe tant qu'il contient quelque chose. */
import { useState, type DragEvent } from "react";
import { FolderMinus, FolderSimple, FolderSimplePlus, PencilSimple } from "@phosphor-icons/react";
import { Button, IconButton, Input } from "../../ui/controls";
import { Dialog } from "../../ui/Dialog";
import { history } from "../history";
import { usePatch } from "../usePatch";

type FiledKind = "content" | "asset";
export interface Filed {
  id: string;
  title: string;
  folder: string;
}

export const foldersOf = (items: Filed[]) => [...new Set(items.map((i) => i.folder).filter(Boolean))].sort((a, b) => a.localeCompare(b, "fr", { numeric: true }));
/** `null` montre tout. Un dossier vidé entre-temps aussi. */
export const inFolder = <T extends Filed>(items: T[], open: string | null) => (open !== null && items.some((i) => i.folder === open) ? items.filter((i) => i.folder === open) : items);

function useFile(kind: FiledKind) {
  const patch = usePatch(kind);
  return (ids: string[], folder: string) =>
    history.together(async () => {
      for (const id of ids) await patch(id, { folder });
    });
}

interface BarProps {
  kind: FiledKind;
  items: Filed[];
  open: string | null;
  onOpen: (folder: string | null) => void;
}

/** Une ligne de dossiers : un clic ouvre, un élément glissé dessus s'y range. */
export function FolderBar({ kind, items, open, onOpen }: BarProps) {
  const [creating, setCreating] = useState(false);
  const [renaming, setRenaming] = useState(false);
  const [over, setOver] = useState<string | null>(null);
  const file = useFile(kind);
  const names = foldersOf(items);
  const shown = open !== null && names.includes(open) ? open : null;
  const inside = items.filter((i) => i.folder === shown);
  const target = (folder: string) => ({
    onDragOver: (e: DragEvent) => {
      e.preventDefault();
      setOver(folder);
    },
    onDragLeave: () => setOver(null),
    onDrop: (e: DragEvent) => {
      const [type, id] = e.dataTransfer.getData("text/plain").split(":");
      setOver(null);
      if (type !== kind) return;
      e.preventDefault();
      e.stopPropagation();
      // Un fichier de la bibliothèque arrive avec sa provenance : « biblio/… ».
      void file([id.replace("biblio/", "")], folder);
    },
  });
  return (
    <div className="folders" role="group" aria-label="Dossiers">
      {names.length > 0 && (
        <button type="button" aria-pressed={shown === null} className={over === "" ? "over" : ""} title="Tout montrer. Glisse un élément ici pour le sortir de son dossier." onClick={() => onOpen(null)} {...target("")}>
          Tout <small>{items.length}</small>
        </button>
      )}
      {names.map((name) => (
        <button type="button" key={name} aria-pressed={shown === name} className={over === name ? "over" : ""} title={name} onClick={() => onOpen(shown === name ? null : name)} {...target(name)}>
          <FolderSimple size={16} weight={shown === name ? "fill" : "regular"} aria-hidden />
          <span className="ellipsis">{name}</span> <small>{items.filter((i) => i.folder === name).length}</small>
        </button>
      ))}
      <button type="button" className="new" disabled={items.length === 0} title="Nouveau dossier" onClick={() => setCreating(true)}>
        <FolderSimplePlus size={16} aria-hidden />
        {names.length === 0 && "Nouveau dossier"}
      </button>
      {shown !== null && (
        <span className="folder-tools">
          <IconButton label="Renommer ce dossier" icon={PencilSimple} onClick={() => setRenaming(true)} />
          <IconButton
            label="Défaire ce dossier, sans rien supprimer"
            icon={FolderMinus}
            onClick={() => {
              void file(inside.map((i) => i.id), "");
              onOpen(null);
            }}
          />
        </span>
      )}
      {creating && <NewFolder kind={kind} items={items} onClose={() => setCreating(false)} onDone={onOpen} />}
      {renaming && shown !== null && (
        <NameDialog title="Renommer le dossier" initial={shown} onClose={() => setRenaming(false)} onSave={async (name) => {
          await file(inside.map((i) => i.id), name);
          onOpen(name);
        }} />
      )}
    </div>
  );
}

function NameDialog({ title, initial, onSave, onClose }: { title: string; initial: string; onSave: (name: string) => Promise<void>; onClose: () => void }) {
  const [name, setName] = useState(initial);
  return (
    <Dialog title={title} onClose={onClose}>
      <form className="form" onSubmit={(e) => {
        e.preventDefault();
        void onSave(name.trim()).then(onClose);
      }}>
        <Input label="Nom" value={name} maxLength={60} onChange={(e) => setName(e.target.value)} />
        <div className="form-actions">
          <Button onClick={onClose}>Annuler</Button>
          <Button variant="primary" type="submit" disabled={!name.trim()}>Enregistrer</Button>
        </div>
      </form>
    </Dialog>
  );
}

function NewFolder({ kind, items, onClose, onDone }: { kind: FiledKind; items: Filed[]; onClose: () => void; onDone: (folder: string) => void }) {
  const [name, setName] = useState("");
  const [chosen, setChosen] = useState<ReadonlySet<string>>(new Set());
  const file = useFile(kind);
  const toggle = (id: string) => setChosen(new Set(chosen.has(id) ? [...chosen].filter((c) => c !== id) : [...chosen, id]));
  return (
    <Dialog title="Nouveau dossier" onClose={onClose}>
      <form className="form" onSubmit={(e) => {
        e.preventDefault();
        void file([...chosen], name.trim()).then(() => {
          onDone(name.trim());
          onClose();
        });
      }}>
        <Input label="Nom" value={name} maxLength={60} placeholder={kind === "asset" ? "Captures, musiques, logos" : "Série Docker, client, formation"} onChange={(e) => setName(e.target.value)} />
        <fieldset className="folder-choice">
          <legend className="legend">Que veux-tu y ranger ?</legend>
          {items.map((i) => (
            <label className="check" key={i.id}>
              <input type="checkbox" checked={chosen.has(i.id)} onChange={() => toggle(i.id)} />
              <span className="ellipsis">{i.title}</span>
              {i.folder && <small className="muted">{i.folder}</small>}
            </label>
          ))}
        </fieldset>
        <div className="form-actions">
          <Button onClick={onClose}>Annuler</Button>
          <Button variant="primary" type="submit" disabled={!name.trim() || chosen.size === 0}>Créer</Button>
        </div>
      </form>
    </Dialog>
  );
}

/** Range des éléments dans un dossier existant ou nouveau. */
export function FolderDialog({ kind, items, moved, onClose }: { kind: FiledKind; items: Filed[]; moved: Filed[]; onClose: () => void }) {
  const [name, setName] = useState("");
  const file = useFile(kind);
  const now = moved[0]?.folder ?? "";
  const put = (folder: string) => void file(moved.map((m) => m.id), folder).then(onClose);
  return (
    <Dialog title="Ranger dans un dossier" onClose={onClose}>
      <form className="form" onSubmit={(e) => {
        e.preventDefault();
        if (name.trim()) put(name.trim());
      }}>
        {foldersOf(items).length > 0 && (
          <div className="folders">
            {foldersOf(items).map((f) => (
              <button type="button" key={f} aria-pressed={f === now} onClick={() => put(f)}><FolderSimple size={16} aria-hidden /><span className="ellipsis">{f}</span></button>
            ))}
          </div>
        )}
        <Input label="Nouveau dossier" value={name} maxLength={60} onChange={(e) => setName(e.target.value)} />
        <div className="form-actions">
          {now && <Button icon={FolderMinus} onClick={() => put("")}>Sortir du dossier</Button>}
          <Button variant="primary" type="submit" disabled={!name.trim()}>Ranger</Button>
        </div>
      </form>
    </Dialog>
  );
}
