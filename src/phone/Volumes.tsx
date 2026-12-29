import { SpeakerHigh, SpeakerSlash } from "@phosphor-icons/react";
import { busLabel } from "../domain/labels";
import { laneOf, lanesOf } from "../domain/timeline";
import type { Content, Cue, Lane, Patch } from "../domain/types";
import { IconButton, VolumeField } from "../ui/controls";
import { Dialog } from "../ui/Dialog";

/** Le volume de chaque piste, puis de toute la vidéo. */
export function Volumes({ content, cues, onSave, onClose }: { content: Content; cues: Cue[]; onSave: (patch: Patch<"content">) => void; onClose: () => void }) {
  const lanes: Lane[] = [laneOf(content.lanes, "film", 0), ...lanesOf(content.lanes, cues)];
  const set = (lane: Lane, change: Partial<Lane>) =>
    onSave({ lanes: [...content.lanes.filter((l) => l.track !== lane.track || l.index !== lane.index), { ...lane, ...change }] });
  return (
    <Dialog title="Volumes" onClose={onClose}>
      <div className="form">
        {lanes.map((lane) => {
          const name = `${busLabel[lane.track]}${lane.index > 0 ? ` ${lane.index + 1}` : ""}`;
          return (
            <div className="with-action" key={name}>
              <VolumeField label={name} value={lane.volume} onSave={(volume) => set(lane, { volume })} />
              <IconButton label={lane.muted ? `Remettre le son de ${name}` : `Couper le son de ${name}`} icon={lane.muted ? SpeakerSlash : SpeakerHigh} aria-pressed={lane.muted} onClick={() => set(lane, { muted: !lane.muted })} />
            </div>
          );
        })}
        <VolumeField label="Toute la vidéo" value={content.masterVolume} onSave={(masterVolume) => onSave({ masterVolume })} />
      </div>
    </Dialog>
  );
}
