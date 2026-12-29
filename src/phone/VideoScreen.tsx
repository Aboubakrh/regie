import { useEffect, useState } from "react";
import { ArrowUUpLeft, ArrowUUpRight, CaretLeft, ClosedCaptioning, Export, FilmStrip, TextAlignLeft, X, type Icon } from "@phosphor-icons/react";
import { useRecords } from "../data/hooks";
import type { Content } from "../domain/types";
import { history, useHistory } from "../features/history";
import { IconButton, Progress } from "../ui/controls";
import { Empty, LoadError, SkeletonRows, useToast } from "../ui/feedback";
import { ExportTab } from "./ExportTab";
import { Montage } from "./Montage";
import { TextTab } from "./TextTab";
import { useSending } from "./useSending";

type Tab = "text" | "montage" | "captions" | "export";
const TABS: [Tab, string, Icon][] = [["text", "Texte", TextAlignLeft], ["montage", "Montage", FilmStrip], ["captions", "Sous-titres", ClosedCaptioning], ["export", "Export", Export]];

export function VideoScreen({ id, onClose }: { id: string; onClose: () => void }) {
  const { data, isError, error, refetch } = useRecords("content");
  const content = data?.find((c) => c.id === id);
  if (content) return <Video content={content} onClose={onClose} />;
  return (
    <>
      <header className="phone-head"><IconButton label="Retour" icon={CaretLeft} onClick={onClose} /></header>
      <div className="phone-body">
        {isError ? <LoadError error={error} retry={() => void refetch()} /> : data ? <Empty icon={FilmStrip} title="Vidéo introuvable" text="Elle a été supprimée sur ton PC." /> : <SkeletonRows count={6} />}
      </div>
    </>
  );
}

function Video({ content, onClose }: { content: Content; onClose: () => void }) {
  const [tab, setTab] = useState<Tab>("montage");
  const steps = useHistory();
  const toast = useToast();
  const { sending, send } = useSending(content.id);
  useEffect(() => history.clear, []);
  const report = (e: unknown) => toast({ text: String(e), tone: "error" });
  return (
    <>
      <header className="phone-head">
        <IconButton label="Retour à la liste" icon={CaretLeft} onClick={onClose} />
        <h1>{content.title}</h1>
        <IconButton label="Annuler" icon={ArrowUUpLeft} disabled={!steps.undo} onClick={() => void history.undo().catch(report)} />
        <IconButton label="Rétablir" icon={ArrowUUpRight} disabled={!steps.redo} onClick={() => void history.redo().catch(report)} />
      </header>
      {sending && (
        <div className="sending" role="status">
          <span className="grow">
            <span className="ellipsis">Envoi de {sending.name}{sending.waiting > 0 && `, encore ${sending.waiting}`}</span>
            <Progress value={sending.part} label="Envoi vers le PC" />
          </span>
          <IconButton label="Arrêter l’envoi" icon={X} onClick={sending.stop} />
        </div>
      )}
      {tab === "text" && <TextTab content={content} onSplit={() => setTab("montage")} />}
      {(tab === "montage" || tab === "captions") && <Montage content={content} captions={tab === "captions"} send={send} />}
      {tab === "export" && <ExportTab content={content} />}
      <nav className="phone-tabs" aria-label="Étapes">
        {TABS.map(([key, name, Glyph]) => (
          <button key={key} type="button" aria-current={key === tab ? "page" : undefined} onClick={() => setTab(key)}>
            <Glyph size={22} weight={key === tab ? "fill" : "regular"} aria-hidden />
            {name}
          </button>
        ))}
      </nav>
    </>
  );
}
