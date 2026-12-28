import { useState, type ReactNode } from "react";
import { ArrowCounterClockwise, ArrowSquareOut, FolderOpen, X } from "@phosphor-icons/react";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { gateway } from "../../data/gateway";
import { settingsKey, useFonts, useSettings, useSpeech } from "../../data/hooks";
import { openUrl } from "@tauri-apps/plugin-opener";
import { formatLabel, platformLabel, sectionLabel, styleLabel } from "../../domain/labels";
import type { Quality, Settings } from "../../domain/types";
import { LANGUAGES, languageName } from "../../domain/languages";
import { ModelNotice } from "../speech/ModelNotice";
import { Button, DraftArea, Hint, Input, Select } from "../../ui/controls";
import { LoadError, SkeletonRows, useToast } from "../../ui/feedback";
import { DEFAULTS, ZOOM, setPreferences, usePreferences, type Theme } from "../../ui/preferences";
import { FontPicker } from "./FontPicker";

const themeLabel: Record<Theme, string> = { system: "Comme le système", light: "Clair", dark: "Sombre" };
const qualityLabel: Record<Quality, string> = { light: "Fichier léger", standard: "Équilibrée", high: "Maximale" };
const fpsLabel = { "24": "24, cinéma", "25": "25", "30": "30, réseaux sociaux", "60": "60, très fluide" };

export function SettingsView() {
  const { data, isError, error, refetch } = useSettings();
  return (
    <>
      <header className="view-head"><h1>Paramètres</h1></header>
      <div className="view-body">
        <div className="column">
          <Appearance />
          <NewContents />
          {isError && <LoadError error={error} retry={() => void refetch()} />}
          {!data && !isError && <SkeletonRows count={6} />}
          {data && <ThisComputer settings={data} />}
          <About />
        </div>
      </div>
    </>
  );
}

function Line({ title, text, note, children }: { title: string; /** Derrière le point d’interrogation. */ text?: string; /** Toujours visible. */ note?: string; children: ReactNode }) {
  return (
    <div className="row setting">
      <div className="grow">
        <strong className="hinted">{title}{text && <Hint>{text}</Hint>}</strong>
        {note && <div className="muted">{note}</div>}
      </div>
      <div className="setting-control">{children}</div>
    </div>
  );
}

function Check({ title, text, checked, onChange }: { title: string; text: string; checked: boolean; onChange: (checked: boolean) => void }) {
  return (
    <label className="row setting">
      <span className="grow">
        <strong className="hinted">{title}<Hint>{text}</Hint></strong>
      </span>
      <input type="checkbox" checked={checked} onChange={(e) => onChange(e.target.checked)} />
    </label>
  );
}

function Appearance() {
  const { theme, font, zoom, calm } = usePreferences();
  useFonts();
  const [picking, setPicking] = useState(false);
  const changed = theme !== DEFAULTS.theme || font !== null || zoom !== 1 || calm;
  return (
    <section className="section">
      <header>
        <h2>Apparence</h2>
        {changed && (
          <button type="button" className="link muted end" onClick={() => setPreferences({ theme: DEFAULTS.theme, font: null, zoom: 1, calm: false })}>
            Rétablir
          </button>
        )}
      </header>
      <Line title="Thème"><Select label="Thème" hideLabel value={theme} options={themeLabel} onChange={(value) => setPreferences({ theme: value })} /></Line>
      <Line title="Taille du texte" text="Les boutons et les icônes suivent. Raccourcis : Ctrl et + ou −, Ctrl + 0.">
        <div className="stepper" role="group" aria-label="Taille du texte">
          <Button aria-label="Réduire le texte" disabled={zoom <= ZOOM.min} onClick={() => setPreferences({ zoom: zoom - ZOOM.step })}>−</Button>
          <output>{Math.round(zoom * 100)} %</output>
          <Button aria-label="Agrandir le texte" disabled={zoom >= ZOOM.max} onClick={() => setPreferences({ zoom: zoom + ZOOM.step })}>+</Button>
        </div>
      </Line>
      <Line title="Police" text="N’importe quelle police installée sur ce PC.">
        <Button onClick={() => setPicking(true)}>{font ?? "Police de Régie"}</Button>
      </Line>
      <Check title="Réduire les animations" text="Les éléments changent sans mouvement." checked={calm} onChange={(value) => setPreferences({ calm: value })} />
      {picking && <FontPicker value={font} onChoose={(value) => setPreferences({ font: value })} onClose={() => setPicking(false)} />}
    </section>
  );
}

function NewContents() {
  const { startPage, platform, format, style } = usePreferences();
  return (
    <section className="section">
      <header><h2>Habitudes</h2></header>
      <Line title="Écran d’ouverture"><Select label="Écran d’ouverture" hideLabel value={startPage} options={sectionLabel} onChange={(value) => setPreferences({ startPage: value })} /></Line>
      <Line title="Plateforme des nouveaux contenus"><Select label="Plateforme" hideLabel value={platform} options={platformLabel} onChange={(value) => setPreferences({ platform: value })} /></Line>
      <Line title="Format des nouveaux contenus"><Select label="Format" hideLabel value={format} options={formatLabel} onChange={(value) => setPreferences({ format: value })} /></Line>
      <Line title="Style visuel des nouveaux contenus"><Select label="Style visuel" hideLabel value={style} options={styleLabel} onChange={(value) => setPreferences({ style: value })} /></Line>
    </section>
  );
}

function ThisComputer({ settings }: { settings: Settings }) {
  const client = useQueryClient();
  const toast = useToast();
  const save = useMutation({
    mutationFn: (patch: Partial<Settings>) => gateway.saveSettings({ ...settings, ...patch }),
    onMutate: (patch) => client.setQueryData(settingsKey, { ...settings, ...patch }),
    onError: (e) => toast({ text: String(e), tone: "error" }),
    onSettled: () => client.invalidateQueries({ queryKey: settingsKey }),
  });
  const choose = async (key: "receivedDir" | "projectsDir") => {
    const folder = await gateway.chooseFolder();
    if (folder) save.mutate({ [key]: folder });
  };
  const speeds = Object.fromEntries([...new Set([110, 130, 150, 170, 190, settings.wordsPerMinute])].sort((a, b) => a - b).map((n) => [n, `${n} mots par minute`]));
  return (
    <>
      <section className="section">
        <header><h2>Vidéo</h2></header>
        <Line title="Vitesse de parole" text="Sert à estimer la durée d’un script et de ses plans. 150 est un débit normal.">
          <Select label="Vitesse de parole" hideLabel value={String(settings.wordsPerMinute)} options={speeds} onChange={(value) => save.mutate({ wordsPerMinute: Number(value) })} />
        </Line>
        <Line title="Images par seconde" text="Pour la vidéo finale. Un brouillon reste à 30.">
          <Select label="Images par seconde" hideLabel value={String(settings.fps) as keyof typeof fpsLabel} options={fpsLabel} onChange={(value) => save.mutate({ fps: Number(value) })} />
        </Line>
        <Line title="Qualité de la vidéo finale" text="Plus elle est haute, plus le fichier est lourd.">
          <Select label="Qualité" hideLabel value={settings.quality} options={qualityLabel} onChange={(value) => save.mutate({ quality: value })} />
        </Line>
      </section>
      <SpeechSettings settings={settings} onChange={save.mutate} />
      <OnlineSettings settings={settings} onChange={save.mutate} />
      <section className="section">
        <header><h2>Dossiers</h2></header>
        <Folder title="Fichiers reçus" path={settings.receivedPath} custom={settings.receivedDir !== null} onChoose={() => void choose("receivedDir")} onReset={() => save.mutate({ receivedDir: null })} />
        <Folder title="Dossiers des nouvelles vidéos" path={settings.projectsPath} custom={settings.projectsDir !== null} onChoose={() => void choose("projectsDir")} onReset={() => save.mutate({ projectsDir: null })} />
      </section>
      <section className="section">
        <header><h2>Sur ce PC</h2></header>
        <Check title="Rester active en arrière-plan" text="Régie démarre avec ta session et continue à synchroniser quand tu fermes la fenêtre." checked={settings.background} onChange={(background) => save.mutate({ background })} />
        <Check title="Notifications" text="Prévenir quand un fichier arrive ou qu’une vidéo est prête, fenêtre fermée." checked={settings.notifications} onChange={(notifications) => save.mutate({ notifications })} />
      </section>
    </>
  );
}

function SpeechSettings({ settings, onChange }: { settings: Settings; onChange: (patch: Partial<Settings>) => void }) {
  const { data: speech } = useSpeech();
  const { speechLanguages: spoken } = settings;
  const others = LANGUAGES.filter(({ code }) => !spoken.includes(code));
  return (
    <section className="section">
      <header><h2>Transcription</h2>{speech?.installed && <span className="muted end">Modèle installé</span>}</header>
      <ModelNotice />
      <Line title="Langues que tu parles" text={spoken.length === 0 ? "Toutes. En choisir quelques-unes évite les erreurs." : "Régie reconnaît laquelle tu utilises. Marque une pause pour en changer."}>
        <div className="chips">
          {spoken.map((code) => (
            <button key={code} type="button" className="chip" title={`Retirer ${languageName(code)}`} onClick={() => onChange({ speechLanguages: spoken.filter((c) => c !== code) })}>
              {languageName(code)} <X size={12} aria-hidden />
            </button>
          ))}
          <Select label="Ajouter une langue" hideLabel value="" options={{ "": "Ajouter une langue", ...Object.fromEntries(others.map(({ code, name }) => [code, name])) }} onChange={(code) => code && onChange({ speechLanguages: [...spoken, code] })} />
        </div>
      </Line>
      <div className="setting-wide">
        <DraftArea label="Mots à bien écrire" value={settings.vocabulary} maxLength={600} placeholder="Docker, index SQL, noms de personnes ou de marques" onSave={(vocabulary) => onChange({ vocabulary })} />
      </div>
    </section>
  );
}

/** Accès gratuits, gardés sur ce PC seulement. */
function OnlineSettings({ settings, onChange }: { settings: Settings; onChange: (patch: Partial<Settings>) => void }) {
  const client = useQueryClient();
  const toast = useToast();
  const [email, setEmail] = useState("");
  const [key, setKey] = useState("");
  const register = useMutation({
    mutationFn: () => gateway.registerOnline(email),
    onSuccess: () => {
      setEmail("");
      toast({ text: "Accès créé. Ouvre l’e-mail d’Openverse et clique sur son lien pour l’activer." });
      void client.invalidateQueries({ queryKey: settingsKey });
    },
    onError: (e) => toast({ text: String(e), tone: "error" }),
  });
  const page = "https://pixabay.com/api/docs/";
  return (
    <section className="section">
      <header><h2>Recherche en ligne</h2></header>
      <Line title="Sons et images, Openverse" note={settings.openverseId ? "Accès créé" : "10 recherches par jour"} text={settings.openverseId ? "Accès créé. Il marche dès que tu as cliqué sur le lien reçu par e-mail." : "Marche sans rien faire, avec 10 recherches par jour. Pour en avoir plus, crée un accès gratuit : ton adresse est envoyée à Openverse, qui t’écrit pour la vérifier."}>
        {settings.openverseId ? (
          <Button onClick={() => onChange({ openverseId: "", openverseSecret: "" })}>Retirer</Button>
        ) : (
          <form className="inline-form" onSubmit={(e) => {
            e.preventDefault();
            register.mutate();
          }}>
            <Input label="Ton adresse e-mail" hideLabel type="email" required placeholder="Ton adresse e-mail" value={email} onChange={(e) => setEmail(e.target.value)} />
            <Button type="submit" disabled={!email.trim() || register.isPending}>{register.isPending ? "Demande en cours" : "Créer mon accès"}</Button>
          </form>
        )}
      </Line>
      <Line title="Images et vidéos, Pixabay" note={settings.pixabayKey ? "Clé enregistrée" : undefined} text={settings.pixabayKey ? "Clé enregistrée sur ce PC." : "Crée un compte gratuit sur Pixabay, puis copie ici la clé affichée sur leur page."}>
        {settings.pixabayKey ? (
          <Button onClick={() => onChange({ pixabayKey: "" })}>Retirer</Button>
        ) : (
          <>
            <Button icon={ArrowSquareOut} onClick={() => void openUrl(page).catch((e) => toast({ text: String(e), tone: "error" }))}>Ouvrir la page</Button>
            <form className="inline-form" onSubmit={(e) => {
              e.preventDefault();
              onChange({ pixabayKey: key.trim() });
              setKey("");
            }}>
              <Input label="Clé Pixabay" hideLabel type="password" autoComplete="off" placeholder="Clé Pixabay" value={key} onChange={(e) => setKey(e.target.value)} />
              <Button type="submit" disabled={!key.trim()}>Enregistrer</Button>
            </form>
          </>
        )}
      </Line>
    </section>
  );
}

function Folder({ title, path, custom, onChoose, onReset }: { title: string; path: string; custom: boolean; onChoose: () => void; onReset: () => void }) {
  return (
    <Line title={title} note={path}>
      {custom && <Button icon={ArrowCounterClockwise} onClick={onReset}>Remettre le dossier par défaut</Button>}
      <Button icon={FolderOpen} onClick={onChoose}>Choisir un autre dossier</Button>
    </Line>
  );
}

function About() {
  const { data } = useQuery({ queryKey: ["version"], queryFn: gateway.version });
  return <p className="muted">Régie {data}. Tes données restent sur tes PC.</p>;
}
