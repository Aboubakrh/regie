import { useEffect, useRef, useState } from "react";
import { ArrowsClockwise, CaretLeft, CaretRight, Check, DeviceMobile, Record, Stop, WifiHigh } from "@phosphor-icons/react";
import { gateway } from "../../data/gateway";
import { clock, type Placed } from "../../domain/timeline";
import type { FilmingState, PhoneLink } from "../../domain/types";
import { Button, IconButton, Progress } from "../../ui/controls";
import { Dialog } from "../../ui/Dialog";
import { useToast } from "../../ui/feedback";
import { PhoneScreen } from "./PhoneScreen";

interface Props {
  contentId: string;
  placed: Placed[];
  /** Plan ouvert en premier. */
  first: string;
  onClose: () => void;
}

const HELP: Record<Exclude<PhoneLink["state"], "ready">, { title: string; steps: string[] }> = {
  searching: { title: "Recherche du téléphone", steps: [] },
  absent: {
    title: "Branche ton téléphone",
    steps: [
      "Utilise un câble USB qui transmet les données.",
      "Une seule fois : dans Paramètres, À propos du téléphone, Informations sur le logiciel, touche 7 fois « Numéro de version ».",
      "Reviens dans Paramètres, ouvre « Options de développement » et active « Débogage USB ».",
      "Sous Windows, un Samsung non détecté a besoin du pilote « Samsung USB Driver ».",
    ],
  },
  away: {
    title: "Téléphone introuvable sur le Wi-Fi",
    steps: [
      "Allume l’écran du téléphone et mets-le sur le même Wi-Fi que ce PC.",
      "Si le téléphone a redémarré ou changé de réseau, branche le câble et clique à nouveau sur « Filmer sans câble ».",
    ],
  },
  unauthorized: { title: "Accepte ce PC sur le téléphone", steps: ["Déverrouille le téléphone, puis touche « Autoriser » dans le message sur le débogage. Coche aussi « Toujours autoriser »."] },
  forbidden: { title: "Linux bloque l’accès au téléphone", steps: ["Débranche puis rebranche le câble. Si rien ne change, ferme et rouvre ta session."] },
  notool: { title: "L’outil adb manque", steps: ["Réinstalle Régie avec son paquet complet : adb est installé avec."] },
};

/** Le téléphone filme, Régie range chaque prise sur le plan affiché. */
export function FilmDialog({ contentId, placed, first, onClose }: Props) {
  const toast = useToast();
  const [state, setState] = useState<FilmingState>({ phone: { state: "searching" }, copying: null, taken: null, error: null });
  const [sceneId, setSceneId] = useState(first);
  const [filming, setFilming] = useState(false);
  const [linking, setLinking] = useState(false);
  const opening = useRef(first);
  useEffect(() => {
    const stop = gateway.onFilmingChanged(setState);
    void gateway.openFilming(contentId, opening.current).then(gateway.filmingState).then((now) => now && setState(now));
    return () => {
      void stop.then((off) => off());
      void gateway.closeFilming();
    };
  }, [contentId]);
  const takenId = state.taken?.assetId;
  useEffect(() => {
    if (takenId) setFilming(false);
  }, [takenId]);

  const index = Math.max(0, placed.findIndex((p) => p.scene.id === sceneId));
  const current = placed[index];
  const phone = state.phone;
  const busy = filming || linking || state.copying !== null;
  const go = (step: number) => {
    const next = placed[index + step];
    if (!next) return;
    setSceneId(next.scene.id);
    void gateway.aimFilming(next.scene.id).catch((e) => toast({ text: String(e), tone: "error" }));
  };
  const attempt = (work: Promise<void>) => work.catch((e) => toast({ text: String(e), tone: "error" }));
  const shoot = () => {
    setFilming(!filming);
    void attempt(gateway.filmingShutter());
  };
  const change = (work: Promise<void>) => {
    setLinking(true);
    void attempt(work).finally(() => setLinking(false));
  };
  if (!current) return null;
  const done = state.taken?.sceneId === current.scene.id;
  return (
    <Dialog title="Filmer avec le téléphone" onClose={onClose} wide>
      <div className="film">
        <div className="film-phone">
          {phone.state === "ready" ? <PhoneScreen name={phone.wireless ? `${phone.name}, par Wi-Fi` : phone.name} /> : linking ? <Help link="searching" /> : <Help link={phone.state} />}
          {phone.state === "ready" && !phone.cableFree && (
            <>
              <Button icon={WifiHigh} disabled={busy} onClick={() => change(gateway.freeCable())}>{linking ? "Liaison en cours" : "Filmer sans câble"}</Button>
              <p className="muted">Passe par le Wi-Fi et libère le port USB, pour un micro par exemple.</p>
            </>
          )}
          {phone.state === "ready" && phone.cableFree && !phone.wireless && <p role="status">Le Wi-Fi est prêt : débranche le câble et mets ton micro.</p>}
          {(phone.state === "away" || (phone.state === "ready" && phone.wireless)) && (
            <button type="button" className="link muted" disabled={busy} onClick={() => change(gateway.forgetPhone())}>Couper la liaison Wi-Fi</button>
          )}
        </div>
        <div className="film-plan">
          <div className="line">
            <IconButton label="Plan précédent" icon={CaretLeft} disabled={busy || index === 0} onClick={() => go(-1)} />
            <h3>Plan {current.number} <span className="muted">sur {placed.length}</span></h3>
            <IconButton label="Plan suivant" icon={CaretRight} disabled={busy || index === placed.length - 1} onClick={() => go(1)} />
            <span className="muted end">{clock(current.scene.durationMs)}</span>
          </div>
          <p className="film-text">{current.scene.narration || "Ce plan n’a pas de texte."}</p>
          {current.scene.direction && <p className="muted">{current.scene.direction}</p>}
          <div className="film-state" role="status">
            {state.copying !== null ? (
              <div className="line"><span className="nowrap">Copie de la vidéo</span><Progress value={state.copying} label="Copie de la vidéo" /></div>
            ) : done ? (
              <p className="line"><Check size={18} aria-hidden /> {state.taken!.title} est sur ce plan.</p>
            ) : current.asset ? (
              <p className="muted">Ce plan a déjà un fichier. Une nouvelle prise le remplace, l’ancien reste dans les fichiers.</p>
            ) : null}
            {state.error && <p className="form-error" role="alert">{state.error}</p>}
          </div>
          <div className="buttons">
            <Button variant="primary" icon={filming ? Stop : Record} disabled={phone.state !== "ready" || linking || state.copying !== null} onClick={shoot}>
              {filming ? "Arrêter" : done || current.asset ? "Refaire ce plan" : "Filmer ce plan"}
            </Button>
            {done && index < placed.length - 1 && <Button icon={CaretRight} disabled={busy} onClick={() => go(1)}>Plan suivant</Button>}
            {phone.state === "ready" && <Button icon={ArrowsClockwise} disabled={busy} onClick={() => void attempt(gateway.filmingCamera())}>Rouvrir la caméra</Button>}
          </div>
          <p className="muted">Tu peux aussi filmer avec le bouton du téléphone : la vidéo arrive ici de la même façon.</p>
        </div>
      </div>
    </Dialog>
  );
}

function Help({ link }: { link: keyof typeof HELP }) {
  const { title, steps } = HELP[link];
  return (
    <div className="film-help">
      <DeviceMobile size={36} aria-hidden />
      <h3>{title}</h3>
      {steps.length > 0 && <ol>{steps.map((step) => <li key={step}>{step}</li>)}</ol>}
    </div>
  );
}
