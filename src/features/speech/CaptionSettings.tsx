import { useState } from "react";
import { ClosedCaptioning, Stop, TextAlignLeft } from "@phosphor-icons/react";
import { gateway } from "../../data/gateway";
import { useJobs, useSpeech } from "../../data/hooks";
import { withText } from "../../domain/captions";
import { clock } from "../../domain/timeline";
import type { Asset, Content } from "../../domain/types";
import { Button, DraftArea, Progress } from "../../ui/controls";
import { useToast } from "../../ui/feedback";
import { usePatch } from "../usePatch";
import { CaptionLook } from "./CaptionLook";
import { LanguageSelect, useSpokenLanguage } from "./LanguageSelect";
import { ModelNotice } from "./ModelNotice";

interface Props {
  /** Toujours déplié, sur une page qui ne montre que cela et parle déjà du modèle. */
  open?: boolean;
  content: Content;
  asset: Asset;
  /** Place un moment du fichier sous le curseur du montage. */
  onSeek: (fileMs: number) => void;
}

export function CaptionSettings({ content, asset, onSeek, open = false }: Props) {
  const toast = useToast();
  const { data: speech } = useSpeech();
  const job = useJobs().find((j) => j.kind === "transcribe");
  const language = useSpokenLanguage();
  const patchAsset = usePatch("asset");
  const patchContent = usePatch("content");
  const [busy, setBusy] = useState(false);
  const { captions } = asset;
  const run = async (work: () => Promise<void>) => {
    setBusy(true);
    await work().catch((e) => toast({ text: String(e), tone: "error" }));
    setBusy(false);
  };
  const caption = () =>
    run(async () => {
      const count = await gateway.caption(content.id, asset.id, language);
      toast({ text: `${count} sous-titres créés`, action: { label: "Annuler", run: () => patchAsset(asset.id, { captions }) } });
    });
  const write = () =>
    run(async () => {
      const { former } = await gateway.dictate(content.id, asset.id, language);
      toast({ text: "Texte ajouté au script", action: { label: "Annuler", run: () => patchContent(content.id, { script: former }) } });
    });
  return (
    <details className="fine captions" open={open || captions.length > 0}>
      <summary>Texte et sous-titres</summary>
      {speech && !speech.installed ? (
        !open && <ModelNotice />
      ) : job ? (
        <div className="line">
          <Progress value={job.progress} label="Transcription" />
          <Button icon={Stop} onClick={() => void gateway.cancelTranscription()}>Arrêter</Button>
        </div>
      ) : (
        <>
          <LanguageSelect />
          <div className="buttons">
            <Button icon={ClosedCaptioning} disabled={busy || !speech} onClick={() => void caption()}>{captions.length > 0 ? "Refaire les sous-titres" : "Créer les sous-titres"}</Button>
            <Button icon={TextAlignLeft} disabled={busy || !speech} onClick={() => void write()}>Ajouter au script</Button>
          </div>
        </>
      )}
      {captions.length > 0 && <CaptionLook content={content} />}
      <ol className="caption-list">
        {captions.map((line, i) => (
          <li key={line.startMs}>
            <button type="button" className="link" title="Aller à ce moment" onClick={() => onSeek(line.startMs)}>{clock(line.startMs)}</button>
            <DraftArea label={`Sous-titre à ${clock(line.startMs)}`} hideLabel singleLine value={line.text} onSave={(text) => patchAsset(asset.id, { captions: withText(captions, i, text) })} />
          </li>
        ))}
      </ol>
    </details>
  );
}
