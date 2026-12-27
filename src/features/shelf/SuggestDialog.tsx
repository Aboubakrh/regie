import { useState } from "react";
import { Pause, Play } from "@phosphor-icons/react";
import { useEffects, type MediaUrls } from "../../data/hooks";
import type { Suggestion } from "../../domain/suggestions";
import type { SoundEffect } from "../../domain/types";
import { Button, IconButton, Select, Tabs } from "../../ui/controls";
import { Dialog } from "../../ui/Dialog";
import { LoadError, SkeletonRows, useToast } from "../../ui/feedback";
import { useListen } from "./listen";

const FORCE = { "0.3": "Discrets", "0.5": "Normaux", "0.8": "Présents" };
export interface Picked {
  suggestion: Suggestion;
  effect: SoundEffect;
  volume: number;
}

interface Props {
  suggestions: Suggestion[];
  urls: MediaUrls;
  onPlace: (picked: Picked[]) => Promise<void>;
  onShow: (ms: number) => void;
  onClose: () => void;
}

export function SuggestDialog({ suggestions, urls, onPlace, onShow, onClose }: Props) {
  const { data, isError, error, refetch } = useEffects();
  const [refused, setRefused] = useState<ReadonlySet<string>>(new Set());
  const [choices, setChoices] = useState<Record<string, string>>({});
  const [force, setForce] = useState<keyof typeof FORCE>("0.5");
  const [busy, setBusy] = useState(false);
  const { playing, toggle, stop } = useListen();
  const toast = useToast();
  const kept = suggestions.filter((s) => !refused.has(s.id));
  const place = async () => {
    setBusy(true);
    stop();
    await onPlace(kept.flatMap((suggestion) => {
      const effect = data?.find((e) => e.id === (choices[suggestion.id] ?? suggestion.options[0]));
      return effect ? [{ suggestion, effect, volume: Math.round(Number(force) * suggestion.volume * 100) / 100 }] : [];
    }));
    onClose();
  };
  const nameOf = (id: string) => data?.find((e) => e.id === id)?.name ?? id;
  return (
    <Dialog title="Sons proposés" onClose={onClose} wide>
      <div className="form">
        <p className="muted">Décoche ce que tu ne veux pas. Chaque son est calé pour que son moment le plus fort tombe sur l’action.</p>
        {isError && <LoadError error={error} retry={() => void refetch()} />}
        {!data && !isError && <SkeletonRows count={5} />}
        {data && (
          <ul className="suggestions">
            {suggestions.map((s) => {
              const chosen = choices[s.id] ?? s.options[0];
              const on = !refused.has(s.id);
              return (
                <li key={s.id} className={on ? "" : "off"}>
                  <label className="check">
                    <input type="checkbox" checked={on} onChange={() => setRefused(new Set(on ? [...refused, s.id] : [...refused].filter((r) => r !== s.id)))} />
                    <span className="ellipsis" title={s.reason}>{s.reason}</span>
                  </label>
                  <button type="button" className="link" title="Montrer ce moment" onClick={() => onShow(s.atMs)}>{(s.atMs / 1000).toFixed(1).replace(".", ",")} s</button>
                  <IconButton label={`${playing === s.id ? "Arrêter" : "Écouter"} ${nameOf(chosen)}`} icon={playing === s.id ? Pause : Play} onClick={() => toggle(s.id, urls.effect(chosen), () => toast({ text: "Ce son ne se lit pas", tone: "error" }))} />
                  <Select label={`Son pour ${s.reason}`} hideLabel value={chosen} options={Object.fromEntries(s.options.map((o) => [o, nameOf(o)]))} onChange={(id) => {
                    stop();
                    setChoices({ ...choices, [s.id]: id });
                  }} />
                </li>
              );
            })}
          </ul>
        )}
        <Tabs label="Force des sons" value={force} options={FORCE} onChange={setForce} />
        <div className="form-actions">
          <Button onClick={onClose}>Annuler</Button>
          <Button variant="primary" disabled={busy || !data || kept.length === 0} onClick={() => void place()}>{kept.length > 1 ? `Placer ces ${kept.length} sons` : "Placer ce son"}</Button>
        </div>
      </div>
    </Dialog>
  );
}
