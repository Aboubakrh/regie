import { useEffect, useRef, useState } from "react";
import { ArrowsClockwise, Check, Microphone, Pause, Stop, Trash } from "@phosphor-icons/react";
import { useQuery } from "@tanstack/react-query";
import { gateway } from "../../data/gateway";
import { useMediaUrls, useRecords, useRemove, useSave } from "../../data/hooks";
import { clock } from "../../domain/timeline";
import type { Asset, VoiceLevel } from "../../domain/types";
import { Button, Select } from "../../ui/controls";
import { setPreferences, usePreferences } from "../../ui/preferences";

type State = "ready" | "countdown" | "recording" | "paused" | "saving";
const SILENT: VoiceLevel = { level: 0, recordedMs: 0, recording: false, error: null };

const ignore = () => {};

interface Props {
  contentId: string;
  onRecording?: (recording: boolean) => void;
  onRedo?: () => void;
  /** Dictée : la prise part directement à la transcription. */
  onTake?: (take: Asset) => void;
}

/** Barre d'enregistrement. Le micro reste ouvert tant qu'elle est affichée. */
export function Recorder({ contentId, onRecording = ignore, onRedo = ignore, onTake }: Props) {
  const { data: inputs, error: missing } = useQuery({ queryKey: ["microphones"], queryFn: gateway.microphones, staleTime: 0 });
  const { microphone } = usePreferences();
  const input = inputs?.find((i) => i.id === microphone) ?? inputs?.[0];
  const [state, setState] = useState<State>("ready");
  const [count, setCount] = useState(3);
  const [level, setLevel] = useState(SILENT);
  const [take, setTake] = useState<Asset | null>(null);
  const [error, setError] = useState<string | null>(null);
  const clipped = useRef(0);
  const takes = useRemove("asset");
  const fail = (e: unknown) => {
    setError(String(e));
    setState("ready");
    onRecording(false);
  };

  useEffect(() => {
    const stop = gateway.onVoiceLevel((next) => {
      if (next.level > 0.98) clipped.current = Date.now();
      setLevel(next);
      if (next.error) setError(next.error);
    });
    return () => void stop.then((off) => off());
  }, []);
  const dictation = onTake !== undefined;
  const chosen = input?.id;
  useEffect(() => {
    if (!chosen) return;
    setError(null);
    gateway.openMicrophone(contentId, chosen, dictation).catch((e) => setError(String(e)));
    // Une prise en cours est gardée dans les fichiers.
    return () => void gateway.closeMicrophone().catch(() => {});
  }, [chosen, contentId, dictation]);

  const record = () =>
    gateway.recordVoice().then(() => {
      setState("recording");
      onRecording(true);
    }, fail);
  const recordNow = useRef(record);
  useEffect(() => {
    recordNow.current = record;
  });
  useEffect(() => {
    if (state !== "countdown") return;
    if (count === 0) return void recordNow.current();
    const timer = window.setTimeout(() => setCount(count - 1), 800);
    return () => window.clearTimeout(timer);
  }, [state, count]);

  const start = () => {
    setTake(null);
    setError(null);
    setCount(3);
    setState("countdown");
  };
  const pause = () => {
    void gateway.pauseVoice();
    setState("paused");
    onRecording(false);
  };
  const finish = () => {
    setState("saving");
    onRecording(false);
    gateway.finishVoice().then((saved) => {
      if (saved && onTake) return onTake(saved);
      setTake(saved);
      setState("ready");
      if (!saved) setError("La prise est trop courte");
    }, fail);
  };
  const discard = () => {
    void gateway.discardVoice();
    setState("ready");
    onRecording(false);
  };

  const running = state === "recording" || state === "paused";
  const loud = Date.now() - clipped.current < 1500;
  return (
    <section className="recorder" aria-label="Enregistrement de la voix">
      {take ? (
        <TakeReview take={take} contentId={contentId} onRedo={() => {
          takes.remove.mutate(take.id);
          onRedo();
          start();
        }} onNext={() => setTake(null)} />
      ) : (
        <>
          {inputs && inputs.length > 0 && !running && (
            <Select label="Micro" hideLabel value={chosen ?? ""} options={Object.fromEntries(inputs.map((i) => [i.id, i.name]))} onChange={(id) => setPreferences({ microphone: id })} />
          )}
          <Meter level={level.level} loud={loud} />
          <span className={`time ${state === "recording" ? "on-air" : ""}`}>{clock(level.recordedMs)}</span>
          {state === "countdown" && <strong className="countdown" role="status">{count || "Parle"}</strong>}
          {(state === "ready" || state === "saving") && (
            <Button variant="primary" icon={Microphone} disabled={!input || state === "saving"} onClick={start}>Commencer</Button>
          )}
          {state === "countdown" && <Button onClick={() => setState("ready")}>Annuler</Button>}
          {running && (
            <>
              {state === "recording" ? <Button icon={Pause} onClick={pause}>Pause</Button> : <Button icon={Microphone} onClick={() => void record()}>Reprendre</Button>}
              <Button variant="primary" icon={Stop} onClick={finish}>Terminer</Button>
              <Button variant="danger" icon={Trash} onClick={discard}>Jeter la prise</Button>
            </>
          )}
        </>
      )}
      <p className={error || missing || loud ? "recorder-note late" : "recorder-note muted"} role="status">
        {error ?? (missing ? String(missing) : inputs?.length === 0 ? "Aucun micro trouvé. Branche-en un, puis rouvre cette fenêtre." : loud ? "Trop fort : éloigne-toi un peu du micro." : level.level < 0.02 && !take ? "Parle un peu : la jauge doit bouger." : "")}
      </p>
    </section>
  );
}

/** Échelle en décibels, plus proche de l'oreille : de −50 à 0. */
function Meter({ level, loud }: { level: number; loud: boolean }) {
  const shown = Math.min(1, Math.max(0, 1 + (20 * Math.log10(Math.max(level, 1e-5))) / 50));
  return (
    <span className={`meter ${loud ? "loud" : ""}`} role="meter" aria-label="Niveau du micro" aria-valuemin={0} aria-valuemax={100} aria-valuenow={Math.round(shown * 100)}>
      <span style={{ transform: `scaleX(${shown})` }} />
    </span>
  );
}

function TakeReview({ take, contentId, onRedo, onNext }: { take: Asset; contentId: string; onRedo: () => void; onNext: () => void }) {
  const urls = useMediaUrls();
  const { data: cues } = useRecords("cue");
  const save = useSave("cue");
  const voices = cues?.filter((c) => c.contentId === contentId && c.track === "voice") ?? [];
  const used = voices.some((c) => c.assetId === take.id);
  const place = () => save.mutate({ id: voices[0]?.id ?? null, patch: { title: take.title, contentId, assetId: take.id, track: "voice", inMs: 0, durationMs: take.durationMs } });
  return (
    <>
      <strong className="nowrap">{take.title.replace(/\.wav$/, "")}</strong>
      <audio className="take-player" src={urls.file(take.hash)} controls />
      <Button icon={ArrowsClockwise} onClick={onRedo}>Refaire</Button>
      <Button worded icon={Microphone} onClick={onNext}>Garder et continuer</Button>
      {used ? (
        <span className="used"><Check size={17} aria-hidden /> C’est la voix du montage</span>
      ) : voices.length <= 1 ? (
        <Button variant="primary" onClick={place}>Utiliser dans le montage</Button>
      ) : (
        <span className="muted">Place-la depuis les fichiers du montage.</span>
      )}
    </>
  );
}
