import { useEffect, useRef, useState } from "react";
import { useQueryClient } from "@tanstack/react-query";
import { recordsKey } from "../data/hooks";
import type { Asset } from "../domain/types";
import { useToast } from "../ui/feedback";
import { upload } from "./link";

export interface Sending {
  name: string;
  /** De 0 à 1. */
  part: number;
  /** Fichiers qui attendent leur tour. */
  waiting: number;
  stop: () => void;
}

/** Envoie des fichiers du téléphone au PC, l'un après l'autre. */
export function useSending(contentId: string) {
  const client = useQueryClient();
  const toast = useToast();
  const [sending, setSending] = useState<Sending | null>(null);
  const queue = useRef<{ file: File; then: (asset: Asset) => unknown }[]>([]);
  const busy = useRef(false);
  const stop = useRef<AbortController>(null);
  useEffect(() => () => {
    queue.current = [];
    stop.current?.abort();
  }, []);
  useEffect(() => {
    if (!sending) return;
    const warn = (e: BeforeUnloadEvent) => e.preventDefault();
    window.addEventListener("beforeunload", warn);
    return () => window.removeEventListener("beforeunload", warn);
  }, [sending !== null]);

  const run = async () => {
    if (busy.current) return;
    busy.current = true;
    for (let next = queue.current.shift(); next; next = queue.current.shift()) {
      const { file, then } = next;
      const control = new AbortController();
      stop.current = control;
      const show = (part: number) => setSending({ name: file.name, part, waiting: queue.current.length, stop: () => control.abort() });
      show(0);
      try {
        const asset = await upload<Asset>(contentId, file, show, control.signal);
        await client.invalidateQueries({ queryKey: recordsKey("asset") });
        await then(asset);
      } catch (e) {
        toast({ text: String(e), tone: "error" });
      }
    }
    busy.current = false;
    setSending(null);
  };
  const send = (files: FileList | null, then: (asset: Asset) => unknown) => {
    queue.current.push(...Array.from(files ?? [], (file) => ({ file, then })));
    void run();
  };
  return { sending, send };
}
