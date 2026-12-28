import { useRef } from "react";
import { useQueryClient } from "@tanstack/react-query";
import { gateway } from "../../data/gateway";
import { recordsKey } from "../../data/hooks";
import { clipsIn, cuttable, handOver, keepAfter, type Clip } from "../../domain/clips";
import { moveMarkers, removeRanges, settleRanges, type Range } from "../../domain/passages";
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
  const cut = (time: number, pick: (clip: Clip) => boolean): Promise<{ type: Clip["type"]; id: string } | undefined> => {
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

  /** Retire ces passages de toutes les pistes et recolle la suite. Renvoie les passages vraiment retirés. */
  const extract = (wanted: Range[]): Promise<Range[]> => {
    const work = async () => {
      const clips = clipsIn(contentId, read("scene"), read("cue"), read("layer"), read("asset"));
      const ranges = settleRanges(wanted, clips);
      if (ranges.length === 0) return [];
      const edits = removeRanges(clips, ranges);
      const scenes = clips.filter((c) => c.type === "scene");
      const made = new Map<string, string[]>();
      const steps: { type: Kind; undo: () => Promise<unknown>; redo: () => Promise<unknown> }[] = [];
      const run = async (step: (typeof steps)[number]) => {
        steps.push(step);
        await step.redo();
      };
      const back = async () => {
        for (const step of [...steps].reverse()) await step.undo();
      };
      try {
        // Les nouveaux morceaux d'abord, les blocs qui partent en dernier : une panne ne perd rien.
        for (const { clip, pieces } of edits) {
          const { id: _id, createdAt: _date, ...copy } = clip.record;
          const ids = [clip.id];
          for (const [i, piece] of pieces.entries()) {
            if (i === 0) continue;
            const place: Patch<"scene"> = {};
            if (clip.type === "scene") {
              const { position } = clip.record;
              const next = scenes[scenes.indexOf(clip) + 1]?.record;
              const room = next && "position" in next ? next.position - position : 1;
              place.position = position + (room * i) / pieces.length;
            }
            const created = await gateway.save(clip.type, null, { ...copy, ...piece.patch, ...place });
            steps.push({ type: clip.type, undo: () => gateway.remove(clip.type, created.id), redo: () => gateway.restore(clip.type, created.id) });
            ids.push(created.id);
          }
          made.set(clip.id, ids);
        }
        for (const { clip, pieces } of edits) {
          if (pieces.length === 0) {
            await run({ type: clip.type, undo: () => gateway.restore(clip.type, clip.id), redo: () => gateway.remove(clip.type, clip.id) });
            continue;
          }
          const { patch } = pieces[0];
          const former = Object.fromEntries(Object.keys(patch).map((key) => [key, clip.record[key as keyof typeof clip.record]]));
          await run({ type: clip.type, undo: () => gateway.save(clip.type, clip.id, former), redo: () => gateway.save(clip.type, clip.id, patch) });
        }
        const markers = read("content").find((c) => c.id === contentId)?.markers ?? [];
        if (markers.length > 0) {
          const after = moveMarkers(markers, edits, made, ranges);
          await run({ type: "content", undo: () => gateway.save("content", contentId, { markers }), redo: () => gateway.save("content", contentId, { markers: after }) });
        }
      } catch (e) {
        await back().catch(() => {});
        await refresh(["scene", "cue", "layer", "content"]);
        throw e;
      }
      const kinds = steps.map((s) => s.type);
      const forth = async () => {
        for (const step of steps) await step.redo();
      };
      history.add({ undo: () => back().finally(() => refresh(kinds)), redo: () => forth().finally(() => refresh(kinds)) });
      await refresh(kinds);
      return ranges;
    };
    const done = queue.current.then(work);
    queue.current = done.catch(report);
    return done.catch(() => []);
  };
  return { cut, extract };
}
