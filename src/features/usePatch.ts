import { useSave } from "../data/hooks";
import type { Kind, Patch } from "../domain/types";
import { useToast } from "../ui/feedback";

/** Modifie un élément existant et signale les erreurs. */
export function usePatch<K extends Kind>(kind: K) {
  const save = useSave(kind);
  const toast = useToast();
  return (id: string, patch: Patch<K>) =>
    void save.mutateAsync({ id, patch }).catch((e) => toast({ text: String(e), tone: "error" }));
}
