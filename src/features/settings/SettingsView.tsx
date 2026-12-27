import { useState, type ReactNode } from "react";
import { FolderOpen } from "@phosphor-icons/react";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { gateway } from "../../data/gateway";
import { settingsKey, useFonts, useSettings } from "../../data/hooks";
import { formatLabel, platformLabel, sectionLabel, styleLabel } from "../../domain/labels";
import type { Quality, Settings } from "../../domain/types";
import { Button, Select } from "../../ui/controls";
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

function Line({ title, text, children }: { title: string; text?: string; children: ReactNode }) {
  return (
    <div className="row setting">
      <div className="grow">
        <strong>{title}</strong>
        {text && <div className="muted">{text}</div>}
      </div>
      <div className="setting-control">{children}</div>
    </div>
  );
}

function Check({ title, text, checked, onChange }: { title: string; text: string; checked: boolean; onChange: (checked: boolean) => void }) {
  return (
    <label className="row setting">
      <span className="grow">
        <strong>{title}</strong>
        <span className="muted block">{text}</span>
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

function Folder({ title, path, custom, onChoose, onReset }: { title: string; path: string; custom: boolean; onChoose: () => void; onReset: () => void }) {
  return (
    <Line title={title} text={path}>
      {custom && <Button onClick={onReset}>Par défaut</Button>}
      <Button icon={FolderOpen} onClick={onChoose}>Changer</Button>
    </Line>
  );
}

function About() {
  const { data } = useQuery({ queryKey: ["version"], queryFn: gateway.version });
  return <p className="muted">Régie {data}. Tes données restent sur tes PC.</p>;
}
