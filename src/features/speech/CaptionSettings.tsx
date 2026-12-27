import { useState } from "react";
import { ClosedCaptioning, TextAlignLeft } from "@phosphor-icons/react";
import { gateway } from "../../data/gateway";
import { useJobs, useSpeech } from "../../data/hooks";
import { withText } from "../../domain/captions";
import { captionPlaceLabel, captionStyleLabel } from "../../domain/labels";
import { clock } from "../../domain/timeline";
import type { Asset, Content } from "../../domain/types";
import { Button, DraftArea, Progress, Select } from "../../ui/controls";
import { useToast } from "../../ui/feedback";
import { usePatch } from "../usePatch";
import { LanguageSelect, useSpokenLanguage } from "./LanguageSelect";
import { ModelNotice } from "./ModelNotice";

interface Props {
  content: Content;
  asset: Asset;
  /** Place un moment du fichier sous le curseur du montage. */
  onSeek: (fileMs: number) => void;
}

export function CaptionSettings({ content, asset, onSeek }: Props) {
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
    <details className="fine captions" open={captions.length > 0}>
      <summary>Texte et sous-titres</summary>
      {speech && !speech.installed ? (
        <ModelNotice />
      ) : (
        <>
          {job ? (
            <div className="line">
              <Progress value={job.progress} label="Transcription" />
              <Button onClick={() => void gateway.cancelTranscription()}>Arrêter</Button>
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
        </>
      )}
    </details>
  );
}

function CaptionLook({ content }: { content: Content }) {
  const patch = usePatch("content");
  return (
    <div className="form-pair">
      <Select label="Sous-titres" value={content.captionStyle} options={captionStyleLabel} onChange={(captionStyle) => patch(content.id, { captionStyle })} />
      <Select label="Position" value={content.captionPlace} options={captionPlaceLabel} onChange={(captionPlace) => patch(content.id, { captionPlace })} />
    </div>
  );
}
