import { useRef } from "react";
import { useQueryClient } from "@tanstack/react-query";
import { gateway } from "../../data/gateway";
import { recordsKey } from "../../data/hooks";
import { clipsIn, cuttable, handOver, keepAfter, type Clip } from "../../domain/clips";
import { placeScenes, positionBefore } from "../../domain/timeline";
import type { EntityMap, Kind, Patch } from "../../domain/types";
import { useToast } from "../../ui/feedback";
import { history } from "../history";

/**
 * Coupe des blocs sans que les autres sautent : tout est enregistré d'abord, puis montré d'un coup.
 * Les coupes passent l'une après l'autre, chacune sur l'état laissé par la précédente.
 */
export function useCut(contentId: string) {
  const client = useQueryClient();
  const toast = useToast();
  const queue = useRef<Promise<unknown>>(Promise.resolve());
  const report = (e: unknown) => toast({ text: String(e), tone: "error" });
  const read = <K extends Kind>(kind: K) => client.getQueryData<EntityMap[K][]>(recordsKey(kind)) ?? [];
  const refresh = (kinds: Iterable<Kind>) => Promise.all([...new Set(kinds)].map((kind) => client.invalidateQueries({ queryKey: recordsKey(kind) })));

  const cutOne = async (clip: Clip, time: number) => {
    const { id: _id, createdAt: _date, ...copy } = clip.record;
    const at = Math.round(time - clip.start);
    const left: Patch<"cue"> & Patch<"layer"> = { durationMs: at, ...(clip.type === "cue" ? { fadeOutMs: 0 } : clip.type === "layer" ? { exit: "none" } : {}) };
    const former = Object.fromEntries(Object.keys(left).map((key) => [key, clip.record[key as keyof typeof clip.record]]));
    let extra: object = {};
    if (clip.type === "scene") {
      const placed = placeScenes(contentId, read("scene"), []);
      extra = { narration: "", transition: "none", position: positionBefore(placed, placed.findIndex((p) => p.scene.id === clip.id) + 1) };
    } else extra = clip.type === "cue" ? { fadeInMs: 0 } : { entrance: "none" };
    // Le nouveau morceau d'abord : si l'enregistrement s'arrête là, rien n'est perdu.
    const made = await gateway.save(clip.type, null, { ...copy, ...keepAfter(clip, time), ...extra });
    await gateway.save(clip.type, clip.id, left);
    const before = read("content").find((c) => c.id === contentId)?.markers ?? [];
    const after = handOver(before, clip, time, made.id);
    const moved = after.some((m, i) => m !== before[i]);
    if (moved) await gateway.save("content", contentId, { markers: after });

    const key = recordsKey(clip.type);
    await client.cancelQueries({ queryKey: key });
    client.setQueryData<{ id: string }[]>(key, (all) => all && [...all.filter((r) => r.id !== made.id).map((r) => (r.id === clip.id ? { ...r, ...left } : r)), made]);
    if (moved) {
      await client.cancelQueries({ queryKey: recordsKey("content") });
      client.setQueryData<EntityMap["content"][]>(recordsKey("content"), (all) => all?.map((c) => (c.id === contentId ? { ...c, markers: after } : c)));
    }
    const kinds: Kind[] = moved ? [clip.type, "content"] : [clip.type];
    history.add({
      undo: async () => {
        await gateway.save(clip.type, clip.id, former);
        await gateway.remove(clip.type, made.id);
        if (moved) await gateway.save("content", contentId, { markers: before });
        await refresh(kinds);
      },
      redo: async () => {
        await gateway.restore(clip.type, made.id);
        await gateway.save(clip.type, clip.id, left);
        if (moved) await gateway.save("content", contentId, { markers: after });
        await refresh(kinds);
      },
    });
    return { type: clip.type, id: made.id, kinds };
  };

  /** Coupe à cet instant les blocs que `pick` garde. Renvoie le dernier morceau créé. */
  return (time: number, pick: (clip: Clip) => boolean): Promise<{ type: Clip["type"]; id: string } | undefined> => {
    const work = async () => {
      const found = clipsIn(contentId, read("scene"), read("cue"), read("layer"), read("asset")).filter((c) => cuttable(c, time) && pick(c));
      const clips = found.filter((c) => c.type !== "cue" || !c.record.repeat);
      if (clips.length < found.length) toast({ text: "Un son répété ne se coupe pas. Décoche « Répéter » d’abord." });
      const made: Awaited<ReturnType<typeof cutOne>>[] = [];
      await history.together(async () => {
        for (const clip of clips) made.push(await cutOne(clip, time));
      });
      void refresh(made.flatMap((m) => m.kinds));
      return made.at(-1);
    };
    const done = queue.current.then(work);
    queue.current = done.catch(report);
    return done.catch(() => undefined);
  };
}
