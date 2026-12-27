import { useEffect, useLayoutEffect, useRef, useState, type RefObject } from "react";
import { useColorTable, type MediaUrls } from "../../data/hooks";
import { dosesOf, isPlain, windowAt, type Size } from "../../domain/picture";
import type { Asset, Fit, Framing, Key, Look } from "../../domain/types";
import type { Mixer } from "../audio/engine";
import { useFollow, type Playback } from "./playback";
import { Painter } from "./painter";

/** Reçoit l'image affichée juste après son dessin. */
export type Probe = (picture: CanvasImageSource) => void;

interface Props {
  asset: Asset;
  urls: MediaUrls;
  playback: Playback;
  look: Look;
  fit: Fit;
  framing?: Framing[];
  /** Calque : le vide autour de l'image et le fond retiré restent transparents. */
  key_?: Key;
  layered?: boolean;
  /** Temps depuis le début de l'élément. */
  since: (time: number) => number;
  /** Endroit du fichier, ou `null` hors du passage. */
  position: (time: number) => number | null;
  speed?: number;
  playing: boolean;
  /** L'horloge attend cette vidéo si elle n'est pas prête. */
  leads?: boolean;
  /** Voie de mixage et volume. 0 : muet. */
  sound?: { mixer: Mixer; bus: string; volume: number };
  probe?: Probe;
}

/** Une image ou une vidéo dans son cadre. Un simple élément web suffit sans effet ; sinon, un dessin WebGL. */
export function Picture({ asset, urls, playback, look, fit, framing = [], key_ = "none", layered = false, since, position, speed = 1, playing, leads = false, sound, probe }: Props) {
  const box = useRef<HTMLDivElement>(null);
  const media = useRef<HTMLVideoElement & HTMLImageElement>(null);
  const [failed, setFailed] = useState(false);
  const table = useColorTable(look.grade);
  const doses = dosesOf(look.effects);
  const drawn = !failed && (!isPlain(look.grade) || Object.values(doses).some((v) => v > 0) || key_ !== "none" || fit === "blur" || probe !== undefined);
  const canvas = useRef<HTMLCanvasElement>(null);
  const size = useBoxSize(box);
  const film = asset.category === "video";
  const url = film ? urls.film(asset.hash) : urls.file(asset.hash);

  useFollow(media, playback, position, playing, speed, film);
  useSound(media, film && asset.hasAudio ? sound : undefined, url);
  useEffect(() => {
    if (!leads || !film) return;
    playback.isReady = () => {
      const video = media.current;
      return !video || video.error !== null || video.ended || video.readyState >= 2;
    };
    return () => {
      playback.isReady = () => true;
    };
  }, [leads, film, playback]);

  const painter = useRef<Painter>(null);
  const repaint = useRef(() => {});
  // Avant le dessin plus bas : sinon une image à l’arrêt resterait vide.
  useLayoutEffect(() => {
    if (!drawn || !canvas.current) return;
    try {
      painter.current = new Painter(canvas.current);
    } catch (e) {
      // Sans carte graphique utilisable, l'image reste visible sans ses effets.
      console.warn(e);
      setFailed(true);
    }
    return () => {
      painter.current?.close();
      painter.current = null;
    };
  }, [drawn]);

  useEffect(() => {
    // Après une création ou un changement de taille, une vidéo en pause ne donne parfois son image qu'au deuxième essai.
    if (!drawn) return;
    const again = [50, 250, 800].map((delay) => window.setTimeout(() => repaint.current(), delay));
    return () => again.forEach(window.clearTimeout);
  }, [drawn, size.w, size.h]);

  useLayoutEffect(() => {
    const element = media.current;
    if (!element || size.w === 0) return;
    const natural = (): Size => ({ w: element.videoWidth || element.naturalWidth || asset.width, h: element.videoHeight || element.naturalHeight || asset.height });
    let retry = 0;
    const paint = () => {
      window.clearTimeout(retry);
      const source = natural();
      if (!source.w || !source.h) return;
      const at = since(playback.time);
      const view = windowAt(framing, fit, source, size, at);
      if (!painter.current) {
        // Le fichier entier est agrandi et décalé ; le cadre coupe ce qui dépasse.
        Object.assign(element.style, { width: `${100 / view.w}%`, height: `${100 / view.h}%`, left: `${(-100 * view.x) / view.w}%`, top: `${(-100 * view.y) / view.h}%` });
        return;
      }
      if (film ? element.readyState < 2 : !element.complete) return;
      try {
        const done = painter.current.draw(element, { view, around: layered ? "none" : fit === "blur" ? "blur" : "plain", doses, table: table ?? null, key: key_, time: Math.max(0, at) / 1000 });
        if (!done) {
          // En lecture, l'image suivante arrive toute seule.
          if (!playback.playing) retry = window.setTimeout(paint, 60);
          return;
        }
      } catch (e) {
        console.warn(e);
        return setFailed(true);
      }
      if (canvas.current) probe?.(canvas.current);
    };
    repaint.current = paint;
    paint();
    // Pendant la lecture, 30 dessins par seconde suffisent.
    let last = performance.now();
    const stop = playback.subscribe(() => {
      const now = performance.now();
      if (painter.current && playback.playing && now - last < 28) return;
      last = now;
      paint();
    });
    const events = ["load", "loadeddata", "seeked"];
    events.forEach((name) => element.addEventListener(name, paint));
    return () => {
      window.clearTimeout(retry);
      stop();
      events.forEach((name) => element.removeEventListener(name, paint));
    };
  });

  if (!url) return null;
  // La finesse de l'écran, sans dépasser ce que la version légère contient.
  const scale = Math.min(window.devicePixelRatio || 1, 720 / Math.max(1, Math.min(size.w, size.h)));
  const common = { ref: media, src: url, crossOrigin: "anonymous", className: drawn ? "drawn" : undefined } as const;
  return (
    <div ref={box} className={`picture ${layered ? "layered" : ""}`}>
      {film ? (
        <video {...common} poster={urls.poster(asset.hash)} preload="auto" playsInline muted={!asset.hasAudio || !sound} />
      ) : (
        <img {...common} alt="" draggable={false} />
      )}
      {drawn && <canvas ref={canvas} width={Math.max(2, Math.round(size.w * scale))} height={Math.max(2, Math.round(size.h * scale))} />}
    </div>
  );
}

export function useBoxSize(ref: RefObject<HTMLElement | null>): Size {
  const [size, setSize] = useState<Size>({ w: 0, h: 0 });
  useLayoutEffect(() => {
    const element = ref.current;
    if (!element) return;
    const watch = new ResizeObserver(([{ contentRect: r }]) => setSize({ w: r.width, h: r.height }));
    watch.observe(element);
    return () => watch.disconnect();
  }, [ref]);
  return size;
}

/** Fait passer le son d'un lecteur par sa voie de la table de mixage. */
function useSound(ref: RefObject<HTMLMediaElement | null>, sound: Props["sound"], url: string | undefined) {
  const { mixer, bus, volume = 0 } = sound ?? {};
  const wire = useRef<ReturnType<Mixer["connect"]>>(null);
  useEffect(() => {
    if (!ref.current || !mixer || !bus) return;
    wire.current = mixer.connect(ref.current, bus);
    return () => wire.current?.close();
  }, [ref, mixer, bus, url]);
  useEffect(() => wire.current?.gain(volume), [volume, mixer, bus, url]);
}
