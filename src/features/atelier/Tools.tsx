import { useEffect, useRef, type RefObject } from "react";
import { ArrowClockwise, ArrowCounterClockwise, ArrowLineLeft, ArrowLineRight, ArrowsHorizontal, ArrowsOutLineHorizontal, BookmarkSimple, Copy, Cursor, Magnet, MagnifyingGlassMinus, MagnifyingGlassPlus, Scissors, SplitHorizontal, Trash, type Icon } from "@phosphor-icons/react";
import { IconButton } from "../../ui/controls";
import { setPreferences, usePreferences } from "../../ui/preferences";
import { history, useHistory } from "../history";

/** Ce que fait la souris sur la ligne de temps. */
export type Tool = "select" | "blade" | "marker" | "slip";

const TOOLS: Record<Tool, { name: string; key: string; icon: Icon; hint: string }> = {
  select: { name: "Choisir", key: "V", icon: Cursor, hint: "" },
  blade: { name: "Ciseaux", key: "C", icon: Scissors, hint: "Clique pour couper. Maj : toutes les pistes. Échap : finir." },
  marker: { name: "Repère", key: "R", icon: BookmarkSimple, hint: "Clique sur un bloc ou une piste. Tire : un passage. Échap : finir." },
  slip: { name: "Contenu", key: "G", icon: ArrowsHorizontal, hint: "Tire dans un bloc pour changer son passage. Échap : finir." },
};
export const toolFor = (key: string) => (Object.keys(TOOLS) as Tool[]).find((tool) => TOOLS[tool].key.toLowerCase() === key.toLowerCase());

export interface ToolActions {
  onTool: (tool: Tool) => void;
  /** Coupe au curseur ce qui est choisi, sinon le plan affiché. */
  onSplit: () => void;
  /** Retire ce qui est avant ou après le curseur. */
  onKeep: (side: "after" | "before") => void;
  onDuplicate: () => void;
  onDelete: () => void;
}

interface Props extends ToolActions {
  tool: Tool;
  /** Un plan, un son ou un calque est choisi. */
  chosen: boolean;
  deletable: boolean;
  zoomed: boolean;
  closest: boolean;
  onZoom: (factor: number | null) => void;
}

export function ToolBar({ tool, chosen, deletable, zoomed, closest, onZoom, onTool, onSplit, onKeep, onDuplicate, onDelete }: Props) {
  const { undo, redo } = useHistory();
  const { magnet } = usePreferences();
  return (
    <div className="tool-bar" role="toolbar" aria-label="Outils de montage">
      <div>
        <IconButton label="Annuler (Ctrl Z)" icon={ArrowCounterClockwise} disabled={!undo} onClick={() => void history.undo()} />
        <IconButton label="Rétablir (Ctrl Maj Z)" icon={ArrowClockwise} disabled={!redo} onClick={() => void history.redo()} />
      </div>
      <div className="modes">
        {(Object.keys(TOOLS) as Tool[]).map((id) => {
          const { name, key, icon: Glyph } = TOOLS[id];
          return (
            <button type="button" key={id} aria-pressed={tool === id} aria-label={`${name} (${key})`} title={`${name} (${key})`} onClick={() => onTool(id)}>
              <Glyph size={17} aria-hidden />
              <span>{name}</span>
            </button>
          );
        })}
      </div>
      <div>
        <IconButton label="Couper au curseur (S)" icon={SplitHorizontal} onClick={onSplit} />
        <IconButton label="Retirer ce qui est avant le curseur (Q)" icon={ArrowLineRight} onClick={() => onKeep("after")} />
        <IconButton label="Retirer ce qui est après le curseur (W)" icon={ArrowLineLeft} onClick={() => onKeep("before")} />
        <IconButton label="Dupliquer (Ctrl D)" icon={Copy} disabled={!chosen} onClick={onDuplicate} />
        <IconButton label="Supprimer (Suppr)" icon={Trash} disabled={!deletable} onClick={onDelete} />
      </div>
      <div>
        <IconButton label={magnet ? "Ne plus aimanter les bords (N)" : "Aimanter les bords (N)"} icon={Magnet} aria-pressed={magnet} onClick={() => setPreferences({ magnet: !magnet })} />
      </div>
      <p className="ellipsis" role="status" title={TOOLS[tool].hint}>{TOOLS[tool].hint}</p>
      <div>
        <IconButton label="Voir plus large (Ctrl + molette)" icon={MagnifyingGlassMinus} disabled={!zoomed} onClick={() => onZoom(1 / 1.6)} />
        <IconButton label="Voir tout le montage (F)" icon={ArrowsOutLineHorizontal} disabled={!zoomed} onClick={() => onZoom(null)} />
        <IconButton label="Voir de plus près (Ctrl + molette)" icon={MagnifyingGlassPlus} disabled={closest} onClick={() => onZoom(1.6)} />
      </div>
    </div>
  );
}

interface AimProps {
  tool: "blade" | "marker";
  area: RefObject<HTMLDivElement | null>;
  scale: number;
  /** Instant sous la souris, aimanté. */
  timeAt: (clientX: number) => number;
  /** Vrai si les ciseaux coupent quelque chose ici. */
  cuts: (time: number, place: string | null) => boolean;
  /** Sans piste : partout. */
  onCut: (time: number, place: string | null) => void;
  onMark: (startMs: number, durationMs: number, place: string) => void;
}

/** « 0:03,24 » */
const precise = (ms: number) => `${Math.floor(ms / 60_000)}:${String(Math.floor((ms % 60_000) / 1000)).padStart(2, "0")},${String(Math.floor((ms % 1000) / 10)).padStart(2, "0")}`;

/** Le trait qui montre où l'outil va agir. Il suit la souris sans redessiner la ligne de temps. */
export function Aim(props: AimProps) {
  const line = useRef<HTMLDivElement>(null);
  const label = useRef<HTMLSpanElement>(null);
  const latest = useRef(props);
  latest.current = props;
  const { area } = props;
  useEffect(() => {
    const box = area.current!;
    let from: { time: number; row: HTMLElement; pointerId: number } | null = null;
    let last: { x: number; row: HTMLElement } | null = null;
    const hide = () => {
      last = null;
      line.current!.hidden = true;
    };
    const draw = (x: number, row: HTMLElement, everywhere: boolean) => {
      last = { x, row };
      const { tool, scale, timeAt, cuts } = latest.current;
      const time = timeAt(x);
      const mark = line.current!;
      const all = tool === "blade" && everywhere;
      const place = row.dataset.place ?? "";
      const start = from ? Math.min(from.time, time) : time;
      mark.hidden = false;
      mark.className = `aim ${tool} ${tool === "blade" && !cuts(time, all ? null : place) ? "off" : ""}`;
      mark.style.transform = `translateX(${start * scale}px)`;
      mark.style.top = `${all ? 0 : row.offsetTop}px`;
      mark.style.height = `${all ? box.offsetHeight : row.offsetHeight}px`;
      mark.style.width = `${from ? Math.abs(time - from.time) * scale : 0}px`;
      label.current!.textContent = precise(time);
    };
    const rowOf = (e: PointerEvent) => (e.target as HTMLElement).closest<HTMLElement>("[data-place]");
    const move = (e: PointerEvent) => {
      if (from) return draw(e.clientX, from.row, false);
      const row = rowOf(e);
      if (row) draw(e.clientX, row, e.shiftKey);
      else hide();
    };
    const down = (e: PointerEvent) => {
      const row = rowOf(e);
      if (e.button !== 0 || !row) return;
      // Sans preventDefault, WebKit commence une sélection et coupe le geste.
      e.preventDefault();
      e.stopPropagation();
      const { tool, timeAt, cuts, onCut } = latest.current;
      const time = timeAt(e.clientX);
      if (tool === "blade") {
        const place = e.shiftKey ? null : (row.dataset.place ?? "");
        if (cuts(time, place)) onCut(time, place);
        return;
      }
      from = { time, row, pointerId: e.pointerId };
      box.setPointerCapture(e.pointerId);
    };
    const up = (e: PointerEvent) => {
      if (!from || e.pointerId !== from.pointerId) return;
      const { timeAt, scale, onMark } = latest.current;
      const [a, b] = [from.time, timeAt(e.clientX)].sort((x, y) => x - y);
      const drawn = (b - a) * scale >= 4 && b - a >= 100;
      onMark(drawn ? a : from.time, drawn ? b - a : 0, from.row.dataset.place ?? "");
      from = null;
    };
    const cancel = () => (from = null);
    // Maj étend le trait à toutes les pistes, même sans bouger la souris.
    const key = (e: KeyboardEvent) => e.key === "Shift" && last && !from && draw(last.x, last.row, e.type === "keydown");
    box.addEventListener("pointermove", move);
    box.addEventListener("pointerdown", down);
    box.addEventListener("pointerup", up);
    box.addEventListener("pointercancel", cancel);
    box.addEventListener("pointerleave", hide);
    window.addEventListener("keydown", key);
    window.addEventListener("keyup", key);
    return () => {
      box.removeEventListener("pointermove", move);
      box.removeEventListener("pointerdown", down);
      box.removeEventListener("pointerup", up);
      box.removeEventListener("pointercancel", cancel);
      box.removeEventListener("pointerleave", hide);
      window.removeEventListener("keydown", key);
      window.removeEventListener("keyup", key);
    };
  }, [area]);
  return <div className="aim" ref={line} hidden aria-hidden><span ref={label} /></div>;
}
