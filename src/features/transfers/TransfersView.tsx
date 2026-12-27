import { useEffect, useEffectEvent, useState } from "react";
import { ArrowCounterClockwise, ArrowDown, ArrowUp, ArrowsLeftRight, Desktop, Devices, Files, Folder, FolderOpen, WifiSlash, X } from "@phosphor-icons/react";
import { useMutation } from "@tanstack/react-query";
import type { DragDropEvent } from "@tauri-apps/api/webview";
import { gateway } from "../../data/gateway";
import { useSyncStatus, useTransfers } from "../../data/hooks";
import { relativeTime } from "../../domain/dates";
import { fileSize } from "../../domain/timeline";
import type { Transfer } from "../../domain/types";
import { Button, IconButton, Progress } from "../../ui/controls";
import { Empty, LoadError, SkeletonRows, useToast } from "../../ui/feedback";

const EVERYONE = "tous";
/** Sous Windows, la fenêtre ne reçoit pas l'emplacement des fichiers glissés. */
const canDrop = !navigator.userAgent.includes("Windows");

export function TransfersView({ onPair }: { onPair: () => void }) {
  const toast = useToast();
  const sync = useSyncStatus();
  const transfers = useTransfers();
  const peers = sync.data?.peers ?? [];
  const [chosen, setChosen] = useState<string | null>(null);
  const target = peers.find((p) => p.id === chosen) ?? peers.find((p) => p.online) ?? peers[0];
  const targets = chosen === EVERYONE ? peers : target ? [target] : [];
  const fail = (error: unknown) => toast({ text: String(error), tone: "error" });

  const send = useMutation({
    mutationFn: async (paths: string[]) => {
      for (const peer of targets) await gateway.sendFiles(peer.id, paths);
    },
    onError: fail,
  });
  const choose = async (folder: boolean) => {
    const paths = await gateway.chooseToSend(folder);
    if (paths) send.mutate(paths);
  };

  const [over, setOver] = useState(false);
  const onFileDrag = useEffectEvent((event: DragDropEvent) => {
    if (event.type === "enter") setOver(event.paths.length > 0 && target !== undefined);
    if (event.type === "leave" || event.type === "drop") setOver(false);
    if (event.type === "drop" && event.paths.length > 0 && target) send.mutate(event.paths);
  });
  useEffect(() => {
    const stop = gateway.onFileDrag(onFileDrag);
    return () => void stop.then((off) => off());
  }, []);

  const failed = [sync, transfers].find((q) => q.isError);
  const ready = sync.data && transfers.data;
  const current = transfers.data?.filter((t) => t.state === "waiting") ?? [];
  const finished = transfers.data?.filter((t) => t.state !== "waiting") ?? [];
  const rows = (list: Transfer[]) =>
    list.map((t) => <TransferRow key={t.id} transfer={t} online={peers.some((p) => p.id === t.peer.id && p.online)} onError={fail} />);

  return (
    <>
      <header className="view-head">
        <h1>Transferts</h1>
        <div className="end">
          <Button icon={FolderOpen} onClick={() => void gateway.openInbox().catch(fail)}>Fichiers reçus</Button>
          {target && (
            <>
              <Button icon={Folder} disabled={send.isPending} onClick={() => void choose(true)}>Envoyer un dossier</Button>
              <Button variant="primary" icon={Files} disabled={send.isPending} onClick={() => void choose(false)}>
                {send.isPending ? "Préparation" : "Envoyer des fichiers"}
              </Button>
            </>
          )}
        </div>
      </header>
      <div className={`view-body ${over ? "dropping" : ""}`}>
        <div className="column">
          {failed && <LoadError error={failed.error} retry={() => void failed.refetch()} />}
          {!ready && !failed && <SkeletonRows count={4} />}
          {ready && !target && (
            <Empty icon={ArrowsLeftRight} title="Aucun PC associé" text="Associe tes deux PC une seule fois. Tu pourras ensuite envoyer des fichiers de l’un à l’autre par le réseau, sans clé USB.">
              <Button variant="primary" onClick={onPair}>Associer un PC</Button>
            </Empty>
          )}
          {ready && target && (
            <section className="section">
              <header><h2>Envoyer vers</h2></header>
              <div className="targets" role="radiogroup" aria-label="Envoyer vers">
                {peers.map((p) => (
                  <label className="target" key={p.id}>
                    <input type="radio" name="target" className="sr-only" checked={chosen !== EVERYONE && p.id === target.id} onChange={() => setChosen(p.id)} />
                    {p.online ? <Desktop size={20} aria-hidden /> : <WifiSlash size={20} aria-hidden />}
                    <span><strong>{p.name}</strong><span className="muted block">{p.online ? "Relié" : "Hors ligne"}</span></span>
                  </label>
                ))}
                {peers.length > 1 && (
                  <label className="target">
                    <input type="radio" name="target" className="sr-only" checked={chosen === EVERYONE} onChange={() => setChosen(EVERYONE)} />
                    <Devices size={20} aria-hidden />
                    <span><strong>Tous les PC</strong><span className="muted block">Une copie pour chacun</span></span>
                  </label>
                )}
              </div>
            </section>
          )}
          {ready && target && current.length + finished.length === 0 && (
            <Empty
              icon={ArrowsLeftRight}
              title="Rien envoyé pour l’instant"
              text={`${canDrop ? "Glisse des fichiers ou des dossiers ici, ou choisis-les avec les boutons." : "Choisis des fichiers ou un dossier avec les boutons."} Si l’autre PC est éteint, l’envoi partira quand il sera de retour.`}
            />
          )}
          {current.length > 0 && (
            <section className="section">
              <header><h2>En cours</h2><span className="muted">{current.length}</span></header>
              {rows(current)}
            </section>
          )}
          {finished.length > 0 && (
            <section className="section">
              <header>
                <h2>Terminés</h2>
                <button type="button" className="link muted end" onClick={() => void gateway.clearTransfers().catch(fail)}>Vider la liste</button>
              </header>
              {rows(finished)}
            </section>
          )}
        </div>
      </div>
    </>
  );
}

function remaining(seconds: number): string {
  if (seconds < 60) return `encore ${Math.max(1, Math.round(seconds))} s`;
  if (seconds < 3600) return `encore ${Math.round(seconds / 60)} min`;
  return `encore ${Math.floor(seconds / 3600)} h ${Math.round((seconds % 3600) / 60)} min`;
}

function describe(t: Transfer, online: boolean): string {
  const sent = t.direction === "sent";
  const content = `${t.files > 1 ? `${t.files.toLocaleString("fr-FR")} fichiers, ` : ""}${fileSize(t.size)}`;
  if (t.active) {
    const parts = [`${sent ? "Vers" : "De"} ${t.peer.name}`, `${fileSize(t.done)} sur ${fileSize(t.size)}`];
    if (t.bytesPerSecond > 0) parts.push(`${fileSize(t.bytesPerSecond)}/s`, remaining((t.size - t.done) / t.bytesPerSecond));
    return parts.join(", ");
  }
  const when = t.finishedAt ? `, ${relativeTime(t.finishedAt)}` : "";
  switch (t.state) {
    case "waiting":
      if (!sent) return `En pause, reprend dès que ${t.peer.name} est joignable`;
      return `${content}. ${online ? `Connexion à ${t.peer.name}` : `Partira dès que ${t.peer.name} sera joignable`}`;
    case "done":
      return `${sent ? "Envoyé à" : "Reçu de"} ${t.peer.name}${when}, ${content}`;
    case "cancelled":
      return `${t.error ?? "Annulé"}${when}`;
    case "failed":
      return `${t.error ?? "Échec"}${when}`;
  }
}

interface RowProps {
  transfer: Transfer;
  online: boolean;
  onError: (error: unknown) => void;
}

function TransferRow({ transfer: t, online, onError }: RowProps) {
  const Direction = t.direction === "sent" ? ArrowUp : ArrowDown;
  const run = (action: (id: string) => Promise<void>) => () => void action(t.id).catch(onError);
  return (
    <div className="row">
      <Direction size={20} aria-label={t.direction === "sent" ? "Envoi" : "Réception"} />
      <div className="grow transfer">
        <strong>{t.title}</strong>
        {t.active && <Progress value={t.size > 0 ? t.done / t.size : null} label={t.title} />}
        <div className={t.state === "failed" ? "transfer-error" : "muted"}>{describe(t, online)}</div>
      </div>
      {t.state === "waiting" && <IconButton label={`Annuler ${t.title}`} icon={X} onClick={run(gateway.cancelTransfer)} />}
      {t.state === "done" && <IconButton label={`Montrer ${t.title} dans son dossier`} icon={FolderOpen} onClick={run(gateway.showTransfer)} />}
      {t.direction === "sent" && (t.state === "failed" || t.state === "cancelled") && (
        <Button icon={ArrowCounterClockwise} onClick={run(gateway.retryTransfer)}>Renvoyer</Button>
      )}
    </div>
  );
}
