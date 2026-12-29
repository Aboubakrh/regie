import { useCallback, useEffect, useState } from "react";
import { QrCode, WifiSlash } from "@phosphor-icons/react";
import { useLiveUpdates } from "../data/hooks";
import { Tooltips } from "../ui/Tooltips";
import { Empty, SkeletonRows, useToast } from "../ui/feedback";
import { closedReason, useLink } from "./link";
import { Home } from "./Home";
import { VideoScreen } from "./VideoScreen";

export function PhoneApp() {
  const link = useLink();
  if (link === "joining") return <div className="phone-body"><SkeletonRows count={5} /></div>;
  if (link === "closed") return <div className="phone-body"><Empty icon={QrCode} title="Relie ce téléphone" text={closedReason()} /></div>;
  return (
    <>
      {link === "lost" && <p className="lost" role="status"><WifiSlash size={16} aria-hidden /> Ton PC ne répond pas, nouvel essai en cours</p>}
      <Screens />
      <Tooltips />
    </>
  );
}

const opened = (): string | null => window.history.state?.video ?? null;

function Screens() {
  const toast = useToast();
  useLiveUpdates(useCallback((text: string) => toast({ text }), [toast]));
  const [video, setVideo] = useState(opened);
  useEffect(() => {
    // Le bouton « retour » du téléphone ramène à la liste.
    const back = () => setVideo(opened());
    window.addEventListener("popstate", back);
    return () => window.removeEventListener("popstate", back);
  }, []);
  const open = (id: string) => {
    window.history.pushState({ video: id }, "");
    setVideo(id);
  };
  const close = () => {
    window.history.replaceState(null, "");
    setVideo(null);
  };
  return video ? <VideoScreen key={video} id={video} onClose={close} /> : <Home onOpen={open} />;
}
