import { useState } from "react";
import { ArrowsClockwise, FileAudio, Microphone } from "@phosphor-icons/react";
import { gateway } from "../../data/gateway";
import { useJobs, useSpeech } from "../../data/hooks";
import type { Dictation } from "../../domain/types";
import { Button, Progress } from "../../ui/controls";
import { Dialog } from "../../ui/Dialog";
import { usePatch } from "../usePatch";
import { Recorder } from "../reader/Recorder";
import { LanguageSelect, useSpokenLanguage } from "./LanguageSelect";
import { ModelNotice } from "./ModelNotice";

/** `take` : prise à réessayer si la transcription a échoué. */
type State = { step: "speak"; error?: string; take?: string } | { step: "writing" } | { step: "done"; written: Dictation };

/** Parler au lieu d'écrire : ce qui est dit s'ajoute à la fin du script. */
export function DictationDialog({ contentId, onClose }: { contentId: string; onClose: () => void }) {
  const { data: speech } = useSpeech();
  const job = useJobs().find((j) => j.kind === "transcribe" && j.contentId === contentId);
  const language = useSpokenLanguage();
  const patch = usePatch("content");
  const [recording, setRecording] = useState(false);
  const [state, setState] = useState<State>({ step: "speak" });
  const write = async (assetId: string) => {
    setState({ step: "writing" });
    try {
      setState({ step: "done", written: await gateway.dictate(contentId, assetId, language) });
    } catch (e) {
      setState({ step: "speak", error: String(e), take: assetId });
    }
  };
  const choose = async () => {
    const path = await gateway.chooseVoice();
    if (!path) return;
    setState({ step: "writing" });
    try {
      await write((await gateway.importVoice(contentId, path)).id);
    } catch (e) {
      setState({ step: "speak", error: String(e) });
    }
  };
  return (
    <Dialog title="Dicter le script" onClose={onClose}>
      <div className="form dictation">
        {speech && !speech.installed && <ModelNotice />}
        {speech?.installed && state.step === "speak" && (
          <>
            <p className="muted">Parle comme à quelqu’un. Régie écrit tout à la fin de la prise. Marque une pause quand tu changes de langue.</p>
            <LanguageSelect />
            <Recorder contentId={contentId} onRecording={setRecording} onTake={(take) => void write(take.id)} />
            {state.error && <p className="form-error" role="alert">{state.error}</p>}
            <div className="form-actions">
              {state.take && <Button icon={ArrowsClockwise} disabled={recording} onClick={() => void write(state.take!)}>Réessayer avec la même prise</Button>}
              <Button icon={FileAudio} disabled={recording} onClick={() => void choose()}>Choisir un vocal ou une vidéo</Button>
            </div>
          </>
        )}
        {state.step === "writing" && (
          <>
            <p role="status">Régie écoute et écrit. Tu peux fermer cette fenêtre : le texte arrivera dans le script.</p>
            <Progress value={job?.progress ?? null} label="Transcription" />
            <div className="form-actions"><Button onClick={() => void gateway.cancelTranscription()}>Arrêter</Button></div>
          </>
        )}
        {state.step === "done" && (
          <>
            <p className="muted">Ajouté à la fin du script. Relis-le : un nom ou un mot technique peut être mal écrit.</p>
            <div className="dictated">{state.written.text}</div>
            <div className="form-actions">
              <Button
                onClick={() => {
                  patch(contentId, { script: state.written.former });
                  setState({ step: "speak" });
                }}
              >
                Retirer du script
              </Button>
              <Button icon={Microphone} onClick={() => setState({ step: "speak" })}>Continuer à dicter</Button>
              <Button variant="primary" onClick={onClose}>Terminer</Button>
            </div>
          </>
        )}
      </div>
    </Dialog>
  );
}
