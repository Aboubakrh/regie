/** La vidéo lue comme un texte. Retirer une phrase retire son passage de toutes les pistes. */
import { memo, useEffect, useMemo, useRef, useState, type KeyboardEvent } from "react";
import { Ear, Play, Scissors } from "@phosphor-icons/react";
import { gateway } from "../../data/gateway";
import { useJobs, useSpeech } from "../../data/hooks";
import type { Clip } from "../../domain/clips";
import { paragraphs, rangeOf, saidIn, spokenClips, spotFlaws, type Flaw, type Range, type Said, type Spotted } from "../../domain/passages";
import { clock } from "../../domain/timeline";
import type { Asset, Content } from "../../domain/types";
import { Button, Progress } from "../../ui/controls";
import { useToast } from "../../ui/feedback";
import { LanguageSelect, useSpokenLanguage } from "../speech/LanguageSelect";
import { ModelNotice } from "../speech/ModelNotice";
import type { Playback } from "./playback";

interface Props {
  content: Content;
  clips: Clip[];
  assets: Asset[];
  playback: Playback;
  onRemove: (ranges: Range[]) => Promise<void>;
}

const FLAWS: Record<Flaw, [string, string]> = { hesitation: ["hésitation", "hésitations"], repeat: ["répétition", "répétitions"], silence: ["silence", "silences"] };
const seconds = (ms: number) => `${(ms / 1000).toFixed(1).replace(".", ",")} s`;

export function SpeechPanel({ content, clips, assets, playback, onRemove }: Props) {
  const spoken = spokenClips(clips, assets, content.lanes);
  const words = saidIn(spoken);
  // Les blocs changent d'identité à chaque rendu : on ne relit que si un mot a bougé.
  const key = words.map((w) => `${w.start}:${w.end}:${w.text}:${w.clip.id}`).join("|");
  const text = useMemo(() => ({ words, parts: paragraphs(words), flaws: spotFlaws(words) }), [key]);
  const unread = [...new Map(spoken.filter((s) => s.asset.words.length === 0).map((s) => [s.asset.id, s.asset])).values()];
  const { data: speech } = useSpeech();
  const job = useJobs().find((j) => j.kind === "transcribe");
  const language = useSpokenLanguage();
  const toast = useToast();
  const stopped = useRef(false);
  const [busy, setBusy] = useState(false);
  const removing = useRef(false);
  const [kind, setKind] = useState<Flaw | null>(null);
  const [chosen, setChosen] = useState<[number, number] | null>(null);
  const page = useRef<HTMLDivElement>(null);
  useEffect(() => setChosen(null), [key]);

  const listen = async (files: Asset[]) => {
    setBusy(true);
    stopped.current = false;
    for (const asset of files) {
      if (stopped.current) break;
      await gateway.readWords(content.id, asset.id, language).catch((e) => {
        // Un fichier sans parole n'empêche pas de lire les autres.
        toast({ text: files.length > 1 ? `${asset.title} : ${e}` : String(e), tone: "error" });
      });
    }
    setBusy(false);
  };
  const remove = async (ranges: Range[]) => {
    // Un second clic viserait des moments qui viennent de bouger.
    if (removing.current) return;
    removing.current = true;
    setBusy(true);
    await onRemove(ranges);
    removing.current = false;
    setBusy(false);
  };

  // Le mot entendu s'éclaire sans redessiner tout le texte.
  useEffect(() => {
    let lit = -1;
    const show = () => {
      const at = text.words.findIndex((w) => playback.time < w.end);
      const now = at >= 0 && playback.time >= text.words[at].start - 20 ? at : -1;
      if (now === lit) return;
      const find = (i: number) => page.current?.querySelector<HTMLElement>(`[data-word="${i}"]`);
      find(lit)?.classList.remove("now");
      const element = find(now);
      element?.classList.add("now");
      if (playback.playing) element?.scrollIntoView({ block: "nearest" });
      lit = now;
    };
    show();
    const stop = playback.subscribe(show);
    return () => {
      stop();
      page.current?.querySelector(".said.now")?.classList.remove("now");
    };
  }, [text, playback]);

  useEffect(() => {
    const read = () => {
      const selection = window.getSelection();
      if (!selection || selection.rangeCount === 0 || !page.current?.contains(selection.anchorNode)) return;
      if (selection.isCollapsed) return setChosen(null);
      const range = selection.getRangeAt(0);
      const hit = [...page.current.querySelectorAll<HTMLElement>("[data-word]")].filter((w) => {
        // `intersectsNode` compte aussi le mot dont on touche seulement le bord.
        const inside = document.createRange();
        inside.selectNodeContents(w);
        return range.compareBoundaryPoints(Range.END_TO_START, inside) < 0 && range.compareBoundaryPoints(Range.START_TO_END, inside) > 0;
      });
      setChosen(hit.length > 0 ? [Number(hit[0].dataset.word), Number(hit.at(-1)!.dataset.word)] : null);
    };
    document.addEventListener("selectionchange", read);
    return () => document.removeEventListener("selectionchange", read);
  }, []);

  const removeChosen = () => {
    if (!chosen || busy || !text.words[chosen[1]]) return;
    window.getSelection()?.removeAllRanges();
    setChosen(null);
    void remove([rangeOf(text.words, ...chosen)]);
  };
  const play = ({ from, to }: Range) => {
    playback.pause();
    playback.seek(from);
    playback.playUntil(to);
  };
  const onKeyDown = (e: KeyboardEvent) => {
    if (e.key !== "Delete" && e.key !== "Backspace") return;
    e.preventDefault();
    e.stopPropagation();
    removeChosen();
  };

  if (speech && !speech.installed) return <section className="speech"><div className="speech-start"><ModelNotice /></div></section>;
  const listening = job && (
    <div className="line">
      <Progress value={job.progress} label="Écoute de la vidéo" />
      <Button onClick={() => {
        stopped.current = true;
        void gateway.cancelTranscription();
      }}>Arrêter</Button>
    </div>
  );
  if (text.words.length === 0) {
    return (
      <section className="speech">
        <div className="speech-start">
          <h2>Monte ta vidéo en lisant</h2>
          {spoken.length === 0 ? (
            <p className="muted">Personne ne parle encore dans ce montage. Ajoute un plan filmé avec son, ou pose ta voix sur la piste Voix.</p>
          ) : (
            <>
              <p className="muted">Régie écoute la vidéo et l’écrit mot à mot, hésitations comprises. Sélectionne ensuite une phrase et supprime-la : son passage part de la vidéo, et la suite se recolle.</p>
              {listening ?? <><LanguageSelect /><Button variant="primary" icon={Ear} disabled={busy || !speech} onClick={() => void listen(unread.length > 0 ? unread : spoken.map((s) => s.asset))}>Écouter la vidéo</Button></>}
            </>
          )}
        </div>
      </section>
    );
  }
  const counts = (Object.keys(FLAWS) as Flaw[]).map((k) => [k, text.flaws.filter((f) => f.kind === k).length] as const).filter(([, n]) => n > 0);
  return (
    <section className="speech" aria-label="Paroles">
      <header>
        <div className="line">
          <Button variant={chosen ? "primary" : "plain"} icon={Scissors} disabled={!chosen || busy} title="Suppr" onClick={removeChosen}>Retirer ce passage</Button>
          <Button icon={Play} disabled={!chosen} onClick={() => chosen && play(rangeOf(text.words, ...chosen))}>Écouter</Button>
        </div>
        {unread.length > 0 && !job && <div className="line"><span className="muted">{unread.length > 1 ? `${unread.length} fichiers pas encore écoutés` : `${unread[0].title} pas encore écouté`}</span><Button icon={Ear} disabled={busy} onClick={() => void listen(unread)}>Écouter</Button></div>}
        {listening}
        {counts.length > 0 && (
          <div className="chips-line line" role="group" aria-label="À nettoyer">
            {counts.map(([k, n]) => <button type="button" key={k} className="chip" aria-pressed={kind === k} onClick={() => setKind(kind === k ? null : k)}>{n} {FLAWS[k][n > 1 ? 1 : 0]}</button>)}
          </div>
        )}
        {kind && counts.some(([k]) => k === kind) && <Cleaning key={`${kind} ${key.length}`} kind={kind} words={text.words} flaws={text.flaws.filter((f) => f.kind === kind)} busy={busy} onPlay={play} onRemove={(ranges) => void remove(ranges)} />}
      </header>
      <div ref={page} className="speech-text" tabIndex={0} role="document" aria-label="Texte de la vidéo" onKeyDown={onKeyDown}>
        <Written {...text} onSeek={(ms) => playback.seek(ms)} onPause={(flaw) => void remove([flaw])} />
      </div>
    </section>
  );
}

interface WrittenProps {
  words: Said[];
  parts: Range[];
  flaws: Spotted[];
  onSeek: (ms: number) => void;
  onPause: (flaw: Spotted) => void;
}

const Written = memo(function Written({ words, parts, flaws, onSeek, onPause }: WrittenProps) {
  const marks = new Map<number, Flaw>();
  for (const f of flaws) if (f.kind !== "silence") for (let i = f.first; i <= f.last; i++) if (marks.get(i) !== "hesitation") marks.set(i, f.kind);
  const pauses = new Map(flaws.filter((f) => f.kind === "silence").map((f) => [f.first, f]));
  return parts.map(({ from, to }) => (
    <p key={from}>
      <button type="button" className="link" title="Aller à ce moment" onClick={() => onSeek(words[from].start)}>{clock(words[from].start)}</button>
      <span>
        {words.slice(from, to + 1).map((word, k) => {
          const i = from + k;
          const pause = pauses.get(i);
          return (
            <span key={i}>
              {pause && <button type="button" className="pause" title="Retirer ce silence" onClick={() => onPause(pause)}>{seconds(pause.to - pause.from)}</button>}
              <span data-word={i} className={`said ${marks.get(i) ?? ""}`} onClick={() => window.getSelection()?.isCollapsed !== false && onSeek(word.start)}>{word.text}</span>{" "}
            </span>
          );
        })}
      </span>
    </p>
  ));
}, (a, b) => a.words === b.words);

interface CleaningProps {
  kind: Flaw;
  words: Said[];
  flaws: Spotted[];
  busy: boolean;
  onPlay: (range: Range) => void;
  onRemove: (ranges: Range[]) => void;
}

/** Ce que Régie a repéré. On garde la main sur chaque passage. */
function Cleaning({ kind, words, flaws, busy, onPlay, onRemove }: CleaningProps) {
  const [kept, setKept] = useState<ReadonlySet<number>>(new Set());
  const picked = flaws.filter((_, i) => !kept.has(i));
  const around = (f: Spotted) => {
    const say = (from: number, to: number) => words.slice(Math.max(0, from), Math.max(0, to)).map((w) => w.text).join(" ");
    return kind === "silence" ? `${say(f.first - 3, f.first)} … ${say(f.first, f.first + 3)}` : `${f.text} › ${say(f.last + 1, f.last + 4)}`;
  };
  return (
    <>
      <ol className="flaws">
        {flaws.map((f, i) => (
          <li key={f.from}>
            <label>
              <input type="checkbox" checked={!kept.has(i)} onChange={() => setKept(new Set(kept.has(i) ? [...kept].filter((k) => k !== i) : [...kept, i]))} />
              <span className="ellipsis" title={around(f)}>{around(f)}</span>
            </label>
            <button type="button" className="link" title="Écouter ce passage" onClick={() => onPlay({ from: Math.max(0, f.from - 600), to: f.to + 600 })}>{clock(f.from)}</button>
          </li>
        ))}
      </ol>
      <div className="line"><Button variant="primary" icon={Scissors} disabled={picked.length === 0 || busy} onClick={() => onRemove(picked)}>Retirer {picked.length > 1 ? `les ${picked.length} passages` : "ce passage"}</Button></div>
    </>
  );
}
