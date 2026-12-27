import { DownloadSimple } from "@phosphor-icons/react";
import { gateway } from "../../data/gateway";
import { useJobs, useSpeech } from "../../data/hooks";
import { fileSize } from "../../domain/timeline";
import { Button, Progress } from "../../ui/controls";

/** Le modèle se télécharge une fois, puis tout marche sans Internet. */
export function ModelNotice() {
  const { data } = useSpeech();
  const job = useJobs().find((j) => j.kind === "model");
  if (!data || data.installed) return null;
  return (
    <div className="model-notice">
      <strong>Un modèle à télécharger, une seule fois</strong>
      <p>
        Il pèse {fileSize(data.size)}. Ensuite, la transcription marche sans Internet et ta voix ne quitte pas ce PC.
      </p>
      {job ? (
        <div className="line">
          <Progress value={job.progress} label="Téléchargement du modèle" />
          <span className="muted nowrap">{Math.floor((job.progress ?? 0) * 100)} %</span>
          <Button onClick={() => void gateway.cancelInstallSpeech()}>Suspendre</Button>
        </div>
      ) : (
        <Button variant="primary" icon={DownloadSimple} onClick={() => void gateway.installSpeech()}>Télécharger le modèle</Button>
      )}
    </div>
  );
}
