import { useCallback, useEffect, useState, type CSSProperties } from "react";
import { useLiveUpdates } from "../data/hooks";
import { ContentEditor, type EditorTab } from "../features/content/ContentEditor";
import { ContentsView } from "../features/content/ContentsView";
import { NewContentDialog } from "../features/content/NewContentDialog";
import { DevicesView } from "../features/devices/DevicesView";
import { GuideView } from "../features/guide/GuideView";
import { ProductionView } from "../features/production/ProductionView";
import { ResourcesView } from "../features/resources/ResourcesView";
import { RoutinesView } from "../features/routines/RoutinesView";
import { ScreenStatus } from "../features/screen/ScreenStatus";
import { SettingsView } from "../features/settings/SettingsView";
import { ShelfView } from "../features/shelf/ShelfView";
import { TasksView } from "../features/tasks/TasksView";
import { TransfersView } from "../features/transfers/TransfersView";
import { WeekView } from "../features/week/WeekView";
import { useToast } from "../ui/feedback";
import { Tooltips } from "../ui/Tooltips";
import { Splitter, useMedia, usePanel } from "../ui/panels";
import { startPage } from "../ui/preferences";
import type { Section } from "../domain/types";
import { Sidebar } from "./Sidebar";

export function App() {
  const toast = useToast();
  const menu = usePanel("nav");
  // Petite fenêtre ou grand texte : le menu se réduit à ses icônes.
  const narrow = useMedia("(max-width: 940px)");
  const compact = narrow || !menu.open;
  useLiveUpdates(useCallback((text) => toast({ text }), [toast]));
  const [section, setSection] = useState<Section>(startPage);
  const [contentId, setContentId] = useState<string | null>(null);
  const [tab, setTab] = useState<EditorTab>("text");
  /** Date préremplie, "" sans date, `null` quand la fenêtre est fermée. */
  const [newContent, setNewContent] = useState<string | null>(null);

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "n") {
        e.preventDefault();
        setNewContent((current) => current ?? "");
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, []);

  const go = (next: Section) => {
    setContentId(null);
    setSection(next);
  };
  const openIn = (next: EditorTab) => (id: string) => {
    setTab(next);
    setContentId(id);
  };
  const openText = openIn("text");
  const create = (date = "") => setNewContent(date);

  return (
    <div className={`shell ${compact ? "compact" : ""}`} style={{ "--nav": `${menu.size}px` } as CSSProperties}>
      <Sidebar section={section} onChange={go} narrow={narrow} />
      {!compact && <Splitter panel="nav" />}
      <main className="view">
        {contentId ? (
          <ContentEditor key={contentId} id={contentId} tab={tab} onTab={setTab} onOpen={openText} onBack={() => setContentId(null)} />
        ) : (
          {
            production: <ProductionView onOpen={openIn("atelier")} onCreate={create} />,
            week: <WeekView onOpen={openText} onCreate={create} />,
            contents: <ContentsView onOpen={openText} onCreate={create} />,
            library: <ShelfView />,
            tasks: <TasksView />,
            routines: <RoutinesView />,
            resources: <ResourcesView />,
            transfers: <TransfersView onPair={() => go("devices")} />,
            devices: <DevicesView />,
            guide: <GuideView />,
            settings: <SettingsView />,
          }[section]
        )}
      </main>
      <ScreenStatus />
      <Tooltips />
      {newContent !== null && (
        <NewContentDialog
          date={newContent}
          onClose={() => setNewContent(null)}
          onCreated={(id) => {
            setNewContent(null);
            openText(id);
          }}
        />
      )}
    </div>
  );
}
