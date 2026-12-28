import { useState, type ReactNode } from "react";
import { BookmarkSimple, BookmarksSimple, Copy, DownloadSimple, File, FilmStrip, FolderOpen, FolderSimple, Globe, ImageSquare, Microphone, Monitor, MusicNotes, Play, Plus, Sparkle, SpeakerHigh, Stack, Trash, VideoCamera, type Icon } from "@phosphor-icons/react";
import { gateway } from "../../data/gateway";
import { useLibrary, type MediaUrls } from "../../data/hooks";
import { jobLabel } from "../../domain/labels";
import { clock, fileSize, isPicture } from "../../domain/timeline";
import type { Asset, Content, Job } from "../../domain/types";
import { Button, IconButton, Progress, Tabs } from "../../ui/controls";
import { useToast } from "../../ui/feedback";
import { FolderBar, FolderDialog, inFolder } from "../folders/Folders";
import { EffectsShelf } from "../shelf/EffectsShelf";
import { MyShelf } from "../shelf/MyShelf";
import { OnlineShelf } from "../shelf/OnlineShelf";
import { useKeep } from "../shelf/useKeep";
import { useUndoableRemove } from "../useUndoableRemove";
import { dragData } from "./Timeline";
import type { Upload } from "./useImport";

/** « Mon titre v3 brouillon.mp4 » devient « Version 3, brouillon ». */
const nameOf = (asset: Asset) => {
  const version = asset.origin === "render" ? asset.title.match(/ v(\d+)( brouillon)?\.(mp4|mp3)$/) : null;
  return version ? `${version[3] === "mp3" ? "Son" : "Version"} ${version[1]}${version[2] ? ", brouillon" : ""}` : asset.title;
};

const ICONS: Record<Asset["category"], Icon> = { video: FilmStrip, image: ImageSquare, audio: SpeakerHigh, file: File };

interface Props {
  content: Content;
  assets: Asset[];
  used: Set<string | null>;
  jobs: Job[];
  uploads: Upload[];
  urls: MediaUrls;
  onImport: () => void;
  onRecord: () => void;
  onCompose: () => void;
  onFilm: () => void;
  onScreen: () => void;
  /** Pose l’image ou la vidéo par-dessus les plans. */
  onOverlay: (asset: Asset) => void;
  onUse: (asset: Asset) => void;
  onView: (asset: Asset) => void;
  /** Prend un bruitage, un fichier commun ou un résultat en ligne, puis le place. */
  onTake: (reference: string, overlay: boolean) => Promise<void>;
  onSuggest: () => void;
}

const PLACES = { video: "Fichiers de la vidéo", effects: "Bruitages de Régie", mine: "Ma bibliothèque", online: "Chercher en ligne" };
type Place = keyof typeof PLACES;
const PLACE_ICONS: Record<Place, Icon> = { video: FilmStrip, effects: SpeakerHigh, mine: BookmarksSimple, online: Globe };
/** Reste sur la même partie quand on passe d'une page à l'autre. */
let lastPlace: Place = "video";

export function LibraryPanel(props: Props) {
  const { urls, onTake, onSuggest } = props;
  const [place, setPlace] = useState(lastPlace);
  const use = (reference: string) => onTake(reference, false);
  const overlay = (reference: string) => onTake(reference, true);
  const parts: Record<Place, ReactNode> = {
    video: <VideoFiles {...props} />,
    effects: (
      <>
        <Button icon={Sparkle} onClick={onSuggest}>Proposer des sons</Button>
        <EffectsShelf urls={urls} onUse={(r) => void use(r)} />
      </>
    ),
    mine: <MyShelf urls={urls} onUse={(r) => void use(r)} onOverlay={(r) => void overlay(r)} />,
    online: <OnlineShelf urls={urls} onUse={use} onOverlay={overlay} />,
  };
  return (
    <section className="library" aria-label="Fichiers">
      <Tabs label="Où chercher" value={place} options={PLACES} icons={PLACE_ICONS} onChange={(next) => {
        lastPlace = next;
        setPlace(next);
      }} />
      {parts[place]}
    </section>
  );
}

/** Phrases à recopier dans la légende, pour les fichiers dont l'auteur doit être cité. */
function Credits({ assets }: { assets: Asset[] }) {
  const toast = useToast();
  const lines = [...new Set(assets.map((a) => a.credit).filter(Boolean))];
  if (lines.length === 0) return null;
  const copy = () =>
    navigator.clipboard.writeText(lines.join("\n")).then(
      () => toast({ text: "Crédits copiés. Colle-les dans la légende." }),
      () => toast({ text: "Copie impossible", tone: "error" }),
    );
  return (
    <div className="notice">
      <span>{lines.length === 1 ? "Un auteur doit être cité" : `${lines.length} auteurs doivent être cités`} sous cette vidéo.</span>
      <Button icon={Copy} onClick={() => void copy()}>Copier les crédits</Button>
    </div>
  );
}

function VideoFiles({ content, assets, used, jobs, uploads, urls, onImport, onRecord, onCompose, onFilm, onScreen, onOverlay, onUse, onView }: Props) {
  const toast = useToast();
  const { data: library } = useLibrary();
  const sources = assets.filter((a) => a.origin === "import").sort((a, b) => a.title.localeCompare(b.title, "fr", { numeric: true }));
  const [open, setOpen] = useState<string | null>(null);
  const [filed, setFiled] = useState<Asset | null>(null);
  const keep = useKeep();
  const renders = assets.filter((a) => a.origin === "render").sort((a, b) => b.id.localeCompare(a.id));
  const openFolder = (withFiles: boolean) =>
    gateway.openFolder(content.id, withFiles).catch((e) => toast({ text: String(e), tone: "error" }));
  return (
    <>
      <div className="icon-row">
        <Button icon={Plus} title="Ou glisse-les ici. « plan-03 » rejoint seul le plan 3" onClick={onImport}>Importer des fichiers</Button>
        <Button icon={FolderOpen} onClick={() => void openFolder(false)} title="Tout fichier enregistré dans ce dossier arrive ici tout seul">
          Ouvrir le dossier de la vidéo
        </Button>
        <Button icon={VideoCamera} onClick={onFilm} title="Avec un téléphone Android branché en USB">Filmer avec le téléphone</Button>
        <Button icon={Monitor} onClick={onScreen} title="Enregistre l’écran de ce PC sur un plan">Filmer mon écran</Button>
        <Button icon={Microphone} onClick={onRecord}>Enregistrer ma voix</Button>
        <Button icon={MusicNotes} onClick={onCompose}>Composer une musique</Button>
        {sources.length > 0 && <Button icon={DownloadSimple} title="Pour les ouvrir dans un autre logiciel" onClick={() => void openFolder(true)}>Copier les fichiers dans le dossier</Button>}
      </div>
      {library && !library.tools && (
        <p className="notice">ffmpeg manque sur ce PC : pas de miniatures ni d’export. Installe-le, puis relance Régie.</p>
      )}
      <Activity jobs={jobs.filter((j) => j.kind !== "render")} uploads={uploads} />
      {sources.length === 0 && jobs.length === 0 && uploads.length === 0 && (
        <p className="muted">Glisse tes fichiers ici.</p>
      )}
      <Credits assets={sources.filter((a) => used.has(a.id))} />
      {sources.length > 1 && <FolderBar kind="asset" items={sources} open={open} onOpen={setOpen} />}
      {filed && <FolderDialog kind="asset" items={sources} moved={[filed]} onClose={() => setFiled(null)} />}
      <ul className="files">
        {inFolder(sources, open).map((a) => <FileRow key={a.id} asset={a} onKeep={a.category !== "file" ? () => void keep(`biblio/${a.id}`, a.title) : undefined} onFile={() => setFiled(a)} used={used.has(a.id)} urls={urls} onUse={() => onUse(a)} onOverlay={isPicture(a) ? () => onOverlay(a) : undefined} onView={() => onView(a)} />)}
      </ul>
      {renders.length > 0 && (
        <>
          <h2>Exports</h2>
          <ul className="files">
            {renders.map((a) => <FileRow key={a.id} asset={a} used urls={urls} onView={() => onView(a)} />)}
          </ul>
        </>
      )}
    </>
  );
}

function Activity({ jobs, uploads }: { jobs: Job[]; uploads: Upload[] }) {
  if (jobs.length + uploads.length === 0) return null;
  return (
    <ul className="activity" aria-label="En cours">
      {uploads.map((u) => (
        <li key={u.name}>
          <span className="ellipsis">{u.name}</span>
          <small>Copie</small>
          <Progress value={u.progress} label={u.name} />
        </li>
      ))}
      {jobs.map((j) => (
        <li key={j.id}>
          <span className="ellipsis">{j.label}</span>
          <small>
            {jobLabel[j.kind]}
            {j.bytes !== null && `, ${fileSize(j.bytes)}`}
          </small>
          <Progress value={j.progress} label={j.label} />
        </li>
      ))}
    </ul>
  );
}

interface FileRowProps {
  asset: Asset;
  used: boolean;
  urls: MediaUrls;
  onUse?: () => void;
  onFile?: () => void;
  onKeep?: () => void;
  onOverlay?: () => void;
  onView: () => void;
}

function FileRow({ asset, used, urls, onUse, onFile, onKeep, onOverlay, onView }: FileRowProps) {
  const remove = useUndoableRemove("asset");
  const Glyph = ICONS[asset.category];
  const here = urls.has(asset.hash);
  const viewable = here && asset.category !== "file";
  const poster = urls.poster(asset.hash);
  const details = [
    asset.durationMs > 0 && clock(asset.durationMs),
    fileSize(asset.size),
    asset.version > 1 && `version ${asset.version}`,
    here ? !used && "pas utilisé" : "sur l’autre PC",
  ].filter(Boolean);
  return (
    <li
      className="file"
      draggable={asset.category !== "file"}
      onDragStart={(e) => {
        e.dataTransfer.setData("text/plain", dragData("asset", asset.id));
        e.dataTransfer.effectAllowed = "copyMove";
      }}
    >
      <button type="button" className="thumb" disabled={!viewable} aria-label={`Voir ${asset.title}`} onClick={onView}>
        {poster ? <img src={poster} alt="" draggable={false} /> : <Glyph size={20} aria-hidden />}
        {viewable && <span className="thumb-play"><Play size={16} weight="fill" aria-hidden /></span>}
      </button>
      <div className="file-text">
        <span className="ellipsis" title={asset.title}>{nameOf(asset)}</span>
        <small>{details.join(", ")}</small>
      </div>
      <span className="file-actions">
      {onUse && asset.category !== "file" && <IconButton label="Placer dans le montage" icon={Plus} onClick={onUse} />}
      {onOverlay && <IconButton label="Poser par-dessus les plans" icon={Stack} onClick={onOverlay} />}
      {onKeep && <IconButton label="Garder dans ma bibliothèque" icon={BookmarkSimple} onClick={onKeep} />}
      {onFile && <IconButton label="Ranger dans un dossier" icon={FolderSimple} onClick={onFile} />}
      <IconButton label={`Supprimer ${asset.title}`} icon={Trash} onClick={() => remove(asset.id, asset.title)} />
      </span>
    </li>
  );
}
