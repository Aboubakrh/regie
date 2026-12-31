export type Status = "idea" | "script" | "production" | "ready" | "published";
export type Platform = "tiktok" | "instagram" | "linkedin" | "x" | "youtube";
export type Format = "video" | "carousel" | "post" | "thread";
export type Style = "editorial" | "maximalist";
export type Aspect = "portrait" | "square" | "landscape";

interface Entity {
  id: string;
  title: string;
  createdAt: string | null;
}

export type CaptionStyle = "none" | "plate" | "dark" | "outline" | "soft";
export type CaptionEffect = "none" | "fade" | "pop" | "rise" | "words" | "highlight" | "solo";
export type CaptionPlace = "bottom" | "middle" | "top";

export interface Content extends Entity {
  hook: string;
  script: string;
  caption: string;
  hashtags: string;
  notes: string;
  status: Status;
  platform: Platform;
  format: Format;
  style: Style;
  aspect: Aspect;
  captionStyle: CaptionStyle;
  captionPlace: CaptionPlace;
  captionEffect: CaptionEffect;
  /** En pour cent. */
  captionSize: number;
  /** « #RRGGBB », ou vide pour garder la couleur du style. */
  captionColor: string;
  captionAccent: string;
  /** Fondu au noir final. */
  endingMs: number;
  /** Pistes ajoutées ou réglées. */
  lanes: Lane[];
  markers: Marker[];
  /** Volume de toute la vidéo, de 0 à 2. */
  masterVolume: number;
  /** Volume perçu visé à l’export, en LUFS. */
  loudness: number | null;
  /** Date locale AAAA-MM-JJ. */
  scheduledFor: string | null;
  publishedAt: string | null;
  parentId: string | null;
  /** Vide : aucun. */
  folder: string;
}

/** Moment ou passage du montage à retrouver. */
export interface Marker {
  id: string;
  title: string;
  startMs: number;
  /** 0 : un simple point. */
  durationMs: number;
  /** Plan, son ou calque qu'il suit : son début compte alors dans le fichier. Vide : le montage. */
  on: string;
}

export interface Task extends Entity {
  notes: string;
  area: string;
  due: string | null;
  done: boolean;
}

export interface Routine extends Entity {
  target: "content" | "task";
  /** 1 = lundi, 7 = dimanche. */
  weekday: number;
  count: number;
  active: boolean;
}

export interface Resource extends Entity {
  type: "links" | "guide" | "mediakit" | "offer";
  state: "todo" | "draft" | "live";
  url: string;
  price: string;
  notes: string;
}

export type SceneState = "todo" | "doing" | "done";
export type Fit = "cover" | "contain" | "blur";

/** Partie du fichier montrée à un instant du plan. `x` et `y` désignent le centre, de 0 à 1. */
export interface Framing {
  atMs: number;
  x: number;
  y: number;
  zoom: number;
}

/** Endroit de l’écran, en fractions. */
export interface Area {
  x: number;
  y: number;
  w: number;
  h: number;
}

export type Filter = "none" | "clean" | "vivid" | "warm" | "cold" | "cinema" | "film" | "night" | "retro" | "sepia" | "mono" | "noir" | "negative";

/** Réglages de -100 à 100. */
export interface Grade {
  exposure: number;
  contrast: number;
  highlights: number;
  shadows: number;
  saturation: number;
  vibrance: number;
  temperature: number;
  tint: number;
  fade: number;
  filter: Filter;
  strength: number;
  /** Table de couleurs importée. */
  lut: string | null;
}

export type EffectKind = "blur" | "glow" | "sharpen" | "vignette" | "grain" | "film" | "vhs" | "glitch" | "rgb" | "pixel" | "scan" | "mirror" | "flip" | "shake" | "pulse" | "flash" | "bars";
export interface Effect {
  kind: EffectKind;
  /** De 0 à 100. */
  amount: number;
}

/** Ce que la page Image règle, sur un plan ou un calque. */
export interface Look {
  grade: Grade;
  effects: Effect[];
}

export interface Scene extends Entity {
  contentId: string;
  /** Fond uni d’un plan sans fichier, « #RRGGBB ». Vide : aucun. */
  backdrop: string;
  position: number;
  narration: string;
  direction: string;
  state: SceneState;
  assetId: string | null;
  inMs: number;
  durationMs: number;
  fit: Fit;
  volume: number;
  /** Se joue au début du plan. */
  transition: Transition;
  transitionMs: number;
  transitionAsset: string | null;
  /** 2 : deux fois plus vite. */
  speed: number;
  /** Dans le temps du plan. Vide : centré. */
  framing: Framing[];
  area: Area;
  grade: Grade;
  effects: Effect[];
}

export type Mode = "normal" | "screen" | "multiply" | "overlay" | "softlight" | "lighten" | "darken" | "difference";
export type Shape = "rect" | "rounded" | "circle";
export type Key = "none" | "green" | "blue";
export type Entrance = "none" | "fade" | "left" | "right" | "up" | "down" | "pop" | "grow" | "zoom" | "write" | "words";
/** Mouvement d’un calque tant qu’il est là. */
export type Idle = "none" | "zoom" | "float" | "pulse" | "swing";

export type Figure = "text" | "icon" | "arrow" | "curve" | "line" | "box" | "circle" | "block" | "check" | "cross" | "code";
export type CardFont = "sans" | "serif" | "hand" | "code";
export type Backing = "none" | "plate" | "outline";
export type Align = "left" | "center" | "right";

/** Texte ou dessin fait dans l’atelier. */
export interface Card {
  figure: Figure;
  /** Les retours à la ligne sont ceux de l’écran. */
  text: string;
  font: CardFont;
  /** Hauteur des lettres, en part du petit côté de la vidéo. */
  size: number;
  color: string;
  backing: Backing;
  /** Couleur de la plaque ou du contour. */
  back: string;
  align: Align;
  /** Tracé du pictogramme, dans un carré de 256. */
  path: string;
  /** Épaisseur du trait, en part du petit côté de la vidéo. */
  thickness: number;
  /** Présent pour un éditeur de code. */
  code: Code | null;
}
export type CodeAction = "write" | "mark" | "cut" | "result";
export interface CodeStep {
  action: CodeAction;
  /** Depuis le début du calque. Négatif après une coupe : c’est déjà fait. */
  atMs: number;
  /** Durée de la frappe ou de la mise en valeur. */
  lengthMs: number;
  /** Première et dernière ligne, à partir de 1. */
  from: number;
  to: number;
  /** Ce qu’affiche le résultat. */
  text: string;
}
export interface Code {
  /** Nom du fichier. Son extension donne le langage. */
  name: string;
  dark: boolean;
  steps: CodeStep[];
}

/** Image, vidéo, texte ou dessin posé par-dessus les plans. */
/** Un point par lequel passe un calque. Il glisse de l’un à l’autre. */
export interface Move {
  /** Depuis le début du calque. */
  atMs: number;
  x: number;
  y: number;
  /** Par rapport à la taille du calque. */
  size: number;
  rotation: number;
  opacity: number;
}
export interface Layer extends Entity {
  contentId: string;
  /** Vide pour un texte ou un dessin. */
  assetId: string;
  card: Card | null;
  /** Le plus grand est au-dessus. */
  lane: number;
  startMs: number;
  inMs: number;
  durationMs: number;
  /** Centre, puis taille, en fractions de l’écran. */
  x: number;
  y: number;
  w: number;
  h: number;
  /** En degrés. */
  rotation: number;
  /** De 0 à 100. */
  opacity: number;
  mode: Mode;
  shape: Shape;
  key: Key;
  entrance: Entrance;
  exit: Entrance;
  idle: Idle;
  /** Vide : le calque reste à sa place. */
  moves: Move[];
  motionMs: number;
  volume: number;
  repeat: boolean;
  grade: Grade;
  effects: Effect[];
}

export type NativeTransition = "fade" | "black" | "white" | "slideleft" | "slideright" | "slideup" | "slidedown" | "wipeleft" | "wiperight" | "wipeup" | "wipedown" | "circleopen" | "circleclose" | "smoothleft" | "smoothright" | "zoom";
export type Transition = "none" | NativeTransition | "custom";
/** Façon de poser un modèle importé sur la coupe. */
export type Blend = "mask" | "reverse" | "alpha" | "black" | "green";

/** Une piste son : `index` parmi celles du même genre. */
export interface Lane {
  track: Bus;
  index: number;
  volume: number;
  muted: boolean;
  /** De -100, à gauche, à 100. */
  pan: number;
  eq: Band[];
  /** Retire les graves sous cette fréquence. 0 : rien. */
  lowCut: number;
  /** De 0 à 100. */
  compression: number;
}

export interface Band {
  freq: number;
  /** En décibels. */
  gain: number;
}

export interface Loudness {
  lufs: number;
  peak: number;
}

export interface Caption {
  startMs: number;
  endMs: number;
  text: string;
}

export interface Asset extends Entity {
  contentId: string | null;
  /** Dossier de la liste des fichiers. Vide : aucun. */
  folder: string;
  category: "video" | "image" | "audio" | "file";
  origin: "import" | "render";
  hash: string;
  size: number;
  durationMs: number;
  width: number;
  height: number;
  hasAudio: boolean;
  version: number;
  /** Ce qui est dit dans le fichier, en temps du fichier. */
  captions: Caption[];
  /** Chaque mot entendu, hésitations comprises, pour monter en lisant. */
  words: Caption[];
  /** Mots pour le retrouver dans la bibliothèque. */
  tags: string[];
  /** Auteur et licence à citer. Vide : rien à citer. */
  credit: string;
  /** Présent pour un modèle de transition. */
  blend: Blend | null;
  updatedAt: string | null;
}

export type SoundFamily = "keyboard" | "mouse" | "interface" | "whoosh" | "bell" | "result" | "impact" | "rise" | "desk" | "ambience";
/** Bruitage intégré, fabriqué par Rust. */
export interface SoundEffect {
  id: string;
  name: string;
  family: SoundFamily;
  /** Autres mots pour le trouver. */
  words: string;
  durationMs: number;
  /** Moment le plus fort. */
  peakMs: number;
}

export type Medium = "sound" | "music" | "image" | "video";
/** Résultat d'une recherche en ligne. */
export interface Found {
  id: string;
  medium: Medium;
  title: string;
  author: string;
  license: string;
  credit: string;
  page: string;
  durationMs: number;
  width: number;
  height: number;
  tags: string[];
  thumbnail: string;
}
export interface FoundPage {
  found: Found[];
  more: boolean;
  /** Recherches encore permises aujourd'hui, si le site le dit. */
  left: number | null;
}

export type Track = "voice" | "music" | "sfx";
/** Une voie de la table de mixage. « film » : le son d’origine des plans et des calques. */
export type Bus = Track | "film";

export interface Cue extends Entity {
  contentId: string;
  assetId: string;
  track: Track;
  lane: number;
  startMs: number;
  inMs: number;
  durationMs: number;
  volume: number;
  fadeInMs: number;
  fadeOutMs: number;
  /** Part du volume retirée quand la voix parle, de 0 à 1. */
  duck: number;
  /** Recommence jusqu'à remplir la durée. */
  repeat: boolean;
  /** Ne concerne que la piste voix. */
  treatment: Treatment;
}

/** Réglages de 0 à 100, hauteur en demi-tons. */
export interface Treatment {
  noise: number;
  warmth: number;
  clarity: number;
  compression: number;
  sibilance: number;
  room: number;
  pitch: number;
  leveled: boolean;
  /** Deux fois plus fort, pour entendre ici un volume au-delà de 100 %. */
  loud: boolean;
}

/** Début et fin, en millisecondes. */
export type Span = [number, number];

export type Genre = "techno" | "house" | "afro" | "trap" | "lofi" | "ambient";
export interface Recipe {
  genre: Genre;
  bpm: number;
  seconds: number;
  energy: number;
  seed: number;
}

export type PhoneLink = { state: "searching" | "absent" | "unauthorized" | "forbidden" | "notool" } | { state: "away"; name: string } | { state: "ready"; serial: string; id: string; name: string; wireless: boolean; cableFree: boolean };

export interface FilmingState {
  phone: PhoneLink;
  copying: number | null;
  taken: { sceneId: string; assetId: string; title: string } | null;
  error: string | null;
}

export interface ScreenChoice {
  /** Le bureau affiche sa propre fenêtre pour choisir quoi filmer. */
  askedBySystem: boolean;
  sources: Device[];
}

export interface CaptureState {
  step: "idle" | "choosing" | "recording" | "saving";
  elapsedMs: number;
  assetId: string | null;
  sceneId: string | null;
  title: string | null;
  error: string | null;
}

export interface SpeechStatus {
  installed: boolean;
  installing: boolean;
  size: number;
}

/** `former` : le script avant l'ajout, pour annuler. */
export interface Dictation {
  text: string;
  former: string;
}

export interface VoiceLevel {
  level: number;
  recordedMs: number;
  recording: boolean;
  error: string | null;
}

/** Habillage d'une vidéo réussie, à reprendre pour la suivante. */
export interface Template extends Entity {
  settings: Partial<Content>;
  /** `kept` : repris avec son image. Sinon, un emplacement à remplir. */
  scenes: { kept: boolean; scene: Scene }[];
  layers: Layer[];
  cues: Cue[];
}

/** Ce qu'un modèle a changé, pour pouvoir l'annuler. */
export interface Applied {
  created: [Kind, string][];
  changed: { kind: Kind; id: string; before: object; after: object }[];
  missing: number;
}

export interface EntityMap {
  content: Content;
  task: Task;
  routine: Routine;
  resource: Resource;
  scene: Scene;
  asset: Asset;
  cue: Cue;
  layer: Layer;
  template: Template;
}

export type Kind = keyof EntityMap;
export type Patch<K extends Kind> = Partial<Omit<EntityMap[K], "id" | "createdAt">>;

export interface Device {
  id: string;
  name: string;
}

export interface PeerStatus extends Device {
  online: boolean;
  syncedAt: string | null;
  /** Partager les contenus, et pas seulement des fichiers. */
  shares: boolean;
  /** Choix fait sur l’autre PC, inconnu avant le premier échange. */
  sharedBack: boolean | null;
  error: string | null;
}

export interface SyncStatus {
  device: Device;
  address: string | null;
  discovery: boolean;
  peers: PeerStatus[];
  nearby: Device[];
}

/** Fichiers présents sur ce PC. */
export interface Library {
  available: string[];
  posters: string[];
  proxies: string[];
  usedBytes: number;
  tools: boolean;
}

export interface Job {
  id: string;
  kind: "writing" | "import" | "preview" | "render" | "receive" | "model" | "transcribe" | "watch";
  contentId: string | null;
  label: string;
  progress: number | null;
  bytes: number | null;
}

/** Envoi direct entre deux PC, hors de la bibliothèque des vidéos. */
export interface Transfer {
  id: string;
  peer: Device;
  direction: "sent" | "received";
  title: string;
  files: number;
  size: number;
  state: "waiting" | "done" | "failed" | "cancelled";
  error: string | null;
  createdAt: string;
  finishedAt: string | null;
  /** Des octets circulent en ce moment. */
  active: boolean;
  done: number;
  bytesPerSecond: number;
}

export type Section = "production" | "week" | "contents" | "library" | "tasks" | "routines" | "resources" | "transfers" | "devices" | "guide" | "settings";

export type Quality = "light" | "standard" | "high";

export interface Export {
  /** Petit côté de l'image. */
  side: number;
  fps: number;
  quality: Quality;
  codec: "h264" | "h265";
  audioOnly: boolean;
  subtitles: boolean;
  name: string;
  folder: string | null;
  /** Un fichier par format. */
  aspects: Aspect[];
  draft: boolean;
}

/** Réglages de ce PC gardés par Rust. */
export interface Settings {
  background: boolean;
  notifications: boolean;
  receivedDir: string | null;
  projectsDir: string | null;
  wordsPerMinute: number;
  fps: number;
  quality: Quality;
  /** Vide : toutes les langues. */
  speechLanguages: string[];
  vocabulary: string;
  /** Accès gratuits aux bibliothèques en ligne. Vides : non réglés. */
  openverseId: string;
  openverseSecret: string;
  pixabayKey: string;
  /** Dossiers réellement utilisés, en lecture seule. */
  receivedPath: string;
  projectsPath: string;
}

/** Téléphone accepté pour ouvrir Régie sur le réseau local. */
export interface Phone {
  id: string;
  name: string;
  seenAt: string;
}

export interface PhoneInvitation {
  url: string;
  address: string;
  /** Côté du code QR, en carrés, et tracé des carrés noirs. */
  size: number;
  path: string;
  /** Commande qui ouvre le pare-feu de ce PC, s'il est actif. */
  firewall: string | null;
  /** Tailscale est connecté : le téléphone peut aussi passer par lui. */
  tailscale: boolean;
}
