import { useEffect, useRef, useState } from "react";
import { ArrowsClockwise, Copy, DeviceMobile, LinkBreak, QrCode } from "@phosphor-icons/react";
import { gateway } from "../../data/gateway";
import { usePhones } from "../../data/hooks";
import { relativeTime } from "../../domain/dates";
import type { PhoneInvitation } from "../../domain/types";
import { Button, Hint, IconButton } from "../../ui/controls";
import { Dialog } from "../../ui/Dialog";
import { Skeleton, useToast } from "../../ui/feedback";

const VALID = 180_000;

/** Téléphones qui ouvrent Régie dans leur navigateur, sur le même Wi-Fi. */
export function Phones() {
  const { data: phones = [] } = usePhones();
  const [inviting, setInviting] = useState(false);
  const toast = useToast();
  const drop = (id: string, name: string) =>
    gateway.dropPhone(id).then(() => toast({ text: `${name} n’a plus accès` }), (e) => toast({ text: String(e), tone: "error" }));
  return (
    <section className="section">
      <header>
        <h2>Téléphones<Hint>Écris, monte et exporte depuis ton téléphone ou ta tablette. Rien à installer : vise le code avec l’appareil photo. Ce PC garde les vidéos et fait l’export, il doit donc rester allumé avec Régie ouvert, sur le même Wi-Fi.</Hint></h2>
      </header>
      {phones.map((p) => (
        <div className="row" key={p.id}>
          <DeviceMobile size={22} aria-hidden />
          <div className="grow">
            <strong>{p.name}</strong>
            <div className="muted">Vu {relativeTime(p.seenAt)}</div>
          </div>
          <IconButton label={`Retirer ${p.name}`} icon={LinkBreak} onClick={() => void drop(p.id, p.name)} />
        </div>
      ))}
      <div className="row">
        <span className="grow muted">{phones.length === 0 && "Aucun téléphone relié"}</span>
        <Button variant="primary" icon={QrCode} onClick={() => setInviting(true)}>Relier un téléphone</Button>
      </div>
      {inviting && <Invite count={phones.length} onClose={() => setInviting(false)} />}
    </section>
  );
}

function Invite({ count, onClose }: { count: number; onClose: () => void }) {
  const [invitation, setInvitation] = useState<PhoneInvitation | null>(null);
  const [state, setState] = useState<"loading" | "shown" | "expired" | { error: string }>("loading");
  const toast = useToast();
  const [initial] = useState(count);
  const timer = useRef(0);
  const show = () => {
    window.clearTimeout(timer.current);
    setState("loading");
    gateway.invitePhone().then(
      (made) => {
        setInvitation(made);
        setState("shown");
        timer.current = window.setTimeout(() => setState("expired"), VALID);
      },
      (e) => setState({ error: String(e) }),
    );
  };
  useEffect(() => {
    show();
    return () => {
      window.clearTimeout(timer.current);
      void gateway.closePhoneInvitation();
    };
  }, []);
  useEffect(() => {
    if (count <= initial) return;
    toast({ text: "Téléphone relié" });
    onClose();
  }, [count, initial, onClose, toast]);
  const copy = (text: string) => navigator.clipboard.writeText(text).then(() => toast({ text: "Copié" }), () => {});
  const expired = state === "expired";
  return (
    <Dialog title="Relier un téléphone" onClose={onClose}>
      <div className="form invite">
        <p>Vise ce code avec l’appareil photo du téléphone, puis ouvre le lien. Le téléphone doit être sur le même Wi-Fi que ce PC.</p>
        {typeof state === "object" ? (
          <p className="form-error" role="alert">{state.error}</p>
        ) : invitation ? (
          <div className={`qr ${expired ? "expired" : ""}`}>
            <svg viewBox={`-4 -4 ${invitation.size + 8} ${invitation.size + 8}`} role="img" aria-label="Code QR à viser avec le téléphone" shapeRendering="crispEdges">
              <rect x={-4} y={-4} width="100%" height="100%" fill="#fff" />
              <path d={invitation.path} fill="#000" />
            </svg>
            {expired && <Button variant="primary" icon={ArrowsClockwise} onClick={show}>Nouveau code</Button>}
          </div>
        ) : (
          <div className="qr"><Skeleton height={240} width={240} /></div>
        )}
        {invitation && <p className="muted">Ce code sert une seule fois, pendant 3 minutes. Ne le partage pas.</p>}
        {invitation && (
          <details className="fine" open={invitation.firewall !== null}>
            <summary>Le téléphone n’ouvre pas la page ?</summary>
            <p className="muted">Vérifie qu’il est sur le Wi-Fi de ce PC, et pas en 4G ou 5G. Un Wi-Fi « invité » empêche souvent les appareils de se voir.</p>
            {invitation.firewall ? (
              <>
                <p className="muted">Le pare-feu de ce PC est actif et peut bloquer le téléphone. Lance cette commande une seule fois dans un terminal pour laisser passer Régie, sur ton réseau seulement :</p>
                <div className="command">
                  <code>{invitation.firewall}</code>
                  <IconButton label="Copier la commande" icon={Copy} onClick={() => void copy(invitation.firewall!)} />
                </div>
              </>
            ) : (
              <p className="muted">Si Windows demande d’autoriser Régie sur le réseau, accepte pour les réseaux privés.</p>
            )}
          </details>
        )}
      </div>
    </Dialog>
  );
}
