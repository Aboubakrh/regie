import { useState, type CSSProperties } from "react";
import { ArrowLeft, Article, BookOpen, Copy, Export, FilmStrip, FolderSimple, Microphone, PaintBrush, Plus, Quotes, SlidersHorizontal, Trash, type Icon } from "@phosphor-icons/react";
import { useJobs, useRecords, useSave, useScriptStats } from "../../data/hooks";
import { DERIVATIONS, STATUSES, formatLabel, platformLabel, statusLabel, styleLabel } from "../../domain/labels";
import type { Content, Status } from "../../domain/types";
import { Button, DraftArea, IconButton, Select, Tabs } from "../../ui/controls";
import { DateInput } from "../../ui/DateInput";
import { Empty, LoadError, SkeletonRows, useToast } from "../../ui/feedback";
import { PanelToggle, Splitter, usePanel } from "../../ui/panels";
import { Atelier, type Page } from "../atelier/Atelier";
import { ExportDialog } from "../atelier/ExportDialog";
import { DictationDialog } from "../speech/DictationDialog";
import { FolderDialog } from "../folders/Folders";
import { Reader } from "../reader/Reader";
import { usePatch } from "../usePatch";
import { useUndoableRemove } from "../useUndoableRemove";

export type EditorTab = "text" | Page;
const TABS: Record<EditorTab, string> = { text: "Texte", atelier: "Montage", speech: "Paroles", image: "Image", sound: "Son" };
const TAB_ICONS: Record<EditorTab, Icon> = { text: Article, atelier: FilmStrip, speech: Quotes, image: PaintBrush, sound: SlidersHorizontal };

interface Props {
  id: string;
  tab: EditorTab;
  onTab: (tab: EditorTab) => void;
  onOpen: (id: string) => void;
  onBack: () => void;
}

export function ContentEditor({ id, tab, onTab, onOpen, onBack }: Props) {
  const { data, isError, error, refetch } = useRecords("content");
  const scriptStats = useScriptStats();
  const [reading, setReading] = useState<"read" | "record" | null>(null);
  const [dictating, setDictating] = useState(false);
  const [asked, setAsked] = useState<{ id: string } | null>(null);
  const [filing, setFiling] = useState(false);
  const details = usePanel("details");
  const patch = usePatch("content");
  const remove = useUndoableRemove("content");
  const content = data?.find((c) => c.id === id);

  if (!content) {
    return (
      <>
        <header className="view-head">
          <IconButton label="Retour" icon={ArrowLeft} onClick={onBack} />
        </header>
        <div className="view-body">
          {isError && <LoadError error={error} retry={() => void refetch()} />}
          {!data && !isError && <SkeletonRows />}
          {data && <Empty icon={FilmStrip} title="Contenu introuvable" text="Il a peut-être été supprimé sur ton autre PC." />}
        </div>
      </>
    );
  }

  const set = (change: Partial<Content>) => patch(id, change);
  const isVideo = content.format === "video";
  const page = isVideo && tab !== "text" ? tab : null;
  const inAtelier = page !== null;
  const setTitle = (title: string) => {
    if (title.trim()) set({ title: title.trim() });
  };
  return (
    <>
      <header className="view-head">
        <IconButton label="Retour" icon={ArrowLeft} onClick={onBack} />
        <h1>{content.title}</h1>
        {isVideo && <Tabs label="Partie du contenu" value={tab} options={TABS} icons={TAB_ICONS} onChange={onTab} />}
        <div className="end">
          {(page === "atelier" || page === "image") && <PanelToggle panel="library" />}
          <PanelToggle panel={inAtelier ? "inspector" : "details"} />
          <Button icon={BookOpen} title="En plein écran, comme un livre ou un prompteur" onClick={() => setReading("read")}>Lire le script</Button>
          {!inAtelier && <Button icon={Microphone} title="Parler au lieu d’écrire" onClick={() => setDictating(true)}>Dicter</Button>}
          {inAtelier ? <ExportButton content={content} onShow={(sceneId) => {
            onTab("atelier");
            setAsked({ id: sceneId });
          }} /> : <CopyCaption content={content} />}
          <IconButton
            label="Supprimer"
            icon={Trash}
            onClick={() => {
              remove(id, content.title);
              onBack();
            }}
          />
        </div>
      </header>
      {page ? <Atelier asked={asked} onShown={() => setAsked(null)} content={content} page={page} onPage={onTab} onRecord={() => setReading("record")} /> : (
      <div className="editor" style={{ "--details": `${details.open ? details.size : 0}px` } as CSSProperties}>
        <div className="editor-main">
          <DraftArea label="Titre" singleLine value={content.title} onSave={setTitle} />
          <DraftArea label="Accroche" singleLine value={content.hook} placeholder="La première phrase, celle qui arrête le pouce" onSave={(hook) => set({ hook })} />
          <DraftArea
            label="Script"
            value={content.script}
            style={{ minHeight: 260 }}
            onSave={(script) => set({ script })}
            aside={(draft) => {
              const { words, duration } = scriptStats(draft);
              return `${words} mots, environ ${duration} à l’oral`;
            }}
          />
          <DraftArea label="Légende" value={content.caption} style={{ minHeight: 80 }} onSave={(caption) => set({ caption })} />
          <DraftArea label="Hashtags" singleLine value={content.hashtags} placeholder="#programmation #dev" onSave={(hashtags) => set({ hashtags })} />
          <DraftArea label="Notes" value={content.notes} style={{ minHeight: 60 }} onSave={(notes) => set({ notes })} />
        </div>
        {details.open && <Splitter panel="details" />}
        {details.open && <aside className="editor-side">
          <Stages value={content.status} onChange={(status) => set({ status })} />
          <DateInput label="Date prévue" value={content.scheduledFor} onChange={(scheduledFor) => set({ scheduledFor })} />
          <div className="field">
            <span className="legend">Dossier</span>
            <Button worded icon={FolderSimple} onClick={() => setFiling(true)}><span className="ellipsis">{content.folder || "Aucun"}</span></Button>
          </div>
          <Select label="Plateforme" value={content.platform} options={platformLabel} onChange={(platform) => set({ platform })} />
          <Select label="Format" value={content.format} options={formatLabel} onChange={(format) => set({ format })} />
          <Select label="Style visuel" value={content.style} options={styleLabel} onChange={(style) => set({ style })} />
          <Versions content={content} all={data!} onOpen={onOpen} />
        </aside>}
      </div>
      )}
      {filing && <FolderDialog kind="content" items={data!} moved={[content]} onClose={() => setFiling(false)} />}
      {dictating && <DictationDialog contentId={id} onClose={() => setDictating(false)} />}
      {reading && <Reader content={content} recording={reading === "record"} onClose={() => setReading(null)} />}
    </>
  );
}

function ExportButton({ content, onShow }: { content: Content; onShow: (sceneId: string) => void }) {
  const [open, setOpen] = useState(false);
  const { data: scenes } = useRecords("scene");
  const busy = useJobs().some((j) => j.kind === "render" && j.contentId === content.id);
  const empty = !scenes?.some((s) => s.contentId === content.id);
  return (
    <>
      <Button variant="primary" icon={Export} disabled={busy || empty} title={empty ? "Ajoute d’abord un plan" : undefined} onClick={() => setOpen(true)}>{busy ? "Export en cours" : "Exporter"}</Button>
      {open && <ExportDialog content={content} onClose={() => setOpen(false)} onShow={(id) => {
        setOpen(false);
        onShow(id);
      }} />}
    </>
  );
}

function Stages({ value, onChange }: { value: Status; onChange: (status: Status) => void }) {
  return (
    <fieldset className="stages">
      <legend className="legend">Étape</legend>
      {STATUSES.map((status) => (
        <label className="stage" key={status}>
          <input className="sr-only" type="radio" name="status" checked={value === status} onChange={() => onChange(status)} />
          {statusLabel[status]}
        </label>
      ))}
    </fieldset>
  );
}

function CopyCaption({ content }: { content: Content }) {
  const toast = useToast();
  const text = [content.caption, content.hashtags].filter(Boolean).join("\n\n");
  const copy = () =>
    navigator.clipboard.writeText(text).then(
      () => toast({ text: "Légende et hashtags copiés" }),
      () => toast({ text: "Copie impossible", tone: "error" }),
    );
  return (
    <Button icon={Copy} disabled={!text} onClick={() => void copy()}>
      Copier la légende
    </Button>
  );
}

/** Recyclage : une vidéo devient un carrousel, un post ou un fil. */
function Versions({ content, all, onOpen }: { content: Content; all: Content[]; onOpen: (id: string) => void }) {
  const save = useSave("content");
  const toast = useToast();
  const parent = all.find((c) => c.id === content.parentId);
  const children = all.filter((c) => c.parentId === content.id);
  const missing = DERIVATIONS.filter((d) => !children.some((c) => c.platform === d.platform && c.format === d.format));

  if (content.parentId) {
    return (
      <section className="side-block">
        <header><h2>Tiré de</h2></header>
        {parent ? (
          <button type="button" className="link" onClick={() => onOpen(parent.id)}>{parent.title}</button>
        ) : (
          <p className="muted">Le contenu d’origine a été supprimé.</p>
        )}
      </section>
    );
  }
  return (
    <section className="side-block">
      <header><h2>Versions dérivées</h2></header>
      <div className="stack">
        {children.map((c) => (
          <button type="button" className="slot" key={c.id} onClick={() => onOpen(c.id)}>
            <strong>{formatLabel[c.format]} {platformLabel[c.platform]}</strong>
            <small>{statusLabel[c.status]}</small>
          </button>
        ))}
        {missing.map(({ label, platform, format }) => (
          <Button
            key={label}
            worded
            icon={Plus}
            aria-label={`Créer : ${label}`}
            disabled={save.isPending}
            onClick={() => {
              const { title, hook, script, caption, hashtags, style } = content;
              save.mutate(
                { id: null, patch: { title, hook, script, caption, hashtags, style, platform, format, status: "script", parentId: content.id } },
                { onSuccess: () => toast({ text: `${label} créé` }), onError: (e) => toast({ text: String(e), tone: "error" }) },
              );
            }}
          >
            {label}
          </Button>
        ))}
      </div>
    </section>
  );
}
