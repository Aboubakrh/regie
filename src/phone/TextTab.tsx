import { useState } from "react";
import { Copy, Scissors } from "@phosphor-icons/react";
import { gateway } from "../data/gateway";
import { useRecords, useScriptStats } from "../data/hooks";
import { statusLabel } from "../domain/labels";
import type { Content, Patch } from "../domain/types";
import { usePatch } from "../features/usePatch";
import { Button, DraftArea, IconButton, Select } from "../ui/controls";
import { useToast } from "../ui/feedback";

/** Hors HTTPS, seule cette ancienne façon de copier marche dans un téléphone. */
function copyText(text: string): boolean {
  const area = document.createElement("textarea");
  area.value = text;
  area.readOnly = true;
  area.className = "sr-only";
  document.body.append(area);
  area.select();
  area.setSelectionRange(0, text.length);
  const done = document.execCommand("copy");
  area.remove();
  return done;
}

export function TextTab({ content, onSplit }: { content: Content; onSplit: () => void }) {
  const patch = usePatch("content");
  const toast = useToast();
  const stats = useScriptStats();
  const [busy, setBusy] = useState(false);
  const started = useRecords("scene").data?.some((s) => s.contentId === content.id) ?? true;
  const set = (change: Patch<"content">) => void patch(content.id, change);
  const post = [content.caption, content.hashtags].filter((t) => t.trim()).join("\n\n");
  const split = async () => {
    setBusy(true);
    try {
      await gateway.splitScript(content.id);
      onSplit();
    } catch (e) {
      toast({ text: String(e), tone: "error" });
    }
    setBusy(false);
  };
  return (
    <div className="phone-body form">
      <DraftArea label="Titre" singleLine value={content.title} onSave={(title) => title.trim() && set({ title })} />
      <Select label="Étape" value={content.status} options={statusLabel} onChange={(status) => set({ status })} />
      <DraftArea label="Accroche" value={content.hook} onSave={(hook) => set({ hook })} />
      <DraftArea label="Script" value={content.script} onSave={(script) => set({ script })} aside={(text) => ((s) => `${s.words} mots, ${s.duration}`)(stats(text))} />
      {!started && content.script.trim() && <Button variant="primary" icon={Scissors} disabled={busy} onClick={() => void split()}>Découper en plans</Button>}
      <DraftArea label="Légende" value={content.caption} onSave={(caption) => set({ caption })} />
      <div className="with-action">
        <DraftArea label="Hashtags" value={content.hashtags} onSave={(hashtags) => set({ hashtags })} />
        <IconButton label="Copier la légende et les hashtags" icon={Copy} disabled={!post} onClick={() => toast(copyText(post) ? { text: "Légende et hashtags copiés" } : { text: "Copie impossible", tone: "error" })} />
      </div>
    </div>
  );
}
