import { useLayoutEffect, useRef, type CSSProperties } from "react";
import type { MediaUrls } from "../data/hooks";
import type { Clip } from "../domain/clips";
import { coverTitle, isFilled, TRACKS, type Placed } from "../domain/timeline";
import type { Playback } from "../features/atelier/playback";

interface Props {
  placed: Placed[];
  clips: Clip[];
  total: number;
  playback: Playback;
  urls: MediaUrls;
  /** Pixels par seconde. */
  scale: number;
  selected: string | null;
  onSelect: (clip: Clip | null) => void;
}

/** Le montage défile sous un curseur fixe : le doigt fait avancer la vidéo. */
export function Strip({ placed, clips, total, playback, urls, scale, selected, onSelect }: Props) {
  const box = useRef<HTMLDivElement>(null);
  /** Dernière place donnée par la lecture, à ne pas prendre pour un geste. */
  const given = useRef(0);
  const pixels = scale / 1000;
  useLayoutEffect(() => {
    const element = box.current;
    if (!element) return;
    const follow = () => {
      const left = playback.time * pixels;
      if (Math.abs(element.scrollLeft - left) < 1) return;
      element.scrollLeft = left;
      given.current = element.scrollLeft;
    };
    follow();
    return playback.subscribe(follow);
  }, [playback, pixels, total]);
  const scrolled = () => {
    const left = box.current!.scrollLeft;
    if (Math.abs(left - given.current) < 1.5) return;
    given.current = -9;
    playback.seek(left / pixels);
  };
  const rank = ({ place }: Clip) => (place === "plans" ? 0 : place.startsWith("cover:") ? -1 - Number(place.slice(6)) : 1 + TRACKS.findIndex((t) => place.startsWith(t)) * 100 + Number(place.split(":")[1]));
  const rows = [...new Map(clips.map((c) => [c.place, rank(c)]))].sort((a, b) => a[1] - b[1]).map(([place]) => place);
  const block = (clip: Clip) => {
    const plan = clip.type === "scene" ? placed.find((p) => p.scene.id === clip.id) : undefined;
    const poster = urls.poster(plan?.asset?.hash);
    const name = plan ? `Plan ${plan.number}` : clip.type === "layer" ? coverTitle(clip.record) : clip.record.title;
    const style: CSSProperties = { left: clip.start * pixels, width: Math.max(8, (clip.end - clip.start) * pixels - 1), backgroundImage: poster && `url(${poster})`, backgroundColor: plan && !plan.asset ? plan.scene.backdrop || undefined : undefined };
    return (
      <button key={clip.id} type="button" className={plan && !isFilled(plan) ? "waiting" : undefined} style={style} aria-pressed={clip.id === selected} aria-label={name} onClick={() => onSelect(clip.id === selected ? null : clip)}>
        <span>{plan ? plan.number : name}</span>
      </button>
    );
  };
  return (
    <div className="strip-box">
      <div className="reel" ref={box} onScroll={scrolled} onPointerDown={() => playback.playing && playback.pause()}>
        <div className="strip-rows" style={{ width: total * pixels }}>
          {rows.map((place) => (
            <div key={place} className={`strip-row ${place.split(":")[0]}`}>{clips.filter((c) => c.place === place).map(block)}</div>
          ))}
        </div>
      </div>
      <span className="strip-cursor" aria-hidden />
    </div>
  );
}
