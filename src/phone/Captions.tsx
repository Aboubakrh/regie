import { ClosedCaptioning } from "@phosphor-icons/react";
import type { Placed } from "../domain/timeline";
import type { Asset, Content, Cue } from "../domain/types";
import { CaptionSettings } from "../features/speech/CaptionSettings";
import { ModelNotice } from "../features/speech/ModelNotice";
import { Empty } from "../ui/feedback";

interface Props {
  content: Content;
  placed: Placed[];
  cues: Cue[];
  assets: Asset[];
  onSeek: (time: number) => void;
}

/** Les sous-titres de chaque son où quelqu'un parle, à corriger ligne par ligne. */
export function Captions({ content, placed, cues, assets, onSeek }: Props) {
  const spoken = new Map<string, { asset: Asset; at: (fileMs: number) => number }>();
  for (const c of cues) {
    const asset = assets.find((a) => a.id === c.assetId);
    if (c.track === "voice" && asset && !spoken.has(asset.id)) spoken.set(asset.id, { asset, at: (ms) => c.startMs + ms - c.inMs });
  }
  // Une vidéo coupée en plusieurs plans n'a qu'une liste : chaque ligne retrouve le sien.
  for (const { scene, asset } of placed) {
    if (!asset?.hasAudio || asset.category !== "video" || scene.volume === 0 || spoken.has(asset.id)) continue;
    const mine = placed.filter((p) => p.asset?.id === asset.id);
    const at = (ms: number) => {
      const p = mine.find((m) => ms >= m.scene.inMs && ms < m.scene.inMs + m.scene.durationMs * m.scene.speed) ?? mine[0];
      return p.start + Math.min(p.scene.durationMs - 1, Math.max(0, (ms - p.scene.inMs) / p.scene.speed));
    };
    spoken.set(asset.id, { asset, at });
  }
  return (
    <div className="phone-body caption-page">
      {spoken.size === 0 && <Empty icon={ClosedCaptioning} title="Rien à sous-titrer" text="Ajoute une voix, ou un plan où tu parles." />}
      {spoken.size > 0 && <ModelNotice />}
      {[...spoken.values()].map(({ asset, at }) => (
        <section key={asset.id}>
          <h2 className="ellipsis">{asset.title}</h2>
          <CaptionSettings open content={content} asset={asset} onSeek={(ms) => onSeek(at(ms))} />
        </section>
      ))}
    </div>
  );
}
