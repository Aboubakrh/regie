import { useEffect, useState } from "react";
import { Record } from "@phosphor-icons/react";
import { gateway } from "../../data/gateway";
import type { Device, ScreenChoice } from "../../domain/types";
import { Button, Select } from "../../ui/controls";
import { Dialog } from "../../ui/Dialog";
import { Skeleton, useToast } from "../../ui/feedback";

interface Props {
  contentId: string;
  /** Plan choisi dans le montage. */
  target: { id: string; number: number; filled: boolean } | null;
  onClose: () => void;
}

const MIC = "regie.screen.mic";
const SILENT = "aucun";

/** Filme l'écran et range la vidéo sur un plan. */
export function ScreenDialog({ contentId, target, onClose }: Props) {
  const toast = useToast();
  const [choice, setChoice] = useState<ScreenChoice | null>(null);
  const [mics, setMics] = useState<Device[]>([]);
  const [source, setSource] = useState("");
  const [mic, setMic] = useState(() => localStorage.getItem(MIC) ?? SILENT);
  const [place, setPlace] = useState<"plan" | "new">(target && !target.filled ? "plan" : "new");
  const [hide, setHide] = useState(true);
  useEffect(() => {
    void gateway.screenChoice().then((found) => {
      setChoice(found);
      setSource(found.sources[0]?.id ?? "");
    });
    // Sans micro lisible, l'écran seul reste possible.
    void gateway.microphones().then(setMics, () => {});
  }, []);
  const heard = mics.some((m) => m.id === mic) ? mic : SILENT;
  const start = () => {
    localStorage.setItem(MIC, heard);
    gateway.startScreen(contentId, place === "plan" ? target!.id : null, source, heard === SILENT ? null : heard, hide).then(onClose, (e) => toast({ text: String(e), tone: "error" }));
  };
  const named = (all: Device[]) => Object.fromEntries(all.map(({ id, name }) => [id, name]));
  return (
    <Dialog title="Filmer l’écran" onClose={onClose}>
      {!choice ? (
        <div className="stack" role="status" aria-label="Chargement"><Skeleton height={34} /><Skeleton height={34} /></div>
      ) : (
        <div className="stack loose">
          {choice.askedBySystem ? (
            <p>Ton bureau va te demander quoi montrer : l’écran entier ou une seule fenêtre.</p>
          ) : choice.sources.length > 0 ? (
            <Select label="Écran" value={source} options={named(choice.sources)} onChange={setSource} />
          ) : (
            <p className="form-error">Aucun écran trouvé.</p>
          )}
          <Select label="Micro" value={heard} options={{ [SILENT]: "Sans micro", ...named(mics) }} onChange={setMic} />
          <Select
            label="Où ranger la vidéo"
            value={place}
            options={{ ...(target ? { plan: `Sur le plan ${target.number}${target.filled ? ", à la place de son fichier" : ""}` } : {}), new: "Sur un nouveau plan, à la fin" } as { [key in "plan" | "new"]: string }}
            onChange={setPlace}
          />
          <label className="check">
            <input type="checkbox" checked={hide} onChange={(e) => setHide(e.target.checked)} />
            Cacher Régie pendant l’enregistrement
          </label>
          <p className="muted">Pour TikTok, grossis ton éditeur (police 22 à 24) et garde une fenêtre étroite. Tu choisiras ensuite la partie à montrer.</p>
          <p className="muted">Pour arrêter : rouvre Régie, ou utilise son icône près de l’horloge{choice.askedBySystem ? ", ou le bouton de partage de ton bureau" : ""}.</p>
          <div className="buttons">
            <Button variant="primary" icon={Record} disabled={!choice.askedBySystem && !source} onClick={start}>Commencer</Button>
            <Button onClick={onClose}>Annuler</Button>
          </div>
        </div>
      )}
    </Dialog>
  );
}
