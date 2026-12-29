import { useRef, useState } from "react";
import { FileAudio, MusicNotes, Pause, Play, Plus } from "@phosphor-icons/react";
import { useQueryClient } from "@tanstack/react-query";
import { gateway } from "../data/gateway";
import { recordsKey, type MediaUrls } from "../data/hooks";
import { clock, guessTrack } from "../domain/timeline";
import type { Asset, Content, Cue, Genre, Track } from "../domain/types";
import { GENRES } from "../features/atelier/MusicDialog";
import { EffectsShelf } from "../features/shelf/EffectsShelf";
import { useListen } from "../features/shelf/listen";
import { fetchInto } from "../features/shelf/useKeep";
import { Button, IconButton, Tabs } from "../ui/controls";
import { Dialog } from "../ui/Dialog";
import { useToast } from "../ui/feedback";

const PAGES = { files: "Mes sons", music: "Musique", effects: "Bruitages" };

interface Props {
  content: Content;
  assets: Asset[];
  cues: Cue[];
  urls: MediaUrls;
  total: number;
  onFiles: (files: FileList | null) => void;
  /** Prend la place de la musique précédente. */
  onMusic: (asset: Asset) => void;
  onAdd: (asset: Asset, track: Track, volume?: number) => void;
  onClose: () => void;
}

export function AddSound({ content, assets, cues, urls, total, onFiles, onMusic, onAdd, onClose }: Props) {
  const client = useQueryClient();
  const toast = useToast();
  const input = useRef<HTMLInputElement>(null);
  const { playing, toggle, stop } = useListen();
  const [page, setPage] = useState<keyof typeof PAGES>("files");
  const [busy, setBusy] = useState(false);
  const sounds = assets.filter((a) => a.category === "audio" && a.origin === "import" && (a.contentId === content.id || a.contentId === null));
  /** Un son commun ou intégré est d'abord copié dans la vidéo. */
  const obtain = async (work: () => Promise<Asset>, then: (asset: Asset) => void) => {
    setBusy(true);
    try {
      const made = await work();
      await client.invalidateQueries({ queryKey: recordsKey("asset") });
      stop();
      then(made);
    } catch (e) {
      toast({ text: String(e), tone: "error" });
      setBusy(false);
    }
  };
  const use = (asset: Asset) => {
    const track = guessTrack(asset.title, cues);
    const place = (made: Asset) => (track === "music" ? onMusic(made) : onAdd(made, track));
    if (asset.contentId) return place(asset);
    void obtain(() => gateway.copyAsset(content.id, asset.id), place);
  };
  const compose = (genre: Genre) =>
    obtain(() => gateway.composeMusic(content.id, { genre, bpm: GENRES[genre].bpm, seconds: Math.min(600, Math.max(5, Math.ceil(total / 1000) || 30)), energy: 2, seed: Math.floor(Math.random() * 2 ** 31) }), onMusic);
  return (
    <Dialog title="Ajouter un son" onClose={onClose}>
      <div className="form">
        <Tabs label="Sons" value={page} options={PAGES} onChange={setPage} />
        {page === "files" && (
          <>
            <Button variant="primary" icon={FileAudio} onClick={() => input.current?.click()}>Depuis ce téléphone</Button>
            <input ref={input} type="file" hidden accept="audio/*,.m4a,.mp3,.wav,.ogg,.opus,.aac" onChange={(e) => e.target.files?.length && onFiles(e.target.files)} />
            {sounds.length === 0 && <p className="muted">Aucun son sur ton PC pour cette vidéo.</p>}
            <ul className="sounds">
              {sounds.map((a) => (
                <li key={a.id}>
                  <IconButton label={playing === a.id ? "Arrêter" : `Écouter ${a.title}`} icon={playing === a.id ? Pause : Play} onClick={() => toggle(a.id, urls.file(a.hash), () => toast({ text: "Ce son ne se lit pas", tone: "error" }))} />
                  <span className="grow ellipsis">{a.title}</span>
                  <span className="muted">{clock(a.durationMs)}</span>
                  <IconButton label={`Ajouter ${a.title}`} icon={Plus} disabled={busy} onClick={() => use(a)} />
                </li>
              ))}
            </ul>
          </>
        )}
        {page === "music" && (
          <>
            <p className="muted">{busy ? "Ton PC compose la musique." : "Ton PC compose une musique originale, à la durée de la vidéo. Touche encore un style pour en changer."}</p>
            <div className="genres">
              {(Object.entries(GENRES) as [Genre, (typeof GENRES)[Genre]][]).map(([genre, { name, hint }]) => (
                <button key={genre} type="button" className="genre" disabled={busy} onClick={() => void compose(genre)}>
                  <MusicNotes size={18} aria-hidden />
                  <span><strong>{name}</strong><span className="muted block">{hint}</span></span>
                </button>
              ))}
            </div>
          </>
        )}
        {page === "effects" && <EffectsShelf urls={urls} onUse={(reference) => !busy && void obtain(() => fetchInto(content.id, reference), (asset) => onAdd(asset, "sfx", 0.5))} />}
      </div>
    </Dialog>
  );
}
