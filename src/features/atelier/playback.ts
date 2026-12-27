import { useEffect, useState, useSyncExternalStore } from "react";

/** Horloge du montage. Les lecteurs vidéo et audio la suivent, jamais l'inverse. */
export class Playback {
  time = 0;
  playing = false;
  total = 0;
  /** Fait entendre la voix sans son traitement, pour comparer. */
  original = false;
  /** Faux pendant qu'une vidéo se charge : l'horloge l'attend. */
  isReady: () => boolean = () => true;
  private listeners = new Set<() => void>();
  private frame = 0;
  private last = 0;
  /** Fin d'un court extrait. */
  private until = Infinity;

  subscribe = (run: () => void) => {
    this.listeners.add(run);
    return () => void this.listeners.delete(run);
  };

  private emit() {
    this.listeners.forEach((run) => run());
  }

  compare(original: boolean) {
    this.original = original;
    this.emit();
  }

  seek(time: number) {
    this.time = Math.min(this.total, Math.max(0, time));
    this.emit();
  }

  setTotal(total: number) {
    this.total = total;
    if (this.time > total) this.seek(total);
  }

  toggle() {
    if (this.playing) this.pause();
    else this.play();
  }

  /** Joue jusqu'à cet instant, pour montrer un passage. */
  playUntil(time: number) {
    this.play();
    this.until = time;
  }

  play() {
    if (this.playing || this.total === 0) return;
    if (this.time >= this.total - 30) this.time = 0;
    this.playing = true;
    this.last = performance.now();
    this.frame = requestAnimationFrame(this.tick);
    this.emit();
  }

  pause() {
    cancelAnimationFrame(this.frame);
    this.playing = false;
    this.until = Infinity;
    this.emit();
  }

  private tick = (now: number) => {
    const elapsed = now - this.last;
    this.last = now;
    if (this.isReady()) this.time += elapsed;
    if (this.time >= this.total) {
      this.time = this.total;
      return this.pause();
    }
    if (this.time >= this.until) return this.pause();
    this.emit();
    this.frame = requestAnimationFrame(this.tick);
  };
}

export function usePlayback(total: number): Playback {
  const [playback] = useState(() => new Playback());
  useEffect(() => playback.setTotal(total), [playback, total]);
  useEffect(() => () => playback.pause(), [playback]);
  return playback;
}

/** Ne redessine que si la valeur choisie change. */
export function usePlaybackValue<T extends string | number | boolean>(playback: Playback, select: (p: Playback) => T): T {
  return useSyncExternalStore(playback.subscribe, () => select(playback));
}
