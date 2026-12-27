import { useState, type ReactNode } from "react";
import { Eye, Pause, Play, SpeakerHigh, type Icon } from "@phosphor-icons/react";
import { Dialog } from "../../ui/Dialog";
import { dragData } from "../atelier/Timeline";

interface RowProps {
  /** Repris au dépôt : « bruit/pop », « biblio/… », « ligne/… ». */
  reference: string;
  title: string;
  details: string;
  icon?: Icon;
  picture?: string;
  sound: boolean;
  playing?: boolean;
  /** Écoute le son, ou montre l'image en grand. */
  onTry?: () => void;
  children: ReactNode;
}

export function ShelfRow({ reference, title, details, icon: Glyph = SpeakerHigh, picture, sound, playing = false, onTry, children }: RowProps) {
  const Try = !sound ? Eye : playing ? Pause : Play;
  return (
    <li
      className={`file ${playing ? "heard" : ""}`}
      draggable
      onDragStart={(e) => {
        e.dataTransfer.setData("text/plain", dragData("asset", reference));
        e.dataTransfer.effectAllowed = "copyMove";
      }}
    >
      <button type="button" className={`thumb ${sound ? "round" : ""}`} disabled={!onTry} aria-label={`${!sound ? "Voir" : playing ? "Arrêter" : "Écouter"} ${title}`} onClick={onTry}>
        {picture ? <img src={picture} alt="" loading="lazy" draggable={false} /> : sound ? <Try size={16} weight="fill" aria-hidden /> : <Glyph size={20} aria-hidden />}
        {onTry && !sound && <span className="thumb-play"><Try size={16} aria-hidden /></span>}
      </button>
      <div className="file-text">
        <span className="ellipsis" title={title}>{title}</span>
        <small className="ellipsis" title={details}>{details}</small>
      </div>
      <span className="file-actions">{children}</span>
    </li>
  );
}

export function Preview({ title, video, url, children, onClose }: { title: string; video: boolean; url: string | undefined; children?: ReactNode; onClose: () => void }) {
  const [failed, setFailed] = useState(false);
  return (
    <Dialog title={title} onClose={onClose}>
      <div className="form">
        {failed || !url ? (
          <p className="form-error" role="alert">Impossible de l’afficher. Vérifie ta connexion, ou choisis-en un autre.</p>
        ) : video ? (
          <video className="shelf-preview" src={url} controls autoPlay onError={() => setFailed(true)} />
        ) : (
          <img className="shelf-preview" src={url} alt={title} onError={() => setFailed(true)} />
        )}
        {children}
      </div>
    </Dialog>
  );
}

/** « Été » se trouve aussi avec « ete ». */
export const plain = (text: string) => text.toLowerCase().normalize("NFD").replace(/[\u0300-\u036f]/g, "").replace(/’/g, "'");
/** Chaque mot cherché doit se trouver quelque part. */
export const matches = (search: string, ...texts: string[]) => {
  const all = plain(texts.join(" "));
  return plain(search).split(/\s+/).every((word) => all.includes(word));
};
