import type { CaptionPlace, CaptionStyle, Aspect, Content, Fit, Format, Job, Platform, Resource, SceneState, Section, Status, Style, Track } from "./types";

export const STATUSES: Status[] = ["idea", "script", "production", "ready", "published"];
export const statusLabel: Record<Status, string> = {
  idea: "Idée",
  script: "Script",
  production: "Production",
  ready: "Prêt",
  published: "Publié",
};
export const platformLabel: Record<Platform, string> = {
  tiktok: "TikTok",
  instagram: "Instagram",
  linkedin: "LinkedIn",
  x: "X",
  youtube: "YouTube",
};
export const formatLabel: Record<Format, string> = {
  video: "Vidéo",
  carousel: "Carrousel",
  post: "Post",
  thread: "Fil",
};
export const styleLabel: Record<Style, string> = { editorial: "Éditorial", maximalist: "Maximaliste" };
export const resourceTypeLabel: Record<Resource["type"], string> = {
  links: "Page de liens",
  guide: "Guide",
  mediakit: "Kit média",
  offer: "Offre",
};
export const resourceStateLabel: Record<Resource["state"], string> = {
  todo: "À faire",
  draft: "Brouillon",
  live: "En ligne",
};

export const aspectLabel: Record<Aspect, string> = { portrait: "Vertical 9:16", square: "Carré 1:1", landscape: "Horizontal 16:9" };
export const aspectRatio: Record<Aspect, number> = { portrait: 9 / 16, square: 1, landscape: 16 / 9 };
export const sceneStateLabel: Record<SceneState, string> = { todo: "À faire", doing: "En cours", done: "Fait" };
export const captionStyleLabel: Record<CaptionStyle, string> = { none: "Masqués", plate: "Sur une plaque", outline: "Blancs cernés" };
export const captionPlaceLabel: Record<CaptionPlace, string> = { bottom: "En bas", middle: "Au milieu", top: "En haut" };
export const fitLabel: Record<Fit, string> = { cover: "Remplir le cadre", contain: "Image entière" };
export const trackLabel: Record<Track, string> = { voice: "Voix", music: "Musique", sfx: "Bruitages" };
export const jobLabel: Record<Job["kind"], string> = {
  writing: "En cours d’écriture",
  import: "Import",
  preview: "Préparation de l’aperçu",
  render: "Assemblage",
  receive: "Réception de l’autre PC",
  model: "Téléchargement",
  transcribe: "Transcription",
};

/** Déclinaisons proposées pour recycler un contenu. */
export const DERIVATIONS: { platform: Platform; format: Format; label: string }[] = [
  { platform: "instagram", format: "carousel", label: "Carrousel Instagram" },
  { platform: "linkedin", format: "post", label: "Post LinkedIn" },
  { platform: "x", format: "thread", label: "Fil X" },
];

export const sectionLabel: Record<Section, string> = {
  production: "Production",
  week: "Semaine",
  contents: "Contenus",
  tasks: "Tâches",
  routines: "Routines",
  resources: "Revenus",
  transfers: "Transferts",
  devices: "Appareils",
  guide: "Guide",
  settings: "Paramètres",
};

export function scriptStats(script: string, wordsPerMinute: number) {
  const words = script.trim() ? script.trim().split(/\s+/).length : 0;
  const seconds = Math.round((words / wordsPerMinute) * 60);
  const duration = `${Math.floor(seconds / 60)} min ${String(seconds % 60).padStart(2, "0")}`;
  return { words, duration };
}

export const isLate = (c: Content, today: string) =>
  c.status !== "published" && c.scheduledFor !== null && c.scheduledFor < today;
