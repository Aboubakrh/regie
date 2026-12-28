import { useEffect, useLayoutEffect, useRef, useState } from "react";
import { BookOpen, CaretLeft, CaretRight, Microphone, Minus, Pause, Play, Plus, Scroll, SkipBack, X } from "@phosphor-icons/react";
import { useScriptStats, useSettings } from "../../data/hooks";
import type { Content } from "../../domain/types";
import { Button, IconButton, RangeField, Tabs } from "../../ui/controls";
import { setPreferences, usePreferences } from "../../ui/preferences";
import { Recorder } from "./Recorder";

const MODES = { book: "Livre", prompter: "Prompteur" };
type Mode = keyof typeof MODES;
const TEXT = { min: 15, max: 44, step: 2 };

/** Empêche un signe double de se retrouver seul en début de ligne. */
const unbreakable = (text: string) => text.replace(/ (?=[:;!?»])/g, "\u00a0");
const paragraphs = (content: Content) => content.script.split(/\n+/).map((p) => unbreakable(p.trim())).filter(Boolean);

interface Props {
  content: Content;
  /** Ouvre directement le micro. */
  recording: boolean;
  onClose: () => void;
}

/** Le script en plein écran, à feuilleter comme un livre ou à dire au micro. */
export function Reader({ content, recording, onClose }: Props) {
  const dialog = useRef<HTMLDialogElement>(null);
  const [mode, setMode] = useState<Mode>(recording ? "prompter" : "book");
  const [microphone, setMicrophone] = useState(recording);
  /** Refaire une prise ramène le texte au début. */
  const [take, setTake] = useState(0);
  const [rolling, setRolling] = useState(false);
  const { readerText: size } = usePreferences();
  const { duration, words } = useScriptStats()(content.script);
  useEffect(() => {
    const element = dialog.current;
    element?.showModal();
    element?.focus();
    return () => element?.close();
  }, []);
  const resize = (by: number) => setPreferences({ readerText: Math.min(TEXT.max, Math.max(TEXT.min, size + by)) });
  return (
    <dialog
      ref={dialog}
      className="reader"
      tabIndex={-1}
      aria-label={`Lecture : ${content.title}`}
      style={{ "--reader": `${size}px` } as React.CSSProperties}
      onCancel={(e) => {
        e.preventDefault();
        onClose();
      }}
    >
      <header>
        <h1>{content.title}</h1>
        <span className="muted nowrap">{words} mots, {duration}</span>
        <div className="end">
          <Tabs label="Présentation" value={mode} options={MODES} icons={{ book: BookOpen, prompter: Scroll }} onChange={setMode} />
          <IconButton label="Texte plus petit" icon={Minus} disabled={size <= TEXT.min} onClick={() => resize(-TEXT.step)} />
          <IconButton label="Texte plus grand" icon={Plus} disabled={size >= TEXT.max} onClick={() => resize(TEXT.step)} />
          {!microphone && <Button icon={Microphone} onClick={() => setMicrophone(true)}>Enregistrer ma voix</Button>}
          <IconButton label="Fermer la lecture" icon={X} onClick={onClose} />
        </div>
      </header>
      {mode === "book" ? <Book key={content.id} content={content} /> : <Prompter key={take} content={content} rolling={rolling} onRoll={setRolling} />}
      {microphone && <Recorder contentId={content.id} onRecording={setRolling} onRedo={() => setTake(take + 1)} />}
    </dialog>
  );
}

const GUTTER = 104;

/** Le navigateur répartit le texte en colonnes : chaque colonne est une page. */
function Book({ content }: { content: Content }) {
  const frame = useRef<HTMLDivElement>(null);
  const text = useRef<HTMLDivElement>(null);
  const [width, setWidth] = useState(0);
  const [pages, setPages] = useState(1);
  const [first, setFirst] = useState(0);
  const { readerText, font } = usePreferences();
  const across = width > 860 ? 2 : 1;
  const inside = Math.max(0, width - GUTTER);
  const column = (inside - GUTTER * (across - 1)) / across;

  useEffect(() => {
    const observer = new ResizeObserver(([entry]) => setWidth(entry.contentRect.width));
    observer.observe(frame.current!);
    return () => observer.disconnect();
  }, []);
  useLayoutEffect(() => {
    const measure = () => {
      if (text.current && column > 0) setPages(Math.max(1, Math.round((text.current.scrollWidth + GUTTER) / (column + GUTTER))));
    };
    measure();
    const observer = new ResizeObserver(measure);
    observer.observe(text.current!);
    return () => observer.disconnect();
  }, [column, readerText, font, content.script, content.hook]);

  const last = Math.floor((pages - 1) / across) * across;
  const page = Math.min(Math.floor(first / across) * across, last);
  const turn = (by: number) => setFirst(Math.min(last, Math.max(0, page + by * across)));
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if ((e.target as HTMLElement).closest("input, select, audio, [role=separator]")) return;
      const move = { ArrowRight: 1, PageDown: 1, ArrowLeft: -1, PageUp: -1, Home: -1e6, End: 1e6 }[e.key];
      if (!move) return;
      e.preventDefault();
      turn(move);
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  });

  const script = paragraphs(content);
  return (
    <div className="book-stand">
      <IconButton label="Page précédente" icon={CaretLeft} disabled={page === 0} onClick={() => turn(-1)} />
      <div className={`book ${across === 2 ? "open" : ""}`} ref={frame}>
        <div className="book-window">
          <div
            className="book-text"
            ref={text}
            style={{ columnWidth: Math.max(1, column), columnGap: GUTTER, transform: `translateX(${-(page / across) * (inside + GUTTER)}px)` }}
          >
            <h2>{unbreakable(content.title)}</h2>
            {content.hook && <p className="book-hook">{unbreakable(content.hook)}</p>}
            {script.length > 0 ? script.map((p, i) => <p key={i}>{p}</p>) : <p className="muted">Ce script est encore vide. Écris-le dans l’onglet Texte.</p>}
          </div>
        </div>
        <footer>
          {Array.from({ length: across }, (_, i) => <span key={i}>{page + i < pages && `${page + i + 1} / ${pages}`}</span>)}
        </footer>
      </div>
      <IconButton label="Page suivante" icon={CaretRight} disabled={page >= last} onClick={() => turn(1)} />
    </div>
  );
}

/** Le texte monte à la vitesse de parole choisie, la phrase à dire près du repère. */
function Prompter({ content, rolling, onRoll }: { content: Content; rolling: boolean; onRoll: (rolling: boolean) => void }) {
  const usual = useSettings().data?.wordsPerMinute ?? 150;
  const [speed, setSpeed] = useState<number | null>(null);
  const rate = speed ?? usual;
  const box = useRef<HTMLDivElement>(null);
  const text = useRef<HTMLDivElement>(null);
  const words = content.script.split(/\s+/).filter(Boolean).length;
  useEffect(() => {
    if (!rolling || words === 0) return;
    const scroller = box.current!;
    // Arrivé en bas, on repart du début.
    if (scroller.scrollTop >= scroller.scrollHeight - scroller.clientHeight - 2) scroller.scrollTop = 0;
    let position = scroller.scrollTop;
    let before = performance.now();
    let frame = requestAnimationFrame(function step(now) {
      // La personne peut reprendre la main avec la molette.
      if (Math.abs(scroller.scrollTop - position) > 2) position = scroller.scrollTop;
      position += ((now - before) / 60_000) * (rate / words) * text.current!.offsetHeight;
      before = now;
      scroller.scrollTop = position;
      if (position >= scroller.scrollHeight - scroller.clientHeight) return onRoll(false);
      frame = requestAnimationFrame(step);
    });
    return () => cancelAnimationFrame(frame);
  }, [rolling, rate, words, onRoll]);
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.key !== " " || (e.target as HTMLElement).closest("input, select, audio, button")) return;
      e.preventDefault();
      onRoll(!rolling);
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [rolling, onRoll]);
  return (
    <div className="prompter">
      <div className="prompter-scroll" ref={box}>
        <div className="prompter-text" ref={text}>
          {paragraphs(content).map((p, i) => <p key={i}>{p}</p>)}
          {words === 0 && <p>Ce script est encore vide.</p>}
        </div>
      </div>
      <div className="prompter-tools">
        <IconButton label="Revenir au début du texte" icon={SkipBack} onClick={() => box.current?.scrollTo({ top: 0 })} />
        <Button icon={rolling ? Pause : Play} disabled={words === 0} onClick={() => onRoll(!rolling)}>{rolling ? "Arrêter le défilement" : "Faire défiler"}</Button>
        <RangeField label="Vitesse" value={rate} min={80} max={260} step={5} format={(v) => `${v} mots/min`} onSave={setSpeed} />
      </div>
    </div>
  );
}
