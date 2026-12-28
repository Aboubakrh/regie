import { BookmarksSimple, Globe, SpeakerHigh, type Icon } from "@phosphor-icons/react";
import { useState } from "react";
import { useMediaUrls } from "../../data/hooks";
import { Tabs } from "../../ui/controls";
import { useImport } from "../atelier/useImport";
import { EffectsShelf } from "./EffectsShelf";
import { MyShelf } from "./MyShelf";
import { OnlineShelf } from "./OnlineShelf";

const PLACES = { mine: "Ma bibliothèque", effects: "Bruitages de Régie", online: "En ligne" };

const PLACE_ICONS: Record<keyof typeof PLACES, Icon> = { mine: BookmarksSimple, effects: SpeakerHigh, online: Globe };

/** Tout ce qui sert dans plusieurs vidéos. */
export function ShelfView() {
  const [place, setPlace] = useState<keyof typeof PLACES>("mine");
  const urls = useMediaUrls();
  const { over, uploads, dropZone } = useImport(null, urls);
  return (
    <>
      <header className="view-head">
        <h1>Bibliothèque</h1>
        <div className="end"><Tabs label="Partie de la bibliothèque" value={place} options={PLACES} icons={PLACE_ICONS} onChange={setPlace} /></div>
      </header>
      <div className={`view-body shelf ${over ? "dropping" : ""}`} {...dropZone}>
        {uploads.length > 0 && <p className="muted" role="status">Copie de {uploads[0].name}</p>}
        {place === "mine" && <MyShelf urls={urls} />}
        {place === "effects" && <EffectsShelf urls={urls} />}
        {place === "online" && <OnlineShelf urls={urls} />}
      </div>
    </>
  );
}
