import { useRemove } from "../data/hooks";
import type { Kind } from "../domain/types";
import { useToast } from "../ui/feedback";
import { history } from "./history";

/**
 * Supprime tout de suite et propose d'annuler, plutôt que de demander confirmation.
 * `mutateAsync` est voulu : les rappels de `mutate` sont ignorés si la ligne ou
 * la fiche a déjà disparu de l'écran, ce qui est justement le cas ici.
 */
export function useUndoableRemove(kind: Kind) {
  const { remove, restore } = useRemove(kind);
  const toast = useToast();
  const fail = (e: unknown) => toast({ text: String(e), tone: "error" });
  return (id: string, title: string) => {
    history.add({ undo: () => restore.mutateAsync(id), redo: () => remove.mutateAsync(id) });
    const undo = () => void restore.mutateAsync(id).catch(fail);
    remove
      .mutateAsync(id)
      .then(() => toast({ text: `« ${title} » supprimé`, action: { label: "Annuler", run: undo } }))
      .catch(fail);
  };
}
