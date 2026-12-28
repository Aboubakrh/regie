import { useState } from "react";
import { CopySimple, Ear, Scissors } from "@phosphor-icons/react";
import { gateway } from "../../data/gateway";
import type { Cue, Patch, Treatment } from "../../domain/types";
import { RAW, VOICE_PRESETS, sameTreatment } from "../../domain/voice";
import { Button, RangeField } from "../../ui/controls";
import { useToast } from "../../ui/feedback";
import { usePlaybackValue, type Playback } from "./playback";

const AMOUNTS: { key: "noise" | "warmth" | "clarity" | "compression" | "sibilance" | "room"; label: string }[] = [
  { key: "noise", label: "Bruit de fond retiré" },
  { key: "warmth", label: "Chaleur" },
  { key: "clarity", label: "Clarté" },
  { key: "compression", label: "Régularité du volume" },
  { key: "sibilance", label: "Sifflantes adoucies" },
  { key: "room", label: "Écho de pièce" },
];
const percent = (value: number) => `${value} %`;
const semitones = (value: number) => (value === 0 ? "naturelle" : `${value > 0 ? "+" : "−"}${Math.abs(value)} demi-ton${Math.abs(value) > 1 ? "s" : ""}`);

interface Props {
  cue: Cue;
  voices: Cue[];
  playback: Playback;
  patch: (id: string, change: Patch<"cue">) => void;
}

export function VoiceSettings({ cue, voices, playback, patch }: Props) {
  const toast = useToast();
  const [cutting, setCutting] = useState(false);
  const original = usePlaybackValue(playback, (p) => p.original);
  const { treatment } = cue;
  const treat = (change: Partial<Treatment>) => patch(cue.id, { treatment: { ...treatment, ...change } });
  const others = voices.filter((v) => v.id !== cue.id && !sameTreatment(v.treatment, treatment));
  const cut = async () => {
    setCutting(true);
    const { assetId, title, inMs, durationMs } = cue;
    try {
      const saved = await gateway.cutSilences(cue.id);
      toast({
        text: `${(saved / 1000).toLocaleString("fr-FR", { maximumFractionDigits: 1 })} s de silence retirées`,
        action: { label: "Annuler", run: () => patch(cue.id, { assetId, title, inMs, durationMs }) },
      });
    } catch (e) {
      toast({ text: String(e), tone: "error" });
    }
    setCutting(false);
  };
  return (
    <>
      <fieldset className="presets">
        <legend className="legend">Traitement de la voix</legend>
        {VOICE_PRESETS.map((preset) => (
          <button key={preset.name} type="button" aria-pressed={sameTreatment(preset.treatment, treatment)} title={preset.hint} onClick={() => treat(preset.treatment)}>
            {preset.name}
          </button>
        ))}
      </fieldset>
      <details className="fine">
        <summary>Réglages fins</summary>
        {AMOUNTS.map(({ key, label }) => (
          <RangeField key={key} label={label} value={treatment[key]} min={0} max={100} step={5} format={percent} onSave={(value) => treat({ [key]: value })} />
        ))}
        <RangeField label="Hauteur" value={treatment.pitch} min={-6} max={6} step={1} format={semitones} onSave={(pitch) => treat({ pitch })} />
        <label className="check">
          <input type="checkbox" checked={treatment.leveled} onChange={(e) => treat({ leveled: e.target.checked })} />
          Volume adapté aux réseaux
        </label>
      </details>
      <div className="buttons">
        {!sameTreatment(treatment, RAW) && <Button icon={Ear} aria-pressed={original} title="Bascule entre ta voix d’origine et la voix traitée" onClick={() => playback.compare(!original)}>
          {original ? "Tu entends l’original" : "Écouter l’original"}
        </Button>}
        <Button icon={Scissors} disabled={cutting} onClick={() => void cut()}>{cutting ? "Coupe en cours" : "Retirer les silences"}</Button>
        {others.length > 0 && <Button icon={CopySimple} onClick={() => others.forEach((v) => patch(v.id, { treatment }))}>Appliquer à toutes les voix</Button>}
      </div>
    </>
  );
}
