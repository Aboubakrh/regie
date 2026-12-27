import { useQueryClient } from "@tanstack/react-query";
import { recordsKey, useSave } from "../data/hooks";
import type { EntityMap, Kind, Patch } from "../domain/types";
import { useToast } from "../ui/feedback";
import { history } from "./history";

/** Modifie un élément existant et signale les erreurs. */
export function usePatch<K extends Kind>(kind: K) {
  const save = useSave(kind);
  const client = useQueryClient();
  const toast = useToast();
  return (id: string, patch: Patch<K>) => {
    const record = client.getQueryData<EntityMap[K][]>(recordsKey(kind))?.find((r) => r.id === id);
    const write = (change: Patch<K>) => save.mutateAsync({ id, patch: change });
    if (record) {
      const former = Object.fromEntries(Object.keys(patch).map((key) => [key, record[key as keyof EntityMap[K]]])) as Patch<K>;
      history.add({ undo: () => write(former), redo: () => write(patch) });
    }
    return write(patch).then(() => {}, (e) => toast({ text: String(e), tone: "error" }));
  };
}
