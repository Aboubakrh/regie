import { useState } from "react";
import { FilmStrip, FolderSimple, ImageSquare, PencilSimple, Plus, SpeakerHigh, Stack, Trash } from "@phosphor-icons/react";
import { gateway } from "../../data/gateway";
import { useRecords, type MediaUrls } from "../../data/hooks";
import { clock, fileSize, isPicture } from "../../domain/timeline";
import type { Asset } from "../../domain/types";
import { Button, IconButton, Input } from "../../ui/controls";
import { Dialog } from "../../ui/Dialog";
import { LoadError, SkeletonRows, useToast } from "../../ui/feedback";
import { FolderBar, FolderDialog, inFolder } from "../folders/Folders";
import { usePatch } from "../usePatch";
import { useUndoableRemove } from "../useUndoableRemove";
import { useListen } from "./listen";
import { Preview, ShelfRow, matches } from "./ShelfRow";

const ICONS = { video: FilmStrip, image: ImageSquare, audio: SpeakerHigh, file: SpeakerHigh };
/** Les modèles de transition et les tables de couleurs ont déjà leur place ailleurs. */
export const isShared = (a: Asset) => a.contentId === null && a.blend === null && a.category !== "file" && a.origin === "import";

interface Props {
  urls: MediaUrls;
  onUse?: (reference: string) => void;
  onOverlay?: (reference: string) => void;
}

/** Sons, logos et images gardés pour toutes les vidéos. */
export function MyShelf({ urls, onUse, onOverlay }: Props) {
  const { data, isError, error, refetch } = useRecords("asset");
  const [search, setSearch] = useState("");
  const [open, setOpen] = useState<string | null>(null);
  const [filed, setFiled] = useState<Asset | null>(null);
  const [edited, setEdited] = useState<Asset | null>(null);
  const [seen, setSeen] = useState<Asset | null>(null);
  const { playing, toggle } = useListen();
  const remove = useUndoableRemove("asset");
  const toast = useToast();
  const mine = data?.filter(isShared).sort((a, b) => a.title.localeCompare(b.title, "fr", { numeric: true })) ?? [];
  const found = inFolder(mine, open).filter((a) => matches(search, a.title, a.folder, ...a.tags));
  const tags = [...new Set(mine.flatMap((a) => a.tags))].sort((a, b) => a.localeCompare(b, "fr"));
  const add = async () => {
    const paths = await gateway.chooseFiles();
    if (!paths) return;
    const failures = await gateway.importFiles(null, paths).catch((e) => [String(e)]);
    if (failures.length > 0) toast({ text: failures.join(" ; "), tone: "error" });
  };
  return (
    <>
      <div className="shelf-tools">
        <Input label="Chercher dans ma bibliothèque" hideLabel type="search" list="shelf-tags" placeholder="Nom ou étiquette" value={search} onChange={(e) => setSearch(e.target.value)} />
        <datalist id="shelf-tags">{tags.map((t) => <option key={t} value={t} />)}</datalist>
        <Button icon={Plus} onClick={() => void add()}>Ajouter</Button>
      </div>
      {isError && <LoadError error={error} retry={() => void refetch()} />}
      {!data && !isError && <SkeletonRows count={5} />}
      {data && mine.length === 0 && (
        <p className="muted">Garde ici tes sons, logos et images préférés : ils servent dans toutes tes vidéos, sur tous tes PC. Le marque-page d’un fichier ou d’un bruitage l’ajoute aussi.</p>
      )}
      {mine.length > 1 && <FolderBar kind="asset" items={mine} open={open} onOpen={setOpen} />}
      {mine.length > 0 && found.length === 0 && <p className="muted">Rien de ce nom ici.</p>}
      <ul className="files">
        {found.map((a) => {
          const sound = a.category === "audio";
          const reference = `biblio/${a.id}`;
          const here = urls.has(a.hash);
          return (
            <ShelfRow
              key={a.id}
              reference={reference}
              title={a.title}
              details={[a.durationMs > 0 && clock(a.durationMs), here ? fileSize(a.size) : "sur l’autre PC", a.tags.slice(0, 3).join(", ")].filter(Boolean).join(", ")}
              icon={ICONS[a.category]}
              picture={urls.poster(a.hash)}
              sound={sound}
              playing={playing === a.id}
              onTry={!here ? undefined : sound ? () => toggle(a.id, urls.file(a.hash), () => toast({ text: "Ce son ne se lit pas ici", tone: "error" })) : () => setSeen(a)}
            >
              {onUse && <IconButton label="Placer dans le montage" icon={Plus} onClick={() => onUse(reference)} />}
              {onOverlay && isPicture(a) && <IconButton label="Poser par-dessus les plans" icon={Stack} onClick={() => onOverlay(reference)} />}
              <IconButton label="Nom et étiquettes" icon={PencilSimple} onClick={() => setEdited(a)} />
              <IconButton label="Ranger dans un dossier" icon={FolderSimple} onClick={() => setFiled(a)} />
              <IconButton label={`Retirer ${a.title} de la bibliothèque`} icon={Trash} onClick={() => remove(a.id, a.title)} />
            </ShelfRow>
          );
        })}
      </ul>
      {filed && <FolderDialog kind="asset" items={mine} moved={[filed]} onClose={() => setFiled(null)} />}
      {edited && <EditDialog asset={edited} known={tags} onClose={() => setEdited(null)} />}
      {seen && <Preview title={seen.title} video={seen.category === "video"} url={seen.category === "video" ? urls.film(seen.hash) : urls.file(seen.hash)} onClose={() => setSeen(null)} />}
    </>
  );
}

function EditDialog({ asset, known, onClose }: { asset: Asset; known: string[]; onClose: () => void }) {
  // L'extension dit au montage de quel fichier il s'agit : elle ne se change pas.
  const dot = asset.title.lastIndexOf(".");
  const extension = dot > 0 ? asset.title.slice(dot) : "";
  const [name, setName] = useState(dot > 0 ? asset.title.slice(0, dot) : asset.title);
  const [text, setText] = useState(asset.tags.join(", "));
  const patch = usePatch("asset");
  const tags = [...new Set(text.split(",").map((t) => t.trim().toLowerCase()).filter(Boolean))].slice(0, 20);
  const others = known.filter((t) => !tags.includes(t)).slice(0, 12);
  return (
    <Dialog title="Nom et étiquettes" onClose={onClose}>
      <form className="form" onSubmit={(e) => {
        e.preventDefault();
        void patch(asset.id, { title: name.trim() + extension, tags }).then(onClose);
      }}>
        <Input label="Nom" value={name} maxLength={120} onChange={(e) => setName(e.target.value)} />
        <Input label="Étiquettes, séparées par des virgules" value={text} maxLength={300} placeholder="intro, logo, client" onChange={(e) => setText(e.target.value)} />
        {others.length > 0 && (
          <div className="shelf-tags">
            {others.map((t) => <button type="button" className="chip" key={t} onClick={() => setText([...tags, t].join(", "))}>{t}</button>)}
          </div>
        )}
        {asset.credit && <p className="muted">À citer : {asset.credit}</p>}
        <div className="form-actions">
          <Button onClick={onClose}>Annuler</Button>
          <Button variant="primary" type="submit" disabled={!name.trim()}>Enregistrer</Button>
        </div>
      </form>
    </Dialog>
  );
}
