import {
  ArrowsClockwise,
  ArrowsLeftRight,
  BookOpen,
  Books,
  CalendarBlank,
  CheckSquare,
  CurrencyCircleDollar,
  Desktop,
  Devices,
  FilmSlate,
  FilmStrip,
  GearSix,
  Moon,
  Repeat,
  Sun,
  type Icon,
} from "@phosphor-icons/react";
import { useJobs, useSyncStatus, useTransfers } from "../data/hooks";
import { relativeTime } from "../domain/dates";
import type { Section, SyncStatus } from "../domain/types";
import { jobLabel, sectionLabel } from "../domain/labels";
import { Progress } from "../ui/controls";
import { PanelToggle } from "../ui/panels";
import { setPreferences, usePreferences, type Theme } from "../ui/preferences";

const ITEMS: [Section, Icon][] = [
  ["production", FilmSlate],
  ["week", CalendarBlank],
  ["contents", FilmStrip],
  ["library", Books],
  ["tasks", CheckSquare],
  ["routines", Repeat],
  ["resources", CurrencyCircleDollar],
  ["transfers", ArrowsLeftRight],
  ["devices", Devices],
  ["guide", BookOpen],
  ["settings", GearSix],
];

const THEMES: Record<Theme, { label: string; icon: Icon; next: Theme }> = {
  system: { label: "Thème du système", icon: Desktop, next: "light" },
  light: { label: "Thème clair", icon: Sun, next: "dark" },
  dark: { label: "Thème sombre", icon: Moon, next: "system" },
};

function syncSummary(status: SyncStatus | undefined): string {
  if (!status) return "Vérification";
  if (status.peers.length === 0) return "Un seul PC";
  const online = status.peers.find((p) => p.online);
  const count = status.peers.filter((p) => p.online).length;
  if (count > 1) return `Relié à ${count} PC`;
  if (online) return `Relié à ${online.name}`;
  const last = status.peers.map((p) => p.syncedAt).filter((d) => d !== null).sort().at(-1);
  return last ? `Hors ligne, à jour ${relativeTime(last)}` : "Autre PC injoignable";
}

export function Sidebar({ section, onChange, narrow }: { section: Section; onChange: (s: Section) => void; narrow: boolean }) {
  const { theme } = usePreferences();
  const { data } = useSyncStatus();
  const jobs = useJobs();
  // L'assemblage est ce qu'on attend le plus.
  const job = jobs.find((j) => j.kind === "render") ?? jobs[0];
  const moving = useTransfers().data?.filter((t) => t.active) ?? [];
  const current = THEMES[theme];
  return (
    <nav className="sidebar" aria-label="Navigation principale">
      <div className="brand">
        <span className="nav-label">Régie</span>
        {!narrow && <PanelToggle panel="menu" />}
      </div>
      <div className="nav">
        {ITEMS.map(([id, Glyph]) => (
          <button
            key={id}
            type="button"
            className="nav-item"
            aria-current={section === id ? "page" : undefined}
            title={sectionLabel[id]}
            onClick={() => onChange(id)}
          >
            <Glyph size={18} aria-hidden />
            <span className="nav-label">{sectionLabel[id]}</span>
          </button>
        ))}
      </div>
      <div className="sidebar-foot">
        {job && (
          <button type="button" className="sync-line job" onClick={() => onChange(job.kind === "model" ? "settings" : "production")}>
            <span className="nav-label">{jobLabel[job.kind]}{jobs.length > 1 && ` et ${jobs.length - 1} autre${jobs.length > 2 ? "s" : ""}`}</span>
            <Progress value={job.progress} label={job.label} />
          </button>
        )}
        {moving.length > 0 && (
          <button type="button" className="sync-line job" onClick={() => onChange("transfers")}>
            <span className="nav-label">{moving[0].direction === "sent" ? "Envoi" : "Réception"}{moving.length > 1 && ` et ${moving.length - 1} autre${moving.length > 2 ? "s" : ""}`}</span>
            <Progress value={moving[0].size > 0 ? moving[0].done / moving[0].size : null} label={moving[0].title} />
          </button>
        )}
        <button type="button" className="sync-line" onClick={() => onChange("devices")} title={syncSummary(data)}>
          <ArrowsClockwise size={18} aria-hidden />
          <span className="nav-label">{syncSummary(data)}</span>
        </button>
        <button type="button" className="sync-line" onClick={() => setPreferences({ theme: current.next })} title={`${current.label}, changer`}>
          <current.icon size={18} aria-hidden />
          <span className="nav-label">{current.label}</span>
        </button>
      </div>
    </nav>
  );
}
