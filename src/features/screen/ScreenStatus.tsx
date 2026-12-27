import { useEffect, useRef, useState } from "react";
import { Stop } from "@phosphor-icons/react";
import { gateway } from "../../data/gateway";
import { useScreen } from "../../data/hooks";
import { clock } from "../../domain/timeline";
import { Button } from "../../ui/controls";
import { useToast } from "../../ui/feedback";

/** Visible partout tant que l'écran est filmé. */
export function ScreenStatus() {
  const state = useScreen();
  const toast = useToast();
  const recording = state.step === "recording";
  const elapsed = useElapsed(recording, state.elapsedMs);
  const running = useRef(false);
  useEffect(() => {
    if (state.step !== "idle") {
      running.current = true;
    } else if (running.current) {
      running.current = false;
      if (state.error) toast({ text: `Enregistrement arrêté : ${state.error}`, tone: "error" });
      else if (state.title) toast({ text: `${state.title} est dans ton montage` });
    }
  }, [state, toast]);
  if (state.step === "idle") return null;
  return (
    <div className="screen-status" role="status">
      <span>{recording ? <>Écran filmé <strong>{clock(elapsed)}</strong></> : state.step === "choosing" ? "Choisis quoi filmer" : "Rangement de la vidéo"}</span>
      {recording && <Button variant="primary" icon={Stop} onClick={() => void gateway.finishScreen()}>Arrêter</Button>}
      {state.step !== "saving" && <Button onClick={() => void gateway.discardScreen()}>Abandonner</Button>}
    </div>
  );
}

function useElapsed(running: boolean, from: number): number {
  const [now, setNow] = useState(from);
  useEffect(() => {
    setNow(from);
    if (!running) return;
    const since = performance.now() - from;
    const timer = window.setInterval(() => setNow(performance.now() - since), 500);
    return () => window.clearInterval(timer);
  }, [running, from]);
  return now;
}
