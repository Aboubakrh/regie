import { useState } from "react";
import { ArrowSquareOut, BookmarkSimple, FilmStrip, ImageSquare, MagnifyingGlass, Plus, SpeakerHigh, Stack } from "@phosphor-icons/react";
import { useInfiniteQuery } from "@tanstack/react-query";
import { openUrl } from "@tauri-apps/plugin-opener";
import { gateway } from "../../data/gateway";
import { useSettings, type MediaUrls } from "../../data/hooks";
import { clock } from "../../domain/timeline";
import type { Found, Medium } from "../../domain/types";
import { Button, IconButton, Input, Select } from "../../ui/controls";
import { SkeletonRows, useToast } from "../../ui/feedback";
import { useListen } from "./listen";
import { Preview, ShelfRow } from "./ShelfRow";
import { useKeep } from "./useKeep";

const MEDIA: Record<Medium, string> = { sound: "Bruitages", music: "Musiques", image: "Images", video: "Vidéos" };
const HINTS: Record<Medium, string> = { sound: "Porte, pluie, foule", music: "Piano calme, techno", image: "Serveur, bureau", video: "Ville, clavier" };
const ICONS = { sound: SpeakerHigh, music: SpeakerHigh, image: ImageSquare, video: FilmStrip };

interface Search {
  medium: Medium;
  text: string;
  credited: boolean;
}
/** Retrouvée quand on revient : une recherche coûte une des dix du jour. */
let last: Search = { medium: "sound", text: "", credited: false };

interface Props {
  urls: MediaUrls;
  onUse?: (reference: string) => Promise<void>;
  onOverlay?: (reference: string) => Promise<void>;
}

export function OnlineShelf({ urls, onUse, onOverlay }: Props) {
  const [draft, setDraft] = useState(last);
  const [asked, setAsked] = useState(last);
  const [seen, setSeen] = useState<Found | null>(null);
  const [busy, setBusy] = useState<string | null>(null);
  const { data: settings } = useSettings();
  const { playing, toggle, stop } = useListen();
  const toast = useToast();
  const keep = useKeep();
  const { data, isFetching, isFetchingNextPage, error, refetch, fetchNextPage, hasNextPage } = useInfiniteQuery({
    queryKey: ["online", asked],
    queryFn: ({ pageParam }) => gateway.searchOnline({ ...asked, page: pageParam }),
    initialPageParam: 1,
    getNextPageParam: (page, pages) => (page.more ? pages.length + 1 : undefined),
    enabled: asked.text !== "",
  });
  const search = (next: Search) => {
    stop();
    setDraft(next);
    // Changer de genre sans avoir rien écrit ne cherche rien.
    if (next.text.trim().length < 2) return;
    last = { ...next, text: next.text.trim() };
    setAsked(last);
  };
  const found = data?.pages.flatMap((p) => p.found).filter((f, i, all) => all.findIndex((o) => o.id === f.id) === i) ?? [];
  const left = data?.pages.map((p) => p.left).filter((n) => n !== null).at(-1);
  const pixabay = (draft.medium === "image" || draft.medium === "video") && !!settings?.pixabayKey;
  /** Un fichier peut mettre quelques secondes à arriver. */
  const during = (id: string, work: Promise<unknown>) => {
    setBusy(id);
    void work.finally(() => setBusy((now) => (now === id ? null : now)));
  };
  return (
    <>
      <form className="shelf-tools" onSubmit={(e) => {
        e.preventDefault();
        search(draft);
      }}>
        <Input label="Chercher en ligne" hideLabel type="search" maxLength={100} placeholder={HINTS[draft.medium]} value={draft.text} onChange={(e) => setDraft({ ...draft, text: e.target.value })} />
        <Select label="Genre de fichier" hideLabel value={draft.medium} options={MEDIA} onChange={(medium) => search({ ...draft, medium })} />
        <Button type="submit" variant="primary" icon={MagnifyingGlass} disabled={draft.text.trim().length < 2 || isFetching}>Chercher</Button>
      </form>
      {draft.medium === "music" && <p className="muted">Ces musiques demandent de citer l’auteur. Régie garde la phrase à copier.</p>}
      {!pixabay && (draft.medium === "sound" || draft.medium === "image") && (
        <label className="check muted">
          <input type="checkbox" checked={draft.credited} onChange={(e) => setDraft({ ...draft, credited: e.target.checked })} />
          Aussi ceux où l’auteur doit être cité
        </label>
      )}
      {draft.medium === "video" && settings && !settings.pixabayKey && (
        <p className="notice">Les vidéos viennent de Pixabay. Colle ta clé gratuite dans Paramètres, partie Recherche en ligne.</p>
      )}
      {error && !isFetching && (
        <div className="notice">
          <span>{String(error)}</span>
          <Button onClick={() => void (data ? fetchNextPage() : refetch())}>Réessayer</Button>
        </div>
      )}
      {isFetching && !isFetchingNextPage && <SkeletonRows count={6} />}
      {data && found.length === 0 && !isFetching && <p className="muted">Rien trouvé. Essaie un mot plus simple, ou en anglais.</p>}
      <ul className="files">
        {found.map((f) => {
          const sound = f.medium === "sound" || f.medium === "music";
          const reference = `ligne/${f.id}`;
          const size = f.durationMs > 0 ? (f.durationMs < 1000 ? "moins d’1 s" : clock(f.durationMs)) : f.width > 0 && `${f.width} × ${f.height}`;
          return (
            <ShelfRow
              key={f.id}
              reference={reference}
              title={f.title}
              details={busy === f.id ? "Téléchargement en cours" : [size, f.license, f.author].filter(Boolean).join(", ")}
              icon={ICONS[f.medium]}
              picture={f.thumbnail ? urls.thumbnail(f.id) : undefined}
              sound={sound}
              playing={playing === f.id}
              onTry={sound ? () => toggle(f.id, urls.online(f.id), () => toast({ text: "Ce son n’est plus disponible", tone: "error" })) : () => setSeen(f)}
            >
              {onUse && <IconButton label="Placer dans le montage" icon={Plus} disabled={busy !== null} onClick={() => during(f.id, onUse(reference))} />}
              {onOverlay && !sound && <IconButton label="Poser par-dessus les plans" icon={Stack} disabled={busy !== null} onClick={() => during(f.id, onOverlay(reference))} />}
              <IconButton label="Garder dans ma bibliothèque" icon={BookmarkSimple} disabled={busy !== null} onClick={() => during(f.id, keep(reference, f.title))} />
              <IconButton label="Voir la page d’origine" icon={ArrowSquareOut} onClick={() => void openUrl(f.page).catch((e) => toast({ text: String(e), tone: "error" }))} />
            </ShelfRow>
          );
        })}
      </ul>
      {hasNextPage && <Button disabled={isFetching} onClick={() => void fetchNextPage()}>{isFetchingNextPage ? "Recherche en cours" : "Voir plus"}</Button>}
      <p className="muted">
        {pixabay ? "Images et vidéos fournies par Pixabay." : "Résultats fournis par Openverse, sans lien ni approbation."}
        {!pixabay && typeof left === "number" && ` Encore ${left} recherche${left > 1 ? "s" : ""} possible${left > 1 ? "s" : ""} aujourd’hui.`}
      </p>
      {seen && (
        <Preview title={seen.title} video={seen.medium === "video"} url={urls.online(seen.id)} onClose={() => setSeen(null)}>
          <p className="muted">{[seen.author, seen.license].filter(Boolean).join(", ")}{seen.credit && ". L’auteur doit être cité : Régie garde la phrase à copier."}</p>
        </Preview>
      )}
    </>
  );
}
