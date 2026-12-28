import { useState } from "react";
import { Export as ExportIcon, Eye, FolderOpen, Trash } from "@phosphor-icons/react";
import { gateway } from "../../data/gateway";
import { useRecords, useRemove, useSettings } from "../../data/hooks";
import { aspectLabel, qualityLabel } from "../../domain/labels";
import { clock, laneVolume, placeScenes, isFilled } from "../../domain/timeline";
import type { Aspect, Content, Export, Quality } from "../../domain/types";
import { Button, Input, Select, Tabs } from "../../ui/controls";
import { Dialog } from "../../ui/Dialog";
import { useToast } from "../../ui/feedback";
import { history } from "../history";

type Kind = "video" | "sound" | "draft";
const KINDS: Record<Kind, string> = { video: "Vidéo", sound: "Son seul", draft: "Brouillon" };
const HINTS: Record<Kind, string> = {
  video: "Fichier MP4 prêt à publier sur TikTok, Instagram, YouTube ou LinkedIn.",
  sound: "Tout le son du montage, en MP3.",
  draft: "Petite vidéo rapide pour vérifier, même s’il manque des plans.",
};
const SIDES = { "720": "720p", "1080": "1080p (conseillé)", "1440": "1440p", "2160": "4K" };
const RATES = { "24": "24", "25": "25", "30": "30", "60": "60" };
const CODECS = { h264: "H.264, lu partout", h265: "H.265, plus léger" };

/** Les choix restent les mêmes d'une vidéo à l'autre. */
const MEMORY = "regie.export";
type Choice = Pick<Export, "side" | "codec" | "folder"> & Partial<Pick<Export, "fps" | "quality">>;
const remembered = (): Choice => {
  try {
    return { side: 1080, codec: "h264", folder: null, ...JSON.parse(localStorage.getItem(MEMORY) ?? "{}") };
  } catch {
    return { side: 1080, codec: "h264", folder: null };
  }
};

const sizeOf = (aspect: Aspect, side: number) => {
  const long = Math.ceil((side * 16) / 9 / 2) * 2;
  return aspect === "square" ? `${side} × ${side}` : aspect === "portrait" ? `${side} × ${long}` : `${long} × ${side}`;
};

export function ExportDialog({ content, onClose, onShow }: { content: Content; onClose: () => void; /** Montre un plan dans le montage. */ onShow: (sceneId: string) => void }) {
  const toast = useToast();
  const { data: settings } = useSettings();
  const { data: scenes = [] } = useRecords("scene");
  const { data: assets = [] } = useRecords("asset");
  const { data: cues = [] } = useRecords("cue");
  const placed = placeScenes(content.id, scenes, assets);
  const empty = placed.filter((p) => !isFilled(p));
  const missing = empty.length;
  // Un plan qui a déjà un texte se garde : il attend son image.
  const blank = empty.filter((p) => !p.scene.narration.trim() && !p.scene.direction.trim());
  const captioned =
    cues.some((c) => c.contentId === content.id && c.track === "voice" && c.volume * laneVolume(content.lanes, c.track, c.lane) > 0 && assets.find((a) => a.id === c.assetId)?.captions.length) ||
    placed.some((p) => p.scene.volume > 0 && p.asset && p.asset.captions.length > 0);

  const [kind, setKind] = useState<Kind>(missing > 0 ? "draft" : "video");
  const [choice, setChoice] = useState(remembered);
  const [name, setName] = useState("");
  const [subtitles, setSubtitles] = useState(false);
  const [aspects, setAspects] = useState<Aspect[]>([content.aspect]);
  const [busy, setBusy] = useState(false);
  const fps = choice.fps ?? settings?.fps ?? 30;
  const quality = choice.quality ?? settings?.quality ?? "high";
  const set = (change: Partial<Choice>) => {
    const next = { ...choice, ...change };
    setChoice(next);
    localStorage.setItem(MEMORY, JSON.stringify(next));
  };
  const pickFolder = async () => {
    const folder = await gateway.chooseFolder();
    if (folder) set({ folder });
  };
  const start = async () => {
    setBusy(true);
    const draft = kind === "draft";
    try {
      await gateway.export(content.id, {
        side: draft ? 540 : choice.side,
        fps: draft ? 30 : fps,
        quality,
        codec: draft ? "h264" : choice.codec,
        audioOnly: kind === "sound",
        subtitles: !draft && subtitles && captioned,
        name: draft ? "" : name.trim(),
        folder: draft ? null : choice.folder,
        aspects: kind === "video" ? aspects : [],
        draft,
      });
      onClose();
    } catch (e) {
      toast({ text: String(e), tone: "error" });
      setBusy(false);
    }
  };
  const plans = useRemove("scene");
  /** Retire les plans vides, d'un seul geste qui s'annule. */
  const clean = () =>
    history.together(async () => {
      setBusy(true);
      for (const { scene } of blank) {
        await plans.remove.mutateAsync(scene.id);
        history.add({ undo: () => plans.restore.mutateAsync(scene.id), redo: () => plans.remove.mutateAsync(scene.id) });
      }
      if (blank.length === missing) setKind("video");
      toast({ text: blank.length === 1 ? "Plan vide retiré" : `${blank.length} plans vides retirés`, action: { label: "Annuler", run: () => void history.undo() } });
    }).catch((e) => toast({ text: String(e), tone: "error" })).finally(() => setBusy(false));
  const seconds = (ms: number) => (ms / 1000).toFixed(1).replace(".", ",");
  const blocked = kind === "video" && (missing > 0 || aspects.length === 0);
  return (
    <Dialog title="Exporter" onClose={onClose}>
      <form
        className="form"
        onSubmit={(e) => {
          e.preventDefault();
          void start();
        }}
      >
        <Tabs label="Fichier à produire" value={kind} options={KINDS} onChange={setKind} />
        <p className="muted">{HINTS[kind]}</p>
        {kind === "video" && (
          <>
            <div className="form-pair">
              <Select label="Taille" value={String(choice.side) as keyof typeof SIDES} options={SIDES} onChange={(side) => set({ side: Number(side) })} />
              <Select label="Images par seconde" value={String(fps) as keyof typeof RATES} options={RATES} onChange={(rate) => set({ fps: Number(rate) })} />
              <Select<Quality> label="Qualité" value={quality} options={qualityLabel} onChange={(value) => set({ quality: value })} />
              <Select label="Format" value={choice.codec} options={CODECS} onChange={(codec) => set({ codec })} />
            </div>
            <fieldset className="formats field">
              <legend>Formats, un fichier chacun</legend>
              {(Object.keys(aspectLabel) as Aspect[]).map((aspect) => (
                <label key={aspect} className="check">
                  <input type="checkbox" checked={aspects.includes(aspect)} onChange={(e) => setAspects((Object.keys(aspectLabel) as Aspect[]).filter((a) => (a === aspect ? e.target.checked : aspects.includes(a))))} />
                  <span>{aspectLabel[aspect]}</span> <span className="muted">{sizeOf(aspect, choice.side)}</span>
                </label>
              ))}
            </fieldset>
            {aspects.some((a) => a !== content.aspect) && <p className="muted">Regarde chaque format avant, avec les boutons sous l’image du montage. « Suivre le visage », dans les réglages d’un plan, garde la personne dans le cadre partout.</p>}
            <p className="muted">{aspects.length > 1 && "Les vidéos sortent l’une après l’autre."}{choice.side > 1080 && " L’export sera nettement plus long."}</p>
          </>
        )}
        {kind !== "draft" && (
          <>
            <Input label="Nom du fichier" value={name} placeholder={content.title} onChange={(e) => setName(e.target.value)} />
            <div className="field">
              <span className="legend">Dossier</span>
              <div className="attached">
                <span className="ellipsis" title={choice.folder ?? undefined}>{choice.folder ?? "Dossier de la vidéo, Montages"}</span>
                <span className="buttons">
                  {choice.folder && <button type="button" className="link" onClick={() => set({ folder: null })}>Par défaut</button>}
                  <Button icon={FolderOpen} onClick={() => void pickFolder()}>Changer</Button>
                </span>
              </div>
            </div>
            <label className="check">
              <input type="checkbox" checked={subtitles && captioned} disabled={!captioned} onChange={(e) => setSubtitles(e.target.checked)} />
              Ajouter les sous-titres dans un fichier SRT{!captioned && " (aucun sous-titre pour l’instant)"}
            </label>
          </>
        )}
        {missing > 0 && kind !== "sound" && (
          <div className="notice">
            <strong>{missing === 1 ? "Un plan n’a pas d’image" : `${missing} plans n’ont pas d’image`}</strong>
            <ul className="vacant-list">
              {empty.slice(0, 6).map((p) => (
                <li key={p.scene.id}>
                  <span>Plan {p.number}, à {clock(p.start)}, dure {seconds(p.scene.durationMs)} s</span>
                  <Button icon={Eye} onClick={() => onShow(p.scene.id)}>Montrer</Button>
                </li>
              ))}
            </ul>
            <span>{kind === "video" ? "L’export a besoin d’une image partout. Place un fichier sur ces plans, ou retire ceux qui ne servent pas." : "Dans un brouillon, un plan vide montre son texte."}</span>
            {blank.length > 0 && blank.length < placed.length && <Button icon={Trash} disabled={busy} onClick={() => void clean()}>{blank.length === 1 ? `Retirer le plan ${blank[0].number}, vide` : `Retirer les ${blank.length} plans vides`}</Button>}
          </div>
        )}
        <div className="form-actions">
          <Button onClick={onClose}>Annuler</Button>
          <Button variant="primary" type="submit" icon={ExportIcon} disabled={busy || blocked}>Exporter</Button>
        </div>
      </form>
    </Dialog>
  );
}
