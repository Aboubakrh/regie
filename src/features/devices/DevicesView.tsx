import { useEffect, useState, type FormEvent } from "react";
import { ArrowsClockwise, Desktop, LinkBreak, WifiSlash } from "@phosphor-icons/react";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { gateway } from "../../data/gateway";
import { useSyncStatus } from "../../data/hooks";
import { relativeTime } from "../../domain/dates";
import type { Device, PeerStatus, SyncStatus } from "../../domain/types";
import { Button, DraftArea, IconButton, Input } from "../../ui/controls";
import { Dialog } from "../../ui/Dialog";
import { LoadError, Skeleton, SkeletonRows, useToast } from "../../ui/feedback";

/** `target` est l'identifiant d'un PC détecté, ou `null` pour saisir l'adresse. */
type Modal = { type: "show-code" } | { type: "enter-code"; target: Device | null } | { type: "forget"; peer: PeerStatus };

export function DevicesView() {
  const { data, isError, error, refetch } = useSyncStatus();
  const [modal, setModal] = useState<Modal | null>(null);
  const close = () => setModal(null);
  const sync = useMutation({ mutationFn: gateway.syncNow });

  return (
    <>
      <header className="view-head">
        <h1>Appareils</h1>
        <div className="end">
          <Button icon={ArrowsClockwise} disabled={!data?.peers.length || sync.isPending} onClick={() => sync.mutate()}>
            {sync.isPending ? "Synchronisation" : "Synchroniser"}
          </Button>
        </div>
      </header>
      <div className="view-body">
        <div className="column">
          {isError && <LoadError error={error} retry={() => void refetch()} />}
          {!data && !isError && <SkeletonRows count={3} />}
          {data && (
            <>
              <ThisDevice status={data} onShowCode={() => setModal({ type: "show-code" })} />
              <Peers peers={data.peers} onForget={(peer) => setModal({ type: "forget", peer })} />
              <Nearby status={data} onPair={(target) => setModal({ type: "enter-code", target })} />
            </>
          )}
        </div>
      </div>
      {modal?.type === "show-code" && <ShowCode peerCount={data?.peers.length ?? 0} onClose={close} />}
      {modal?.type === "enter-code" && <EnterCode target={modal.target} onClose={close} />}
      {modal?.type === "forget" && <Forget peer={modal.peer} onClose={close} />}
    </>
  );
}

function ThisDevice({ status, onShowCode }: { status: SyncStatus; onShowCode: () => void }) {
  const toast = useToast();
  const rename = (name: string) => {
    gateway.rename(name).catch((e) => toast({ text: String(e), tone: "error" }));
  };
  return (
    <section className="section">
      <header><h2>Ce PC</h2></header>
      <div className="row">
        <Desktop size={22} aria-hidden />
        <div className="grow">
          <DraftArea label="Nom de ce PC" hideLabel singleLine maxLength={40} value={status.device.name} onSave={rename} />
          <div className="muted">{status.address ? `Adresse ${status.address}` : "Aucun réseau"}</div>
        </div>
        <Button onClick={onShowCode}>Afficher un code</Button>
      </div>
      <BackgroundChoice />
    </section>
  );
}

function BackgroundChoice() {
  const toast = useToast();
  const client = useQueryClient();
  const key = ["background"];
  const { data } = useQuery({ queryKey: key, queryFn: gateway.runsInBackground });
  const change = useMutation({
    mutationFn: gateway.setBackground,
    onError: (e) => toast({ text: String(e), tone: "error" }),
    onSettled: () => client.invalidateQueries({ queryKey: key }),
  });
  if (data === undefined) return <SkeletonRows count={1} />;
  return (
    <label className="row">
      <input type="checkbox" checked={change.isPending ? change.variables : data} disabled={change.isPending} onChange={(e) => change.mutate(e.target.checked)} />
      <span className="grow">
        <strong>Rester active en arrière-plan</strong>
        <span className="muted block">Régie démarre avec ta session et continue à synchroniser quand tu fermes la fenêtre.</span>
      </span>
    </label>
  );
}

function Peers({ peers, onForget }: { peers: PeerStatus[]; onForget: (peer: PeerStatus) => void }) {
  if (peers.length === 0) return null;
  return (
    <section className="section">
      <header><h2>PC associés</h2></header>
      {peers.map((p) => (
        <div className="row" key={p.id}>
          {p.online ? <Desktop size={22} aria-hidden /> : <WifiSlash size={22} aria-hidden />}
          <div className="grow">
            <strong>{p.name}</strong>
            <div className="muted">
              {p.online ? "Relié" : (p.error ?? "Recherche en cours")}
              {p.syncedAt && `, à jour ${relativeTime(p.syncedAt)}`}
            </div>
          </div>
          <IconButton label={`Dissocier ${p.name}`} icon={LinkBreak} onClick={() => onForget(p)} />
        </div>
      ))}
    </section>
  );
}

function Nearby({ status, onPair }: { status: SyncStatus; onPair: (target: Device | null) => void }) {
  return (
    <section className="section">
      <header><h2>Sur le réseau</h2></header>
      {status.nearby.map((d) => (
        <div className="row" key={d.id}>
          <Desktop size={22} aria-hidden />
          <strong className="grow">{d.name}</strong>
          <Button variant="primary" onClick={() => onPair(d)}>Associer</Button>
        </div>
      ))}
      <div className="row">
        <span className="grow muted">
          {status.nearby.length > 0
            ? "Ton PC n’est pas dans la liste ?"
            : status.discovery
              ? "Ouvre Régie sur ton autre PC, sur le même réseau. Il apparaîtra ici tout seul."
              : "La recherche automatique est indisponible sur ce réseau."}
        </span>
        <Button onClick={() => onPair(null)}>Saisir une adresse</Button>
      </div>
    </section>
  );
}

function ShowCode({ peerCount, onClose }: { peerCount: number; onClose: () => void }) {
  const [code, setCode] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [initialCount] = useState(peerCount);
  const toast = useToast();
  useEffect(() => {
    let active = true;
    gateway.openPairing().then(
      (value) => active && setCode(value),
      (e) => active && setError(String(e)),
    );
    return () => {
      active = false;
    };
  }, []);
  const close = () => {
    void gateway.closePairing();
    onClose();
  };
  useEffect(() => {
    if (peerCount > initialCount) {
      toast({ text: "Les deux PC sont associés" });
      onClose();
    }
  }, [peerCount, initialCount, onClose, toast]);
  return (
    <Dialog title="Associer un autre PC" onClose={close}>
      <div className="form">
        <p>Sur l’autre PC, ouvre Appareils, choisis ce PC puis saisis ce code.</p>
        {error ? (
          <p className="form-error">{error}</p>
        ) : code ? (
          <div className="code" role="img" aria-label={`Code ${code.split("").join(" ")}`}>
            {code.split("").map((digit, i) => <span key={i}>{digit}</span>)}
          </div>
        ) : (
          <Skeleton height={54} width={294} />
        )}
        <p className="muted">Valable 3 minutes, tant que cette fenêtre reste ouverte.</p>
      </div>
    </Dialog>
  );
}

function EnterCode({ target, onClose }: { target: Device | null; onClose: () => void }) {
  const client = useQueryClient();
  const toast = useToast();
  const [address, setAddress] = useState("");
  const [code, setCode] = useState("");
  const pair = useMutation({
    mutationFn: () => gateway.pair(target?.id ?? address, code),
    onSuccess: (device) => {
      toast({ text: `${device.name} est associé` });
      void client.invalidateQueries({ queryKey: ["sync"] });
      onClose();
    },
  });
  const submit = (e: FormEvent) => {
    e.preventDefault();
    pair.mutate();
  };
  return (
    <Dialog title={target ? `Associer ${target.name}` : "Associer par adresse"} onClose={onClose}>
      <form className="form" onSubmit={submit}>
        <p>Sur l’autre PC, ouvre Appareils puis « Afficher un code ».</p>
        {!target && (
          <Input label="Adresse de l’autre PC" required placeholder="192.168.1.20:47615" value={address} onChange={(e) => setAddress(e.target.value)} />
        )}
        <div className="code-input">
          <Input
            label="Code à 6 chiffres"
            inputMode="numeric"
            autoComplete="off"
            maxLength={6}
            value={code}
            onChange={(e) => setCode(e.target.value.replace(/\D/g, ""))}
          />
        </div>
        {pair.isError && <p className="form-error">{String(pair.error)}</p>}
        <div className="form-actions">
          <Button onClick={onClose}>Annuler</Button>
          <Button variant="primary" type="submit" disabled={code.length !== 6 || pair.isPending}>
            {pair.isPending ? "Association" : "Associer"}
          </Button>
        </div>
      </form>
    </Dialog>
  );
}

function Forget({ peer, onClose }: { peer: PeerStatus; onClose: () => void }) {
  const forget = useMutation({ mutationFn: () => gateway.forget(peer.id), onSuccess: onClose });
  return (
    <Dialog title={`Dissocier ${peer.name} ?`} onClose={onClose}>
      <div className="form">
        <p>Les deux PC gardent leurs données, mais ne les échangent plus. Il faudra un nouveau code pour les relier.</p>
        {forget.isError && <p className="form-error">{String(forget.error)}</p>}
        <div className="form-actions">
          <Button onClick={onClose}>Annuler</Button>
          <Button variant="danger" disabled={forget.isPending} onClick={() => forget.mutate()}>Dissocier</Button>
        </div>
      </div>
    </Dialog>
  );
}
