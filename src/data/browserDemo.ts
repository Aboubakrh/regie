/** Développement dans un navigateur : imite les commandes Rust en mémoire. Absent de l'app livrée. */
import { mockIPC, mockWindows } from "@tauri-apps/api/mocks";
import { addDays, today } from "../domain/dates";
import { PLAIN, WHOLE } from "../domain/picture";
import type { Kind } from "../domain/types";

type Row = Record<string, unknown> & { id: string };

const blank: Record<Kind, object> = {
  content: { hook: "", script: "", caption: "", hashtags: "", notes: "", status: "idea", platform: "tiktok", format: "video", style: "editorial", aspect: "portrait", captionStyle: "none", captionPlace: "bottom", captionEffect: "none", captionSize: 100, captionColor: "", captionAccent: "", endingMs: 0, lanes: [], markers: [], folder: "", masterVolume: 1, loudness: null, scheduledFor: null, publishedAt: null, parentId: null },
  task: { notes: "", area: "", due: null, done: false },
  routine: { target: "content", weekday: 1, count: 1, active: true },
  resource: { type: "links", state: "todo", url: "", price: "", notes: "" },
  scene: { contentId: "", position: 0, narration: "", direction: "", state: "todo", assetId: null, inMs: 0, durationMs: 4000, fit: "cover", volume: 0, transition: "none", transitionMs: 500, transitionAsset: null, speed: 1, framing: [], backdrop: "", area: WHOLE, grade: PLAIN, effects: [] },
  layer: { contentId: "", assetId: "", card: null, moves: [], lane: 0, startMs: 0, inMs: 0, durationMs: 4000, x: 0.5, y: 0.5, w: 0.5, h: 0.5, rotation: 0, opacity: 100, mode: "normal", shape: "rect", key: "none", entrance: "fade", exit: "fade", idle: "none", motionMs: 300, volume: 0, repeat: false, grade: PLAIN, effects: [] },
  asset: { contentId: null, folder: "", category: "file", origin: "import", hash: "", size: 0, durationMs: 0, width: 0, height: 0, hasAudio: false, version: 1, captions: [], words: [], tags: [], credit: "", blend: null, updatedAt: null },
  template: { settings: {}, scenes: [], layers: [], cues: [] },
  cue: { contentId: "", assetId: "", track: "voice", lane: 0, startMs: 0, inMs: 0, durationMs: 0, volume: 1, fadeInMs: 0, fadeOutMs: 0, duck: 0, repeat: false, treatment: { noise: 0, warmth: 0, clarity: 0, compression: 0, sibilance: 0, room: 0, pitch: 0, leveled: false, loud: false } },
};
let next = 0;
const make = (kind: Kind, values: object): Row => ({ ...blank[kind], ...values, id: `demo-${next++}`, createdAt: null }) as Row;

/** Une voix avec ses hésitations, une phrase redite et un long silence. */
const spokenDemo = () => {
  let at = 300;
  return "Ton code est bon. C’est euh c’est ton ordinateur qui te ment. / Chez toi, tout marche. Sur le serveur, sur le serveur, plus rien. // Première cause : la version de Node n’est pas la même. / Deuxième cause : euh un fichier que Git n’a jamais vu. / Troisième cause : une variable d’environnement oubliée. / Un conteneur règle les trois d’un coup."
    .split(" ")
    .flatMap((text) => {
      if (/^\/+$/.test(text)) {
        at += text.length * 700;
        return [];
      }
      const word = { text: ` ${text}`, startMs: at, endMs: at + 120 + text.length * 45 };
      at = word.endMs;
      return [word];
    });
};

export function startDemo() {
  const d = (n: number) => addDays(today(), n);
  const script = "La plupart des fichiers Docker copient tout le projet avant d’installer les dépendances. ".repeat(12);
  const db: Record<Kind, Row[]> = {
    content: [
      make("content", { title: "Pourquoi ton app marche chez toi et pas ailleurs", scheduledFor: d(0), status: "production", script, hook: "Ton code est bon. C’est ton ordinateur qui te ment.", caption: "Trois causes, trois solutions.", hashtags: "#docker #dev" }),
      make("content", { title: "Un index SQL expliqué avec un livre", scheduledFor: d(-1), status: "published", script }),
      make("content", { title: "La méthode de Gauss", scheduledFor: d(-2), status: "ready", script }),
      make("content", { title: "Git : annuler sans tout casser", scheduledFor: d(1), platform: "instagram", format: "carousel", status: "script" }),
      make("content", { title: "Une API expliquée au restaurant", platform: "linkedin", format: "post" }),
    ],
    task: [
      make("task", { title: "Envoyer la facture", area: "Clients", due: d(0) }),
      make("task", { title: "Relire le chapitre 4", area: "Études", due: d(-1) }),
      make("task", { title: "Exporter les sous-titres", area: "Vidéos", due: d(0), done: true }),
    ],
    routine: [make("routine", { title: "Idée de vidéo", count: 3 })],
    resource: [make("resource", { title: "Guide Git pour débuter", type: "guide", state: "draft", price: "5 000 FCFA" })],
    scene: [
      "Ton code est bon. C’est ton ordinateur qui te ment.",
      "Chez toi, tout marche. Sur le serveur, plus rien.",
      "Première cause : la version de Node n’est pas la même.",
      "Deuxième cause : un fichier que Git n’a jamais vu.",
      "Troisième cause : une variable d’environnement oubliée.",
      "Un conteneur règle les trois d’un coup.",
    ].map((narration, i) => make("scene", { title: "Plan", contentId: "demo-0", position: i, narration, durationMs: 3500 + i * 700, ...(i < 3 ? { assetId: `file-${i}`, state: "done" } : { state: i === 3 ? "doing" : "todo" }) })),
    asset: [
      ...[1, 2, 3].map((n) => ({ ...make("asset", { title: `plan-0${n}.mp4`, contentId: "demo-0", category: "video", hash: `h${n}`, size: 8_400_000 * n, durationMs: 4000 }), id: `file-${n - 1}` })),
      { ...make("asset", { title: "voix.mp3", contentId: "demo-0", category: "audio", hash: "h4", size: 640_000, durationMs: 29_000, hasAudio: true, words: spokenDemo() }), id: "file-3" },
      make("asset", { title: "logo.png", category: "image", hash: "h1", size: 42_000, tags: ["logo", "client"] }),
      make("asset", { title: "Jingle.mp3", category: "audio", hash: "h4", size: 90_000, durationMs: 3200, hasAudio: true, tags: ["intro"], folder: "Intros" }),
    ],
    layer: [make("layer", { title: "logo.png", contentId: "demo-0", assetId: "file-1", startMs: 2000 })],
    template: [make("template", {
      title: "Explication en trois causes", settings: { aspect: "portrait" }, cues: [], layers: [],
      scenes: [[true, 1500], [false, 5000], [false, 5000], [false, 5000], [true, 2500]].map(([kept, durationMs]) => ({ kept, scene: { durationMs, assetId: null, backdrop: "" } })),
    })],
    cue: [make("cue", { title: "voix.mp3", contentId: "demo-0", assetId: "file-3", durationMs: 29_000 })],
  };
  const status = {
    device: { id: "a", name: "PC Linux" }, address: "192.168.1.20:47615", discovery: true,
    peers: [{ id: "b", name: "PC Windows", online: true, syncedAt: new Date().toISOString(), shares: true, sharedBack: true, error: null }, { id: "d", name: "PC du salon", online: false, syncedAt: null, shares: false, sharedBack: null, error: "PC éteint ou sur un autre réseau" }],
    nearby: [{ id: "c", name: "Portable" }],
  };

  const transfer = (id: string, values: object) => ({ id, peer: status.peers[0], direction: "sent", files: 1, size: 4_200_000, state: "done", error: null, createdAt: new Date().toISOString(), finishedAt: new Date().toISOString(), active: false, done: 0, bytesPerSecond: 0, ...values });
  const transfers = [
    transfer("1", { title: "Rushs tournage", files: 48, size: 12_400_000_000, state: "waiting", active: true, done: 5_100_000_000, bytesPerSecond: 94_000_000, finishedAt: null }),
    transfer("2", { title: "facture.pdf", direction: "received" }),
    transfer("3", { title: "polices.zip et 2 autres", files: 3, state: "failed", error: "Fichier : plus assez de place sur le PC qui reçoit" }),
  ];
  const trash = new Map<string, Row>();

  mockWindows("main");
  mockIPC(async (command, payload) => {
    // Laisse voir les skeletons.
    await new Promise((done) => setTimeout(done, 500));
    const args = (payload ?? {}) as { kind: Kind; id: string | null; patch: object };
    const rows = db[args.kind];
    switch (command) {
      case "list_records": return [...rows];
      case "save_record": {
        const existing = rows.find((r) => r.id === args.id);
        if (existing) return Object.assign(existing, args.patch);
        const row = make(args.kind, args.patch);
        rows.push(row);
        return row;
      }
      case "remove_record": {
        const row = rows.find((r) => r.id === args.id);
        if (row) trash.set(row.id, row);
        db[args.kind] = rows.filter((r) => r !== row);
        return;
      }
      case "restore_record": return void rows.push(trash.get(args.id!)!);
      case "media_url": return "/demo";
      case "library": return { available: ["h1", "h2", "h3", "h4"], posters: ["h1", "h2", "h3"], proxies: ["h1", "h2", "h3"], usedBytes: 51_000_000, tools: true };
      case "waveform": return Array.from({ length: 725 }, (_, i) => Math.round(120 + 110 * Math.sin(i / 3) * Math.sin(i / 17)));
      case "list_jobs": return [{ id: "w", kind: "writing", contentId: "demo-0", label: "plan-04.mp4", progress: null, bytes: 31_000_000 }];
      case "list_transfers": return transfers;
      case "settings": return { background: true, notifications: true, receivedDir: null, projectsDir: "/home/demo/Projets", wordsPerMinute: 150, fps: 30, quality: "high", speechLanguages: [], vocabulary: "", openverseId: "", openverseSecret: "", pixabayKey: "", receivedPath: "/home/demo/Téléchargements/Régie", projectsPath: "/home/demo/Projets" };
      case "sound_effects": return [
        ["touche", "Une touche", "keyboard"], ["frappe", "Frappe au clavier", "keyboard"], ["frappe-rapide", "Frappe rapide", "keyboard"], ["clic", "Clic de souris", "mouse"], ["pop", "Pop", "interface"], ["pop-grave", "Pop grave", "interface"], ["tac", "Tac de bois", "interface"],
        ["glisse-doux", "Glissement doux", "whoosh"], ["glisse-rapide", "Glissement rapide", "whoosh"], ["carillon", "Carillon", "bell"], ["succes", "Réussite", "result"], ["erreur", "Erreur", "result"], ["boum", "Boum", "impact"], ["marqueur", "Marqueur", "desk"],
      ].map(([id, name, family]) => ({ id, name, family, words: "", durationMs: 600, peakMs: 200 }));
      case "use_effect": case "copy_asset": case "take_online": {
        const { contentId, id, assetId } = args as unknown as { contentId: string | null; id?: string; assetId?: string };
        const source = db.asset.find((a) => a.id === assetId) ?? { title: `${id}.wav`, category: "audio", hash: "h4", size: 60_000, durationMs: 600, hasAudio: true, credit: id === "ov-1" ? "« Porte en bois » par Awa, CC BY 4.0, https://exemple.org/1" : "" };
        const row = make("asset", { ...source, contentId, folder: "" });
        db.asset.push(row);
        return row;
      }
      case "search_online": {
        const { query } = args as unknown as { query: { medium: string; text: string; page: number } };
        if (query.medium === "video") throw "Les vidéos demandent une clé Pixabay gratuite, à coller dans les Paramètres.";
        return { more: query.page < 2, left: 7, found: [1, 2, 3].map((n) => ({ id: `ov-${n + (query.page - 1) * 3}`, medium: query.medium, title: `${query.text} ${n}`, author: "Awa", license: n === 1 ? "CC BY 4.0" : "CC0", credit: "", page: "https://exemple.org", durationMs: query.medium === "image" ? 0 : 1800 * n, width: 1920, height: 1080, tags: [], thumbnail: "" })) };
      }
      case "register_online": throw "Démo : rien n’est envoyé";
      case "voice_spans": return [[0, 9000], [11_000, 20_000]];
      case "import_transitions": return [];
      case "transition_strip": return "";
      case "animation_frames": return "";
      case "treat_voice": return "h4";
      case "list_microphones": return [{ id: "m", name: "Micro interne" }];
      case "screen_choice": return { askedBySystem: false, sources: [{ id: "0,0,1920,1080", name: "Écran 1 (1920 × 1080)" }] };
      case "screen_state": return { step: "idle", elapsedMs: 0, assetId: null, sceneId: null, title: null, error: null };
      case "import_tables": return [];
      case "color_table": return new ArrayBuffer(0);
      case "measure_loudness": return { lufs: -18.4, peak: -3.2 };
      case "filming_state": return { phone: { state: "absent" }, copying: null, taken: null, error: null };
      case "filming_picture": return new ArrayBuffer(0);
      case "speech_status": return { installed: true, installing: false, size: 574_041_195 };
      case "dictate": return { text: "Bonjour à tous.", former: "" };
      case "caption": return 3;
      case "save_template": {
        const { title } = args as unknown as { title: string };
        const row = make("template", { title, settings: {}, scenes: [], layers: [], cues: [] });
        db.template.push(row);
        return row;
      }
      case "apply_template": return { created: [], changed: [], missing: 0 };
      case "follow": return [{ atMs: 600, x: 0.5, y: 0.5, zoom: 1 }, { atMs: 1250, x: 0.7, y: 0.3, zoom: 1.8 }, { atMs: 2600, x: 0.7, y: 0.3, zoom: 1.8 }, { atMs: 3250, x: 0.7, y: 0.3, zoom: 1 }];
      case "read_words": return 60;
      case "list_fonts": return ["Cantarell", "DejaVu Serif", "Georgia", "Noto Sans"];
      case "plugin:app|version": return "démo";
      case "sync_status": return status;
      case "list_phones": return [{ id: "p", name: "Téléphone Android 7B", seenAt: new Date().toISOString() }];
      case "invite_phone": {
        // Un dessin qui ressemble à un code, sans rien contenir.
        const cells = Array.from({ length: 41 * 41 }, (_, i) => [i % 41, Math.floor(i / 41)]).filter(([x, y]) => (x * 7 + y * 13 + x * y) % 5 < 2);
        return { url: "", address: "http://192.168.1.20:47616", size: 41, path: cells.map(([x, y]) => `M${x} ${y}h1v1h-1z`).join(""), firewall: "sudo ufw allow from 192.168.1.0/24 to any port 47616 proto tcp", tailscale: true };
      }
      case "open_pairing": return "482915";
      case "pair_device": throw "Code incorrect ou expiré";
    }
  }, { shouldMockEvents: true });
}
