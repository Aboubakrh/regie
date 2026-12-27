import { useState } from "react";
import { BookmarkSimple, Plus } from "@phosphor-icons/react";
import { useEffects, type MediaUrls } from "../../data/hooks";
import { familyLabel } from "../../domain/labels";
import type { SoundEffect, SoundFamily } from "../../domain/types";
import { IconButton, Input, Select } from "../../ui/controls";
import { LoadError, SkeletonRows, useToast } from "../../ui/feedback";
import { useListen } from "./listen";
import { ShelfRow, matches } from "./ShelfRow";
import { useKeep } from "./useKeep";

const lasts = (ms: number) => `${(ms / 1000).toFixed(1).replace(".", ",")} s`;

/** Sonothèque intégrée. `onUse` manque hors de l'atelier. */
export function EffectsShelf({ urls, onUse }: { urls: MediaUrls; onUse?: (reference: string) => void }) {
  const { data, isError, error, refetch } = useEffects();
  const [search, setSearch] = useState("");
  const [family, setFamily] = useState<SoundFamily | "">("");
  const { playing, toggle } = useListen();
  const toast = useToast();
  const keep = useKeep();
  const found = data?.filter((e) => (!family || e.family === family) && matches(search, e.name, e.words, familyLabel[e.family])) ?? [];
  const families = (Object.keys(familyLabel) as SoundFamily[]).filter((f) => found.some((e) => e.family === f));
  const row = (e: SoundEffect) => (
    <ShelfRow
      key={e.id}
      reference={`bruit/${e.id}`}
      title={e.name}
      details={lasts(e.durationMs)}
      sound
      playing={playing === e.id}
      onTry={() => toggle(e.id, urls.effect(e.id), () => toast({ text: "Ce son ne se lit pas", tone: "error" }))}
    >
      {onUse && <IconButton label="Placer au curseur" icon={Plus} onClick={() => onUse(`bruit/${e.id}`)} />}
      <IconButton label="Garder dans ma bibliothèque" icon={BookmarkSimple} onClick={() => void keep(`bruit/${e.id}`, e.name)} />
    </ShelfRow>
  );
  return (
    <>
      <div className="shelf-tools">
        <Input label="Chercher un bruitage" hideLabel type="search" placeholder="Clavier, pop, porte" value={search} onChange={(e) => setSearch(e.target.value)} />
        <Select label="Genre de bruitage" hideLabel value={family} options={{ "": "Tous les genres", ...familyLabel } as Record<SoundFamily | "", string>} onChange={setFamily} />
      </div>
      {isError && <LoadError error={error} retry={() => void refetch()} />}
      {!data && !isError && <SkeletonRows count={6} />}
      {data && found.length === 0 && <p className="muted">Aucun bruitage de ce nom. Essaie « En ligne ».</p>}
      {families.map((f) => (
        <section className="shelf-group" key={f}>
          <h2>{familyLabel[f]}</h2>
          <ul className="files">{found.filter((e) => e.family === f).map(row)}</ul>
        </section>
      ))}
    </>
  );
}
