/** Garder l'habillage d'une vidéo réussie, puis le reprendre pour les suivantes. */
import { useState } from "react";
import { BookmarksSimple, Stamp, Trash } from "@phosphor-icons/react";
import { useQueryClient } from "@tanstack/react-query";
import { gateway } from "../../data/gateway";
import { recordsKey, useRecords, type MediaUrls } from "../../data/hooks";
import { aspectLabel } from "../../domain/labels";
import { clock, isFilled, type Placed } from "../../domain/timeline";
import type { Content, Kind, Patch, Template } from "../../domain/types";
import { Button, IconButton, Input } from "../../ui/controls";
import { Dialog } from "../../ui/Dialog";
import { useToast } from "../../ui/feedback";
import { history } from "../history";
import { useUndoableRemove } from "../useUndoableRemove";

export function SaveTemplate({ content, placed, urls, onClose }: { content: Content; placed: Placed[]; urls: MediaUrls; onClose: () => void }) {
  const toast = useToast();
  const [title, setTitle] = useState("");
  const [busy, setBusy] = useState(false);
  // Le début et la fin se répètent d'une vidéo à l'autre. Le reste, c'est le sujet.
  const [kept, setKept] = useState<ReadonlySet<string>>(() => new Set(placed.filter((p, i) => isFilled(p) && placed.length > 2 && (i === 0 || i === placed.length - 1)).map((p) => p.scene.id)));
  const save = async () => {
    setBusy(true);
    try {
      await gateway.saveTemplate(content.id, title, [...kept]);
      toast({ text: `Modèle « ${title.trim()} » gardé. Il t’attend dans une vidéo sans plans, ou dans le volet Montage.` });
      onClose();
    } catch (e) {
      toast({ text: String(e), tone: "error" });
      setBusy(false);
    }
  };
  return (
    <Dialog title="Garder l’habillage" onClose={onClose}>
      <form className="form" onSubmit={(e) => {
        e.preventDefault();
        void save();
      }}>
        <p className="muted">Le modèle retient les textes, les dessins, les images posées dessus, la musique, les bruitages, les sous-titres, les volumes et le fondu de fin. Ta voix n’est pas reprise.</p>
        <Input label="Nom du modèle" value={title} placeholder="Par exemple : Explication en trois causes" onChange={(e) => setTitle(e.target.value)} />
        <div className="field">
          <span className="legend">Coche les plans à reprendre avec leur image</span>
          <ul className="template-scenes">
            {placed.map((p) => (
              <li key={p.scene.id}>
                <label>
                  <input type="checkbox" checked={kept.has(p.scene.id)} disabled={!isFilled(p)} onChange={(e) => setKept(new Set(e.target.checked ? [...kept, p.scene.id] : [...kept].filter((id) => id !== p.scene.id)))} />
                  <span className="scene-image" style={p.asset && p.asset.category !== "audio" ? { backgroundImage: `url("${urls.poster(p.asset.hash)}")` } : { backgroundColor: p.scene.backdrop || undefined }} />
                  <span className="ellipsis">{p.number}. {p.scene.narration || p.asset?.title || "Plan"}</span>
                  <span className="muted nowrap">{kept.has(p.scene.id) ? "Repris" : "À remplir"}</span>
                </label>
              </li>
            ))}
          </ul>
        </div>
        <div className="form-actions">
          <Button onClick={onClose}>Annuler</Button>
          <Button variant="primary" type="submit" icon={BookmarksSimple} disabled={busy || !title.trim()}>Garder</Button>
        </div>
      </form>
    </Dialog>
  );
}

const lengthOf = (t: Template) => t.scenes.reduce((sum, s) => sum + s.scene.durationMs, 0);

export function UseTemplate({ content, filled, onClose }: { content: Content; /** Des plans sont déjà montés. */ filled: boolean; onClose: () => void }) {
  const toast = useToast();
  const client = useQueryClient();
  const remove = useUndoableRemove("template");
  const { data: templates = [] } = useRecords("template");
  const [picked, setPicked] = useState<string | null>(null);
  const [withScript, setWithScript] = useState(content.script.trim() !== "");
  const [busy, setBusy] = useState(false);
  const chosen = templates.find((t) => t.id === picked) ?? templates[0];
  const apply = async () => {
    if (!chosen) return;
    setBusy(true);
    try {
      const { created, changed, missing } = await gateway.applyTemplate(content.id, chosen.id, withScript && !filled);
      const refresh = () => Promise.all((["scene", "layer", "cue", "content", "asset"] as Kind[]).map((kind) => client.invalidateQueries({ queryKey: recordsKey(kind) })));
      history.add({
        undo: async () => {
          for (const [kind, id] of [...created].reverse()) await gateway.remove(kind, id);
          for (const c of [...changed].reverse()) await gateway.save(c.kind, c.id, c.before as Patch<typeof c.kind>);
          await refresh();
        },
        redo: async () => {
          for (const c of changed) await gateway.save(c.kind, c.id, c.after as Patch<typeof c.kind>);
          for (const [kind, id] of created) await gateway.restore(kind, id);
          await refresh();
        },
      });
      await refresh();
      const lost = missing > 0 ? ` ${missing > 1 ? `${missing} fichiers du modèle ont` : "Un fichier du modèle a"} été supprimé${missing > 1 ? "s" : ""} de la bibliothèque.` : "";
      toast({ text: `Habillage posé.${lost}`, action: { label: "Annuler", run: () => void history.undo().catch((e) => toast({ text: String(e), tone: "error" })) } });
      onClose();
    } catch (e) {
      toast({ text: String(e), tone: "error" });
      setBusy(false);
    }
  };
  return (
    <Dialog title="Reprendre un modèle" onClose={onClose}>
      <form className="form" onSubmit={(e) => {
        e.preventDefault();
        void apply();
      }}>
        {templates.length === 0 ? (
          <p className="muted">Pas encore de modèle. Ouvre une vidéo dont tu aimes l’allure, puis « Garder l’habillage » dans le volet Montage.</p>
        ) : (
          <>
            <ul className="template-list">
              {templates.map((t) => (
                <li key={t.id}>
                  <button type="button" aria-pressed={t === chosen} onClick={() => setPicked(t.id)}>
                    <strong className="ellipsis">{t.title}</strong>
                    <span className="template-strip" aria-hidden>{t.scenes.map((s, i) => <i key={i} className={s.kept ? "kept" : ""} style={{ flex: s.scene.durationMs }} />)}</span>
                    <span className="muted">{t.scenes.length} plans, {clock(lengthOf(t))}{t.settings.aspect ? `, ${aspectLabel[t.settings.aspect].toLowerCase()}` : ""}</span>
                  </button>
                  <IconButton label={`Supprimer le modèle ${t.title}`} icon={Trash} onClick={() => remove(t.id, t.title)} />
                </li>
              ))}
            </ul>
            {filled ? (
              <p className="muted">Tes plans restent où ils sont. Le début du modèle se place avant, sa fin après, et ta musique est gardée.</p>
            ) : content.script.trim() ? (
              <label className="check">
                <input type="checkbox" checked={withScript} onChange={(e) => setWithScript(e.target.checked)} />
                Découper mon script en plans entre le début et la fin
              </label>
            ) : (
              <p className="muted">Les plans du milieu sont des emplacements à remplir. Écris d’abord le script pour qu’il s’y découpe tout seul.</p>
            )}
          </>
        )}
        <div className="form-actions">
          <Button onClick={onClose}>Annuler</Button>
          {chosen && <Button variant="primary" type="submit" icon={Stamp} disabled={busy}>Habiller la vidéo</Button>}
        </div>
      </form>
    </Dialog>
  );
}
