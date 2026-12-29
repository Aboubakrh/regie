import { useEffect, useRef, useState, useSyncExternalStore, type RefObject } from "react";

/** Horloge du montage. Les lecteurs vidéo et audio la suivent, jamais l'inverse. */
export class Playback {
  time = 0;
  playing = false;
  total = 0;
  /** Fait entendre la voix sans son traitement, pour comparer. */
  original = false;
  /** Faux pendant qu'une vidéo se charge : l'horloge l'attend. */
  isReady: () => boolean = () => true;
  /** Réveille la sortie son : le navigateur l’exige pendant un clic. */
  wake: () => void = () => {};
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
    this.seek(this.time);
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
    this.wake();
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

/** Lecteurs rendus muets parce que le navigateur refusait leur son. */
const hushed = new WeakSet<HTMLMediaElement>();

/** Garde un lecteur calé sur l'horloge du montage. */
export function useFollow(
  ref: RefObject<HTMLMediaElement | null>,
  playback: Playback,
  target: (time: number) => number | null,
  playing: boolean,
  speed = 1,
  /** Faux pour une image. */
  enabled = true,
  /** À l’arrêt, attend que le curseur se pose. Pour un son : on ne l’entend pas pendant qu’on parcourt la vidéo. */
  settles = false,
) {
  const wanted = useRef(target);
  useEffect(() => {
    wanted.current = target;
  });
  useEffect(() => {
    const media = ref.current;
    if (!media || !enabled) return;
    media.playbackRate = speed;
    if (hushed.delete(media)) media.muted = false;
    let jumped = -Infinity;
    let asked = -1;
    const follow = () => {
      const at = wanted.current(playback.time);
      if (media.playbackRate !== speed) media.playbackRate = speed;
      if (at === null || media.readyState === 0) {
        if (!media.paused) media.pause();
        return;
      }
      const seconds = Math.min(at / 1000, Math.max(0, (media.duration || 0) - 0.04));
      const drift = Math.abs(media.currentTime - seconds);
      // En lecture, un petit écart est inaudible ; un saut, lui, s'entend.
      // Recaler coûte cher : un PC en retard n'y arriverait jamais s'il recommençait sans cesse.
      const nearby = drift < 1.5 * Math.max(1, speed) || Math.abs(asked - seconds) < 0.5;
      const patient = playing && nearby && performance.now() - jumped < 2000;
      // En pause, le lecteur s'arrête sur l'image la plus proche : la redemander tournerait sans fin.
      const settled = !playing && Math.abs(asked - seconds) < 0.001;
      if (drift > (playing ? 0.25 * Math.max(1, speed) : 0.02) && !media.seeking && !patient && !settled) {
        jumped = performance.now();
        asked = seconds;
        media.currentTime = seconds;
      }
      const finished = at / 1000 >= (media.duration || 0) - 0.04;
      if (playing && media.paused && !finished) {
        media.play().catch((e: DOMException) => {
          // Un iPhone refuse un son qu'aucun toucher n'a lancé : l'image, elle, peut continuer.
          if (e.name !== "NotAllowedError" || media.muted) return;
          hushed.add(media);
          media.muted = true;
          media.play().catch(() => {});
        });
      }
      if ((!playing || finished) && !media.paused) media.pause();
    };
    follow();
    let timer = 0;
    const later = () => {
      window.clearTimeout(timer);
      timer = window.setTimeout(follow, 180);
    };
    const stop = playback.subscribe(settles && !playing ? later : follow);
    media.addEventListener("loadedmetadata", follow);
    media.addEventListener("seeked", follow);
    return () => {
      stop();
      window.clearTimeout(timer);
      media.removeEventListener("loadedmetadata", follow);
      media.removeEventListener("seeked", follow);
    };
  }, [ref, playback, playing, speed, enabled, settles]);
}
