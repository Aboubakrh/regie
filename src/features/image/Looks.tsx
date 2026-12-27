import { useEffect, useRef, useState } from "react";
import { Plus, Trash } from "@phosphor-icons/react";
import { gateway } from "../../data/gateway";
import type { MediaUrls } from "../../data/hooks";
import { effectLabel, filterLabel } from "../../domain/labels";
import { PLAIN, dosesOf, windowOf, CENTERED } from "../../domain/picture";
import type { Asset, Effect, EffectKind, Filter, Grade, Look } from "../../domain/types";
import { Button, IconButton, RangeField } from "../../ui/controls";
import { useToast } from "../../ui/feedback";
import { Painter } from "../atelier/painter";
import { useUndoableRemove } from "../useUndoableRemove";

interface Props {
  look: Look;
  asset: Asset | undefined;
  /** Tables de couleurs importées. */
  tables: Asset[];
  urls: MediaUrls;
  onDraft: (change: Partial<Look>) => void;
  onSave: (change: Partial<Look>) => void;
}

const FILTERS = Object.keys(filterLabel) as Filter[];
const EFFECTS = Object.keys(effectLabel) as EffectKind[];
/** Ces effets n'ont pas de dosage. */
const SIMPLE: EffectKind[] = ["mirror", "flip"];

/** À gauche de la page Image : filtres prêts, tables importées et effets. */
export function Looks({ look, asset, tables, urls, onDraft, onSave }: Props) {
  const { grade, effects } = look;
  const toast = useToast();
  const remove = useUndoableRemove("asset");
  const poster = asset && (urls.poster(asset.hash) ?? (asset.category === "image" ? urls.file(asset.hash) : undefined));
  const thumbs = useThumbs(poster);
  const setGrade = (change: Partial<Grade>) => onSave({ grade: { ...grade, ...change } });
  const amountOf = (kind: EffectKind) => effects.find((e) => e.kind === kind)?.amount ?? 0;
  const withEffect = (kind: EffectKind, amount: number): Effect[] => {
    const others = effects.filter((e) => e.kind !== kind);
    return amount > 0 ? [...others, { kind, amount }] : others;
  };
  const importTables = async () => {
    const paths = await gateway.chooseTables();
    if (!paths) return;
    const failures = await gateway.importTables(paths);
    if (failures.length > 0) toast({ text: failures.join(" ; "), tone: "error" });
  };
  const report = (e: unknown) => toast({ text: String(e), tone: "error" });
  return (
    <section className="library looks" aria-label="Filtres et effets">
      <h2>Filtres</h2>
      <div className="filters">
        {FILTERS.map((filter) => (
          <button type="button" key={filter} aria-pressed={grade.filter === filter} onClick={() => setGrade({ filter })}>
            <span className="filter-image" style={thumbs[filter] ? { backgroundImage: `url("${thumbs[filter]}")` } : undefined} />
            <span className="ellipsis">{filterLabel[filter]}</span>
          </button>
        ))}
      </div>
      <div className="stack">
        {tables.map((table) => (
          <div className="attached" key={table.id}>
            <button type="button" className="ellipsis table-name" aria-pressed={grade.lut === table.id} title={table.title} onClick={() => setGrade({ lut: grade.lut === table.id ? null : table.id })}>{table.title.replace(/\.cube$/i, "")}</button>
            <IconButton label={`Supprimer ${table.title}`} icon={Trash} onClick={() => remove(table.id, table.title)} />
          </div>
        ))}
        <Button icon={Plus} title="Un fichier .cube, fait pour DaVinci Resolve ou Premiere" onClick={() => void importTables().catch(report)}>Importer une table .cube</Button>
      </div>
      {(grade.filter !== "none" || grade.lut) && (
        <RangeField label="Force" value={grade.strength} min={0} max={100} step={1} format={(v) => `${v} %`} onDraft={(strength) => onDraft({ grade: { ...grade, strength } })} onSave={(strength) => setGrade({ strength })} />
      )}
      <h2>Effets</h2>
      <div className="effects">
        {EFFECTS.map((kind) => (
          <button type="button" key={kind} aria-pressed={amountOf(kind) > 0} onClick={() => onSave({ effects: withEffect(kind, amountOf(kind) > 0 ? 0 : 50) })}>{effectLabel[kind]}</button>
        ))}
      </div>
      {EFFECTS.filter((kind) => amountOf(kind) > 0 && !SIMPLE.includes(kind)).map((kind) => (
        <RangeField key={kind} label={effectLabel[kind]} value={amountOf(kind)} min={0} max={100} step={1} format={(v) => `${v} %`} onDraft={(amount) => onDraft({ effects: withEffect(kind, amount) })} onSave={(amount) => onSave({ effects: withEffect(kind, amount) })} />
      ))}
    </section>
  );
}

const THUMB = { w: 72, h: 96 };

/** L'image du plan sous chaque filtre. */
function useThumbs(poster: string | undefined): Partial<Record<Filter, string>> {
  const [thumbs, setThumbs] = useState<Partial<Record<Filter, string>>>({});
  const running = useRef(0);
  useEffect(() => {
    setThumbs({});
    if (!poster) return;
    const run = ++running.current;
    const image = new Image();
    image.crossOrigin = "anonymous";
    image.onload = async () => {
      const canvas = Object.assign(document.createElement("canvas"), { width: THUMB.w, height: THUMB.h });
      const copy = Object.assign(document.createElement("canvas"), { width: THUMB.w, height: THUMB.h });
      let painter: Painter;
      try {
        painter = new Painter(canvas);
      } catch {
        return;
      }
      const view = windowOf(CENTERED, "cover", { w: image.naturalWidth, h: image.naturalHeight }, THUMB);
      const made: Partial<Record<Filter, string>> = {};
      for (const filter of FILTERS) {
        const table = await gateway.colorTable({ ...PLAIN, filter }).catch(() => null);
        if (running.current !== run) break;
        painter.draw(image, { view, around: "plain", doses: dosesOf([]), table: table?.byteLength ? table : null, key: "none", time: 0 });
        copy.getContext("2d")!.drawImage(canvas, 0, 0);
        made[filter] = copy.toDataURL("image/jpeg", 0.8);
      }
      painter.close();
      if (running.current === run) setThumbs(made);
    };
    image.src = poster;
    return () => void running.current++;
  }, [poster]);
  return thumbs;
}
