import { useState, type FormEvent } from "react";
import { FilmSlate, FilmStrip, LinkBreak, MagnifyingGlass, Moon, Plus, Sun } from "@phosphor-icons/react";
import { useMediaUrls, useRecords, useSave, type MediaUrls } from "../data/hooks";
import { statusLabel } from "../domain/labels";
import { clock, productionOf, type Production } from "../domain/timeline";
import { Button, IconButton, Input } from "../ui/controls";
import { Dialog } from "../ui/Dialog";
import { Empty, LoadError, SkeletonRows } from "../ui/feedback";
import { setPreferences, usePreferences } from "../ui/preferences";
import { leave } from "./link";

/** Au-delà, chercher va plus vite que faire défiler. */
const MANY = 8;

export function Home({ onOpen }: { onOpen: (id: string) => void }) {
  const contents = useRecords("content");
  const scenes = useRecords("scene");
  const cues = useRecords("cue");
  const assets = useRecords("asset");
  const urls = useMediaUrls();
  const [search, setSearch] = useState("");
  const [dialog, setDialog] = useState<"new" | "leave" | null>(null);
  const failed = [contents, scenes, cues, assets].find((q) => q.isError);
  const dark = usePreferences().theme === "dark" || document.documentElement.dataset.theme === "dark";
  const wanted = search.trim().toLowerCase();
  const list = contents.data
    ?.filter((c) => c.title.toLowerCase().includes(wanted))
    // Ce qui est en cours d'abord, le plus récent en haut.
    .sort((a, b) => Number(a.status === "published") - Number(b.status === "published") || b.id.localeCompare(a.id))
    .map((c) => productionOf(c, scenes.data ?? [], cues.data ?? [], assets.data ?? []));
  return (
    <>
      <header className="phone-head">
        <h1>Régie</h1>
        <IconButton label={dark ? "Thème clair" : "Thème sombre"} icon={dark ? Sun : Moon} onClick={() => setPreferences({ theme: dark ? "light" : "dark" })} />
        <IconButton label="Ne plus relier ce téléphone" icon={LinkBreak} onClick={() => setDialog("leave")} />
        <Button variant="primary" icon={Plus} onClick={() => setDialog("new")}>Vidéo</Button>
      </header>
      <div className="phone-body">
        {(contents.data?.length ?? 0) > MANY && (
          <div className="phone-search">
            <MagnifyingGlass size={18} aria-hidden />
            <Input label="Chercher une vidéo" hideLabel type="search" placeholder="Chercher" value={search} onChange={(e) => setSearch(e.target.value)} />
          </div>
        )}
        {failed && <LoadError error={failed.error} retry={() => void failed.refetch()} />}
        {!list && !failed && <SkeletonRows count={6} />}
        {list?.length === 0 && <Empty icon={FilmStrip} title={wanted ? "Rien à ce nom" : "Aucune vidéo"} text={wanted ? "Essaie un autre mot." : "Crée ta première vidéo ici, ou sur ton PC."} />}
        <ul className="videos">
          {list?.map((p) => <VideoRow key={p.content.id} production={p} urls={urls} onOpen={() => onOpen(p.content.id)} />)}
        </ul>
      </div>
      {dialog === "new" && <NewVideo onClose={() => setDialog(null)} onCreated={onOpen} />}
      {dialog === "leave" && (
        <Dialog title="Ne plus relier ce téléphone ?" onClose={() => setDialog(null)}>
          <div className="form">
            <p>Tes vidéos restent sur ton PC. Il faudra viser un nouveau code pour revenir.</p>
            <div className="form-actions">
              <Button onClick={() => setDialog(null)}>Annuler</Button>
              <Button variant="danger" onClick={() => void leave()}>Ne plus relier</Button>
            </div>
          </div>
        </Dialog>
      )}
    </>
  );
}

function VideoRow({ production: { content, placed, total }, urls, onOpen }: { production: Production; urls: MediaUrls; onOpen: () => void }) {
  const poster = placed.map((p) => urls.poster(p.asset?.hash)).find(Boolean);
  const plans = placed.length === 0 ? "" : `, ${placed.length} plan${placed.length > 1 ? "s" : ""}, ${clock(total)}`;
  return (
    <li>
      <button type="button" onClick={onOpen}>
        <span className="cover">{poster ? <img src={poster} alt="" loading="lazy" /> : <FilmSlate size={22} aria-hidden />}</span>
        <span className="grow">
          <strong>{content.title}</strong>
          <span className="muted">{statusLabel[content.status]}{plans}</span>
        </span>
      </button>
    </li>
  );
}

function NewVideo({ onClose, onCreated }: { onClose: () => void; onCreated: (id: string) => void }) {
  const save = useSave("content");
  const [title, setTitle] = useState("");
  const submit = (e: FormEvent) => {
    e.preventDefault();
    save.mutate({ id: null, patch: { title: title.trim() } }, { onSuccess: (made) => onCreated(made.id) });
  };
  return (
    <Dialog title="Nouvelle vidéo" onClose={onClose}>
      <form className="form" onSubmit={submit}>
        <Input label="Titre" required value={title} onChange={(e) => setTitle(e.target.value)} />
        {save.isError && <p className="form-error" role="alert">{String(save.error)}</p>}
        <div className="form-actions">
          <Button onClick={onClose}>Annuler</Button>
          <Button variant="primary" type="submit" disabled={!title.trim() || save.isPending}>Créer</Button>
        </div>
      </form>
    </Dialog>
  );
}
