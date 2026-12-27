import { useEffect, useRef, useState } from "react";
import { ArrowsClockwise, MusicNotes, Plus } from "@phosphor-icons/react";
import { useQueryClient } from "@tanstack/react-query";
import { gateway } from "../../data/gateway";
import type { MediaUrls } from "../../data/hooks";
import type { Asset, Genre } from "../../domain/types";
import { Button, RangeField, SecondsField, Tabs } from "../../ui/controls";
import { Dialog } from "../../ui/Dialog";
import { useToast } from "../../ui/feedback";

const GENRES: Record<Genre, { name: string; hint: string; bpm: number }> = {
  techno: { name: "Techno", hint: "Droite, hypnotique", bpm: 130 },
  house: { name: "House", hint: "Dansante, accords", bpm: 122 },
  afro: { name: "Afro", hint: "Percussions, balancement", bpm: 114 },
  trap: { name: "Trap", hint: "Basse lourde, cloches", bpm: 140 },
  lofi: { name: "Lo-fi", hint: "Calme, piano électrique", bpm: 78 },
  ambient: { name: "Ambiance", hint: "Nappes, sans batterie", bpm: 70 },
};
const ENERGY = { "1": "Discrète", "2": "Équilibrée", "3": "Intense" };

interface Props {
  contentId: string;
  /** Durée du montage, proposée pour la musique. */
  total: number;
  urls: MediaUrls;
  onUse: (asset: Asset) => void;
  onClose: () => void;
}

/** Un essai qui n'est pas placé dans le montage est supprimé, avec possibilité de le garder. */
export function MusicDialog({ contentId, total, urls, onUse, onClose }: Props) {
  const client = useQueryClient();
  const toast = useToast();
  const [genre, setGenre] = useState<Genre>("techno");
  const [bpm, setBpm] = useState(GENRES.techno.bpm);
  const [energy, setEnergy] = useState<keyof typeof ENERGY>("2");
  const [length, setLength] = useState(Math.min(600_000, Math.max(5_000, Math.ceil(total / 1000) * 1000 || 30_000)));
  const [draft, setDraft] = useState<Asset | null>(null);
  const [state, setState] = useState<"idle" | "busy" | { error: string }>("idle");
  const unused = useRef<Asset | null>(null);
  const drop = useRef(() => {
    const former = unused.current;
    unused.current = null;
    if (former) void gateway.remove("asset", former.id).then(() => client.invalidateQueries({ queryKey: ["records", "asset"] }));
  }).current;
  const open = useRef(true);
  useEffect(() => {
    open.current = true;
    return () => {
      open.current = false;
      const forgotten = unused.current;
      drop();
      if (forgotten)
        toast({
          text: "Musique non gardée",
          action: { label: "La garder", run: () => void gateway.restore("asset", forgotten.id).then(() => client.invalidateQueries({ queryKey: ["records", "asset"] })) },
        });
    };
  }, [drop, toast, client]);

  const compose = async () => {
    setState("busy");
    drop();
    setDraft(null);
    try {
      const seed = Math.floor(Math.random() * 2 ** 31);
      const made = await gateway.composeMusic(contentId, { genre, bpm, seconds: Math.round(length / 1000), energy: Number(energy), seed });
      unused.current = made;
      if (!open.current) return drop();
      setDraft(made);
      setState("idle");
    } catch (e) {
      setState({ error: String(e) });
    }
  };
  const url = draft && urls.file(draft.hash);
  return (
    <Dialog title="Créer une musique" onClose={onClose}>
      <div className="form">
        <div className="genres" role="radiogroup" aria-label="Style">
          {(Object.entries(GENRES) as [Genre, (typeof GENRES)[Genre]][]).map(([id, { name, hint, bpm: usual }]) => (
            <label className="target" key={id}>
              <input
                type="radio"
                name="genre"
                className="sr-only"
                checked={genre === id}
                onChange={() => {
                  setGenre(id);
                  setBpm(usual);
                }}
              />
              <span><strong>{name}</strong><span className="muted block">{hint}</span></span>
            </label>
          ))}
        </div>
        <Tabs label="Énergie" value={energy} options={ENERGY} onChange={setEnergy} />
        <div className="form-pair">
          <RangeField label="Tempo" value={bpm} min={50} max={180} step={1} format={(v) => `${v} BPM`} onSave={setBpm} />
          <SecondsField label="Durée (s)" value={length} min={5_000} max={600_000} onSave={(ms) => setLength(Math.round(ms / 1000) * 1000)} />
        </div>
        {url && <audio className="take-player" src={url} controls autoPlay />}
        {typeof state === "object" && <p className="form-error" role="alert">{state.error}</p>}
        <p className="muted">Musique originale, composée sur ton PC : tu peux l’utiliser dans tes vidéos sans licence.</p>
        <div className="form-actions">
          <Button variant={draft ? "plain" : "primary"} icon={draft ? ArrowsClockwise : MusicNotes} disabled={state === "busy"} onClick={() => void compose()}>
            {state === "busy" ? "Composition en cours" : draft ? "Autre version" : "Composer"}
          </Button>
          {draft && (
            <Button
              variant="primary"
              icon={Plus}
              onClick={() => {
                unused.current = null;
                onUse(draft);
                onClose();
              }}
            >
              Placer sous la vidéo
            </Button>
          )}
        </div>
      </div>
    </Dialog>
  );
}
