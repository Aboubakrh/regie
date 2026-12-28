import type { CodeAction, Align, Backing, Bus, CardFont, Figure, Idle, EffectKind, Entrance, Filter, Key, Mode, Shape, Blend, CaptionEffect, CaptionPlace, CaptionStyle, Quality, Transition, Aspect, Content, Fit, Format, Job, Platform, Resource, SceneState, Section, SoundFamily, Status, Style, Track } from "./types";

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
export const captionStyleLabel: Record<CaptionStyle, string> = { none: "Masqués", plate: "Plaque claire", dark: "Plaque foncée", outline: "Contour noir", soft: "Ombre légère" };
export const captionEffectLabel: Record<CaptionEffect, string> = {
  none: "Aucun",
  fade: "Fondu",
  pop: "Grossit en arrivant",
  rise: "Monte en arrivant",
  words: "Mot après mot",
  highlight: "Mot en couleur",
  solo: "Un seul mot",
};
export const transitionLabel: Record<Transition, string> = {
  none: "Coupe franche",
  fade: "Fondu",
  black: "Par le noir",
  white: "Par le blanc",
  smoothleft: "Voile à gauche",
  smoothright: "Voile à droite",
  slideleft: "Pousse à gauche",
  slideright: "Pousse à droite",
  slideup: "Pousse en haut",
  slidedown: "Pousse en bas",
  wipeleft: "Volet à gauche",
  wiperight: "Volet à droite",
  wipeup: "Volet en haut",
  wipedown: "Volet en bas",
  circleopen: "Cercle qui s’ouvre",
  circleclose: "Cercle qui se ferme",
  zoom: "Zoom",
  custom: "Modèle importé",
};
export const blendLabel: Record<Blend, string> = {
  mask: "Noir et blanc",
  reverse: "Noir et blanc inversé",
  alpha: "Fond transparent",
  black: "Fond noir (lumière)",
  green: "Fond vert",
};
export const qualityLabel: Record<Quality, string> = { light: "Légère", standard: "Normale", high: "Élevée" };
export const captionPlaceLabel: Record<CaptionPlace, string> = { bottom: "En bas", middle: "Au milieu", top: "En haut" };
export const fitLabel: Record<Fit, string> = { cover: "Remplir le cadre", contain: "Image entière", blur: "Image entière, fond flou" };
export const filterLabel: Record<Filter, string> = {
  none: "Aucun",
  clean: "Net",
  vivid: "Vif",
  warm: "Chaud",
  cold: "Froid",
  cinema: "Cinéma",
  film: "Pellicule",
  night: "Nuit",
  retro: "Rétro",
  sepia: "Sépia",
  mono: "Noir et blanc",
  noir: "Noir intense",
  negative: "Négatif",
};
export const effectLabel: Record<EffectKind, string> = {
  blur: "Flou",
  glow: "Lueur",
  sharpen: "Netteté",
  vignette: "Bords sombres",
  grain: "Grain",
  film: "Vieux film",
  vhs: "Cassette VHS",
  glitch: "Bug d’image",
  rgb: "Couleurs décalées",
  pixel: "Gros pixels",
  scan: "Lignes d’écran",
  mirror: "Miroir",
  flip: "Retourner",
  shake: "Tremblement",
  pulse: "Battement",
  flash: "Flash au début",
  bars: "Bandes de cinéma",
};
export const modeLabel: Record<Mode, string> = {
  normal: "Normal",
  screen: "Lumière (enlève le noir)",
  multiply: "Ombre (enlève le blanc)",
  overlay: "Incrustation",
  softlight: "Incrustation douce",
  lighten: "Garde le plus clair",
  darken: "Garde le plus sombre",
  difference: "Différence",
};
export const shapeLabel: Record<Shape, string> = { rect: "Droit", rounded: "Arrondi", circle: "Rond" };
export const keyLabel: Record<Key, string> = { none: "Aucun", green: "Fond vert", blue: "Fond bleu" };
export const entranceLabel: Record<Entrance, string> = { none: "Aucun", fade: "Fondu", left: "Par la gauche", right: "Par la droite", up: "Par le haut", down: "Par le bas", pop: "Rebond", grow: "Grandit", zoom: "De tout près", write: "S’écrit", words: "Mot par mot" };
export const idleLabel: Record<Idle, string> = { none: "Aucun", zoom: "Zoom lent", float: "Flotte", pulse: "Bat", swing: "Se balance" };
export const codeActionLabel: Record<CodeAction, string> = { write: "Écrire", mark: "Surligner", cut: "Retirer", result: "Résultat" };
export const figureLabel: Record<Exclude<Figure, "text" | "icon" | "code">, string> = { arrow: "Flèche", curve: "Flèche courbe", line: "Trait", box: "Cadre", circle: "Cercle", block: "Surligneur", check: "Coche", cross: "Croix" };
export const fontLabel: Record<CardFont, string> = { sans: "Titre", serif: "Livre", hand: "Écrit à la main", code: "Code" };
export const backingLabel: Record<Backing, string> = { none: "Rien", plate: "Plaque", outline: "Contour" };
export const alignLabel: Record<Align, string> = { left: "Gauche", center: "Centre", right: "Droite" };
export const busLabel: Record<Bus, string> = { film: "Plans", voice: "Voix", music: "Musique", sfx: "Bruitages" };
export const trackLabel: Record<Track, string> = { voice: "Voix", music: "Musique", sfx: "Bruitages" };
export const jobLabel: Record<Job["kind"], string> = {
  writing: "En cours d’écriture",
  import: "Import",
  preview: "Préparation de l’aperçu",
  render: "Export",
  receive: "Réception de l’autre PC",
  model: "Téléchargement",
  transcribe: "Transcription",
  watch: "Cadrage automatique",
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
  library: "Bibliothèque",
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

export const familyLabel: Record<SoundFamily, string> = {
  keyboard: "Clavier",
  mouse: "Souris",
  interface: "Apparitions",
  whoosh: "Glissements",
  bell: "Notifications",
  result: "Réussite et erreur",
  impact: "Chocs",
  rise: "Montées et chutes",
  desk: "Papier et bureau",
  ambience: "Ambiances",
};
