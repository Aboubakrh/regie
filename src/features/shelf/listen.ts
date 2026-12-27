/** Écoute d'un son avant de le choisir. Un seul à la fois dans toute l'application. */
import { useEffect, useSyncExternalStore } from "react";

let audio: HTMLAudioElement | null = null;
let now: string | null = null;
const listeners = new Set<() => void>();
const set = (key: string | null) => {
  now = key;
  listeners.forEach((run) => run());
};

function stop() {
  audio?.pause();
  if (now !== null) set(null);
}

function toggle(key: string, url: string | undefined, onError: () => void) {
  const again = now === key;
  stop();
  if (again || !url) return;
  if (!audio) {
    audio = new Audio();
    audio.onended = () => set(null);
  }
  audio.src = url;
  set(key);
  audio.play().catch(() => {
    // Une autre écoute a pris la place : ce n'est pas une panne.
    if (now !== key) return;
    set(null);
    onError();
  });
}

const subscribe = (run: () => void) => {
  listeners.add(run);
  return () => void listeners.delete(run);
};

export function useListen() {
  const playing = useSyncExternalStore(subscribe, () => now);
  useEffect(() => stop, []);
  return { playing, toggle, stop };
}
