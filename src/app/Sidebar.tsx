import {
  ArrowsClockwise,
  ArrowsLeftRight,
  CalendarBlank,
  CheckSquare,
  CurrencyCircleDollar,
  Desktop,
  Devices,
  FilmSlate,
  FilmStrip,
  Moon,
  Repeat,
  Sun,
  type Icon,
} from "@phosphor-icons/react";
import { useJobs, useSyncStatus, useTransfers } from "../data/hooks";
import { relativeTime } from "../domain/dates";
import type { SyncStatus } from "../domain/types";
import { jobLabel } from "../domain/labels";
import { Progress } from "../ui/controls";
import { useTheme, type Theme } from "../ui/theme";

export type Section = "production" | "week" | "contents" | "tasks" | "routines" | "resources" | "transfers" | "devices";

const ITEMS: [Section, string, Icon][] = [
  ["production", "Production", FilmSlate],
  ["week", "Semaine", CalendarBlank],
  ["contents", "Contenus", FilmStrip],
  ["tasks", "Tâches", CheckSquare],
  ["routines", "Routines", Repeat],
  ["resources", "Revenus", CurrencyCircleDollar],
  ["transfers", "Transferts", ArrowsLeftRight],
  ["devices", "Appareils", Devices],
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
  if (online) return `Relié à ${online.name}`;
  const last = status.peers.map((p) => p.syncedAt).filter((d) => d !== null).sort().at(-1);
  return last ? `Hors ligne, à jour ${relativeTime(last)}` : "Autre PC injoignable";
}

export function Sidebar({ section, onChange }: { section: Section; onChange: (s: Section) => void }) {
  const [theme, setTheme] = useTheme();
  const { data } = useSyncStatus();
  const jobs = useJobs();
  // L'assemblage est ce qu'on attend le plus.
  const job = jobs.find((j) => j.kind === "render") ?? jobs[0];
  const moving = useTransfers().data?.filter((t) => t.active) ?? [];
  const current = THEMES[theme];
  return (
    <nav className="sidebar" aria-label="Navigation principale">
      <div className="brand">Régie</div>
      <div className="nav">
        {ITEMS.map(([id, label, Glyph]) => (
          <button
            key={id}
            type="button"
            className="nav-item"
            aria-current={section === id ? "page" : undefined}
            onClick={() => onChange(id)}
          >
            <Glyph size={18} aria-hidden />
            {label}
          </button>
        ))}
      </div>
      <div className="sidebar-foot">
        {job && (
          <button type="button" className="sync-line job" onClick={() => onChange("production")}>
            <span>{jobLabel[job.kind]}{jobs.length > 1 && ` et ${jobs.length - 1} autre${jobs.length > 2 ? "s" : ""}`}</span>
            <Progress value={job.progress} label={job.label} />
          </button>
        )}
        {moving.length > 0 && (
          <button type="button" className="sync-line job" onClick={() => onChange("transfers")}>
            <span>{moving[0].direction === "sent" ? "Envoi" : "Réception"}{moving.length > 1 && ` et ${moving.length - 1} autre${moving.length > 2 ? "s" : ""}`}</span>
            <Progress value={moving[0].size > 0 ? moving[0].done / moving[0].size : null} label={moving[0].title} />
          </button>
        )}
        <button type="button" className="sync-line" onClick={() => onChange("devices")}>
          <ArrowsClockwise size={18} aria-hidden />
          {syncSummary(data)}
        </button>
        <button type="button" className="sync-line" onClick={() => setTheme(current.next)} title="Changer de thème">
          <current.icon size={18} aria-hidden />
          {current.label}
        </button>
      </div>
    </nav>
  );
}
