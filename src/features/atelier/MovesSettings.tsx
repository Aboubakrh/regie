import { ArrowUUpLeft, Path, Trash } from "@phosphor-icons/react";
import { NEAR, poseAt, withPoint } from "../../domain/picture";
import type { Layer, Patch } from "../../domain/types";
import { Button, Hint, IconButton } from "../../ui/controls";
import { usePlaybackValue, type Playback } from "./playback";

interface Props {
  layer: Layer;
  playback: Playback;
  onSave: (change: Patch<"layer">) => void;
}

/** Les points par lesquels passe l'élément : place, taille, angle et opacité. */
export function MovesSettings({ layer, playback, onSave }: Props) {
  const at = usePlaybackValue(playback, (p) => Math.min(layer.durationMs, Math.max(0, Math.round((p.time - layer.startMs) / 40) * 40)));
  const points = [...layer.moves].sort((a, b) => a.atMs - b.atMs);
  const current = points.find((p) => Math.abs(p.atMs - at) <= NEAR);
  const begin = () => {
    // Le premier point garde la place d'origine, le second attend d'être déplacé.
    const first = withPoint(layer, 0, {});
    onSave({ moves: at < NEAR ? first : withPoint({ ...layer, moves: first }, at, {}) });
  };
  return (
    <div className="field">
      <span className="legend">
        Mouvement libre
        <Hint>{points.length === 0
          ? "L’élément glisse d’un point à l’autre, en changeant de place, de taille, d’angle et d’opacité."
          : "Place le curseur de lecture, puis déplace, agrandis ou règle l’élément : le point se crée tout seul."}</Hint>
      </span>
      {points.length > 0 && (
        <ul className="points" aria-label="Points du mouvement">
          {points.map((p) => (
            <li key={p.atMs}>
              <button type="button" aria-pressed={p === current} title="Aller à ce point" onClick={() => playback.seek(layer.startMs + Math.min(p.atMs, layer.durationMs - 1))}>{(p.atMs / 1000).toFixed(1).replace(".", ",")} s</button>
            </li>
          ))}
          {current && <li><IconButton label="Retirer ce point" icon={Trash} onClick={() => onSave({ moves: points.filter((p) => p !== current) })} /></li>}
        </ul>
      )}
      <div className="buttons">
        <Button icon={Path} disabled={current !== undefined} onClick={() => (points.length === 0 ? begin() : onSave({ moves: withPoint(layer, at, {}) }))}>{points.length === 0 ? "Animer cet élément" : "Point ici"}</Button>
        {points.length > 0 && <Button icon={ArrowUUpLeft} title="Retire tous les points, l’élément reste où il est maintenant" onClick={() => onSave({ ...poseAt(layer, playback.time), ...(layer.card ? { w: layer.w, h: layer.h } : {}), moves: [] })}>Arrêter</Button>}
      </div>
    </div>
  );
}
