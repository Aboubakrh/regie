import { useEffect, useRef } from "react";
import { BoundingBox, CrosshairSimple, Eraser, Highlighter, Keyboard, Moon, Sun, Terminal, Trash, type Icon } from "@phosphor-icons/react";
import { addStep, fitCode, followText, SMALL_LETTERS, typing } from "../../domain/code";
import { codeActionLabel } from "../../domain/labels";
import type { Size } from "../../domain/picture";
import { linesOf } from "../../domain/svg";
import type { Card, Code, CodeAction, CodeStep, Layer, Patch } from "../../domain/types";
import { Button, DraftArea, Hint, IconButton, RangeField, SecondsField, Tabs } from "../../ui/controls";
import { usePlaybackValue, type Playback } from "./playback";

const ACTIONS: Record<CodeAction, { icon: Icon; hint: string }> = {
  write: { icon: Keyboard, hint: "Les lignes choisies se tapent à partir du curseur de lecture" },
  mark: { icon: Highlighter, hint: "Les lignes choisies ressortent, les autres pâlissent" },
  cut: { icon: Eraser, hint: "Les lignes choisies disparaissent" },
  result: { icon: Terminal, hint: "Un panneau montre ce que fait le code" },
};
const seconds = (ms: number) => `${(ms / 1000).toFixed(1).replace(".", ",")} s`;
const linesLabel = ({ from, to }: CodeStep) => (from === to ? `Ligne ${from}` : `Lignes ${from} à ${to}`);

interface Props {
  layer: Layer;
  card: Card;
  code: Code;
  frame: Size;
  playback: Playback;
  onDraft: (change: Patch<"layer"> | null) => void;
  onSave: (change: Patch<"layer">) => void;
}

/** Le code, puis ce qui lui arrive, étape par étape, calé sur la lecture. */
export function CodeSettings({ layer, card, code, frame, playback, onDraft, onSave }: Props) {
  const box = useRef<HTMLDivElement>(null);
  const area = () => box.current!.querySelector("textarea")!;
  const at = usePlaybackValue(playback, (p) => Math.round((p.time - layer.startMs) / 100) * 100);
  const inside = at >= 0 && at < layer.durationMs;
  useEffect(() => {
    // Le modèle attend d'être remplacé : coller suffit.
    if (!card.text.startsWith("function saluer(nom)")) return;
    area().focus();
    area().select();
  }, []);
  /** Tout changement de contenu redonne à l'éditeur la bonne taille. */
  const change = (text: string, next: Code) => {
    const { size, w, h } = fitCode(next, text, frame);
    onSave({ card: { ...card, text, code: next, size }, w, h });
  };
  const setSteps = (steps: CodeStep[]) => onSave({ card: { ...card, code: { ...code, steps } } });
  const sorted = [...code.steps].sort((a, b) => a.atMs - b.atMs);
  const edit = (step: CodeStep, patch: Partial<CodeStep>) => code.steps.map((s) => (s === step ? { ...s, ...patch } : s));
  const count = Math.max(1, linesOf(card.text).length);

  const add = (action: CodeAction) => {
    const { selectionStart, selectionEnd, value } = area();
    const line = (index: number) => Math.min(count, value.slice(0, index).split("\n").length);
    // Une sélection qui finit juste après un retour à la ligne ne prend pas la ligne suivante.
    const end = selectionEnd > selectionStart && value[selectionEnd - 1] === "\n" ? selectionEnd - 1 : selectionEnd;
    const none = selectionStart === selectionEnd;
    const [from, to] = action === "result" ? [0, 0] : none && action === "write" ? [1, count] : [line(selectionStart), line(end)];
    const chosen = linesOf(card.text).slice(from - 1, to).join("\n");
    const step: CodeStep = { action, atMs: Math.max(0, Math.round(playback.time - layer.startMs)), lengthMs: action === "write" ? typing(chosen) : action === "mark" ? 2500 : 0, from, to, text: action === "result" ? "Bonjour" : "" };
    const steps = addStep(code.steps, step, count);
    if (action === "result") change(card.text, { ...code, steps });
    else setSteps(steps);
  };
  const last = Math.max(0, ...code.steps.map((s) => s.atMs + Math.max(s.lengthMs, 600)));
  const sized = (size: number): Patch<"layer"> => ({ card: { ...card, size }, w: (layer.w * size) / card.size, h: (layer.h * size) / card.size });
  return (
    <>
      <div className="code-text" ref={box}>
        <DraftArea label="Code" value={card.text} rows={6} wrap="off" spellCheck={false} placeholder="Colle ton code ici" onSave={(text) => change(text, { ...code, steps: followText(code.steps, card.text, text) })} />
      </div>
      <DraftArea label="Nom du fichier" singleLine value={code.name} placeholder="app.js" onSave={(name) => change(card.text, { ...code, name })} />
      <Tabs label="Couleurs de l’éditeur" value={code.dark ? "dark" : "light"} options={{ light: "Éditeur clair", dark: "Éditeur sombre" }} icons={{ light: Sun, dark: Moon }} onChange={(look) => onSave({ card: { ...card, code: { ...code, dark: look === "dark" } } })} />
      <RangeField label="Taille des lettres" value={card.size} min={0.015} max={0.08} step={0.001} format={(v) => `${Math.round(v * 1000) / 10} %`} onDraft={(size) => onDraft(sized(size))} onSave={(size) => onSave(sized(size))} />
      {card.size < SMALL_LETTERS && <p className="notice">Les lettres seront petites sur un téléphone. Raccourcis les lignes trop longues, ou montre le code en deux fois.</p>}
      <div className="field">
        <span className="legend">Étapes<Hint>Sélectionne des lignes dans le code, place le curseur de lecture, puis choisis ce qui se passe.</Hint></span>
        <div className="code-actions">
          {(Object.keys(ACTIONS) as CodeAction[]).map((action) => (
            // Le clic ne doit pas faire perdre la sélection.
            <span key={action} onMouseDown={(e) => e.preventDefault()}>
              <Button icon={ACTIONS[action].icon} disabled={!inside} title={inside ? ACTIONS[action].hint : "Place d’abord le curseur de lecture sur ce bloc"} onClick={() => add(action)}>{codeActionLabel[action]}</Button>
            </span>
          ))}
        </div>
      </div>
      {sorted.length > 0 && (
        <ol className="code-steps">
          {sorted.map((step, i) => {
            const Glyph = ACTIONS[step.action].icon;
            return (
              <li key={`${step.action}${step.atMs}${step.from}${i}`}>
                <div className="code-step">
                  <Glyph size={16} aria-hidden />
                  <button type="button" className="link" title="Montrer ce moment" onClick={() => playback.seek(layer.startMs + Math.max(0, step.atMs) + 1)}>{seconds(Math.max(0, layer.startMs + step.atMs))}</button>
                  <span className="ellipsis">{codeActionLabel[step.action]}</span>
                  <IconButton label="Commencer au curseur de lecture" icon={CrosshairSimple} disabled={!inside || at === step.atMs} onClick={() => setSteps(edit(step, { atMs: Math.max(0, Math.round(playback.time - layer.startMs)) }))} />
                  {step.action !== "result" && <IconButton label="Prendre les lignes sélectionnées" icon={BoundingBox} onClick={() => {
                    const { selectionStart, selectionEnd, value } = area();
                    const line = (index: number) => Math.min(count, value.slice(0, index).split("\n").length);
                    setSteps(edit(step, { from: line(selectionStart), to: line(Math.max(selectionStart, selectionEnd - (value[selectionEnd - 1] === "\n" ? 1 : 0))) }));
                  }} />}
                  <IconButton label="Retirer cette étape" icon={Trash} onClick={() => setSteps(code.steps.filter((s) => s !== step))} />
                </div>
                {step.action !== "result" && (
                  <div className="code-lines">
                    <span>{linesLabel(step)}</span>
                    {step.action !== "cut" && <SecondsField label="Durée (s)" value={step.lengthMs} min={100} max={60_000} onSave={(lengthMs) => setSteps(edit(step, { lengthMs }))} />}
                  </div>
                )}
                {step.action === "result" && <DraftArea label="Ce qui s’affiche" value={step.text} rows={2} wrap="off" spellCheck={false} onSave={(text) => change(card.text, { ...code, steps: edit(step, { text }) })} />}
              </li>
            );
          })}
        </ol>
      )}
      {last > layer.durationMs && (
        <p className="notice">
          Le bloc s’arrête avant la dernière étape.{" "}
          <button type="button" className="link" onClick={() => onSave({ durationMs: last + 800 })}>Allonger le bloc</button>
        </p>
      )}
    </>
  );
}
