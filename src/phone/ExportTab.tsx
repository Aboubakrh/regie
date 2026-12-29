import { useState } from "react";
import { DownloadSimple, Eye, Export as ExportIcon, X } from "@phosphor-icons/react";
import { gateway } from "../data/gateway";
import { useJobs, useMediaUrls, useRecords } from "../data/hooks";
import { aspectLabel } from "../domain/labels";
import { fileSize, productionOf } from "../domain/timeline";
import type { Aspect, Content } from "../domain/types";
import { Button, Hint, IconButton, Progress } from "../ui/controls";
import { useToast } from "../ui/feedback";
import { downloadUrl } from "./link";

const ALL = Object.keys(aspectLabel) as Aspect[];

export function ExportTab({ content }: { content: Content }) {
  const { data: scenes = [] } = useRecords("scene");
  const { data: cues = [] } = useRecords("cue");
  const { data: assets = [] } = useRecords("asset");
  const urls = useMediaUrls();
  const toast = useToast();
  const [aspects, setAspects] = useState<Aspect[]>([content.aspect]);
  const [busy, setBusy] = useState(false);
  const [shown, setShown] = useState<string | null>(null);
  const job = useJobs().find((j) => j.kind === "render" && j.contentId === content.id);
  const { placed, missing } = productionOf(content, scenes, cues, assets);
  const made = assets.filter((a) => a.contentId === content.id && a.origin === "render").sort((a, b) => (b.updatedAt ?? "").localeCompare(a.updatedAt ?? "") || b.id.localeCompare(a.id));
  const start = async (draft: boolean) => {
    setBusy(true);
    try {
      // Le PC garde ses propres réglages de taille, de qualité et de dossier.
      await gateway.export(content.id, { side: 1080, fps: 30, quality: "high", codec: "h264", audioOnly: false, subtitles: false, name: "", folder: null, aspects: draft ? [] : aspects, draft });
    } catch (e) {
      toast({ text: String(e), tone: "error" });
    }
    setBusy(false);
  };
  return (
    <div className="phone-body form">
      {job ? (
        <div className="export-job">
          <strong>{job.label}</strong>
          <div className="line"><Progress value={job.progress} label="Export" /><span className="muted">{Math.floor((job.progress ?? 0) * 100)} %</span></div>
          <span>Ton PC s’en occupe : tu peux ranger ton téléphone.</span>
          <Button icon={X} onClick={() => void gateway.cancelRender(content.id)}>Arrêter</Button>
        </div>
      ) : (
        <>
          <fieldset className="formats field">
            <legend>Formats</legend>
            {ALL.map((aspect) => (
              <label key={aspect} className="check">
                <input type="checkbox" checked={aspects.includes(aspect)} onChange={(e) => setAspects(ALL.filter((a) => (a === aspect ? e.target.checked : aspects.includes(a))))} />
                {aspectLabel[aspect]}
              </label>
            ))}
          </fieldset>
          {placed.length === 0 ? (
            <p className="muted">Ajoute d’abord un plan dans Montage.</p>
          ) : (
            missing > 0 && <p className="notice">{missing === 1 ? "Un plan attend son image" : `${missing} plans attendent leur image`}. Le brouillon marche quand même.</p>
          )}
          <div className="buttons">
            <Button variant="primary" icon={ExportIcon} disabled={busy || placed.length === 0 || missing > 0 || aspects.length === 0} onClick={() => void start(false)}>Exporter</Button>
            <Button icon={Eye} disabled={busy || placed.length === 0} onClick={() => void start(true)}>Brouillon rapide</Button>
          </div>
        </>
      )}
      {made.length > 0 && (
        <section>
          <h2>Vidéos prêtes<Hint>« Télécharger » enregistre la vidéo dans ce téléphone, prête à publier. Si Chrome prévient que le fichier n’est pas sûr, choisis « Conserver » : il vient de ton PC. Sur iPhone, ouvre-la ensuite dans Fichiers, puis Partager et Enregistrer la vidéo.</Hint></h2>
          <ul className="renders">
            {made.map((a) => (
              <li key={a.id}>
                <div className="line">
                  <span className="grow">
                    <strong className="ellipsis">{a.title}</strong>
                    <span className="muted">{fileSize(a.size)}</span>
                  </span>
                  {a.category === "video" && urls.has(a.hash) && <IconButton label={shown === a.id ? "Fermer" : `Regarder ${a.title}`} icon={shown === a.id ? X : Eye} onClick={() => setShown(shown === a.id ? null : a.id)} />}
                  {urls.has(a.hash) && <a className="button primary" href={downloadUrl(a.id)} download={a.title}><DownloadSimple size={17} aria-hidden /> Télécharger</a>}
                </div>
                {shown === a.id && <video src={urls.file(a.hash)} poster={urls.poster(a.hash)} controls playsInline autoPlay />}
              </li>
            ))}
          </ul>
        </section>
      )}
    </div>
  );
}
