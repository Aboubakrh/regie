import { useRef } from "react";
import { Images, Square } from "@phosphor-icons/react";
import type { MediaUrls } from "../data/hooks";
import { isPicture } from "../domain/timeline";
import type { Asset } from "../domain/types";
import { Button } from "../ui/controls";
import { Dialog } from "../ui/Dialog";

interface Props {
  title: string;
  contentId: string;
  assets: Asset[];
  urls: MediaUrls;
  /** Un seul fichier à la fois. */
  single?: boolean;
  onFiles: (files: FileList | null) => void;
  onPick: (asset: Asset) => void;
  onEmpty?: () => void;
  onClose: () => void;
}

/** Choisit l'image d'un plan : dans le téléphone, ou parmi les fichiers déjà sur le PC. */
export function AddPlan({ title, contentId, assets, urls, single, onFiles, onPick, onEmpty, onClose }: Props) {
  const input = useRef<HTMLInputElement>(null);
  const here = assets.filter((a) => a.contentId === contentId && a.origin === "import" && isPicture(a)).sort((a, b) => b.id.localeCompare(a.id));
  return (
    <Dialog title={title} onClose={onClose}>
      <div className="form">
        <div className="buttons">
          <Button variant="primary" icon={Images} onClick={() => input.current?.click()}>Depuis ce téléphone</Button>
          {onEmpty && <Button icon={Square} onClick={onEmpty}>Plan vide</Button>}
        </div>
        <input ref={input} type="file" hidden accept="video/*,image/*" multiple={!single} onChange={(e) => e.target.files?.length && onFiles(e.target.files)} />
        {here.length > 0 && (
          <div>
            <h3 className="legend">Déjà sur ton PC</h3>
            <ul className="tiles">
              {here.map((a) => (
                <li key={a.id}>
                  <button type="button" aria-label={a.title} onClick={() => onPick(a)}>
                    {urls.poster(a.hash) ? <img src={urls.poster(a.hash)} alt="" loading="lazy" /> : <Images size={22} aria-hidden />}
                    <span className="ellipsis">{a.title}</span>
                  </button>
                </li>
              ))}
            </ul>
          </div>
        )}
      </div>
    </Dialog>
  );
}
