import { useQueryClient } from "@tanstack/react-query";
import { gateway } from "../../data/gateway";
import { recordsKey } from "../../data/hooks";
import type { Asset } from "../../domain/types";
import { useToast } from "../../ui/feedback";

/**
 * Range ce que désigne une référence de glisser-déposer dans une vidéo, ou dans la bibliothèque
 * avec `null` : « bruit/pop », « biblio/… » pour un fichier commun, « ligne/… » pour un résultat en ligne.
 */
export function fetchInto(contentId: string | null, reference: string): Promise<Asset> {
  const [place, id] = reference.split("/");
  if (place === "bruit") return gateway.takeEffect(contentId, id);
  if (place === "ligne") return gateway.takeOnline(contentId, id);
  return gateway.copyAsset(contentId, id);
}

export function useKeep() {
  const client = useQueryClient();
  const toast = useToast();
  return async (reference: string, title: string) => {
    try {
      await fetchInto(null, reference);
      await client.invalidateQueries({ queryKey: recordsKey("asset") });
      toast({ text: `« ${title} » est dans ta bibliothèque` });
    } catch (e) {
      toast({ text: String(e), tone: "error" });
    }
  };
}
