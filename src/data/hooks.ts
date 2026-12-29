import { PLAIN, isPlain } from "../domain/picture";
import { RAW, sameTreatment } from "../domain/voice";
import { useEffect, useMemo } from "react";
import { QueryClient, useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { scriptStats } from "../domain/labels";
import { isAnimated, laneVolume } from "../domain/timeline";
import type { Aspect, Asset, CaptureState, Cue, EntityMap, Grade, Job, Kind, Lane, Patch, Span, Treatment } from "../domain/types";
import { gateway } from "./gateway";

export const queryClient = new QueryClient({
  // Les données sont locales : Rust prévient quand elles changent.
  defaultOptions: { queries: { staleTime: Infinity, retry: false, networkMode: "always" }, mutations: { networkMode: "always" } },
});

export const recordsKey = (kind: Kind) => ["records", kind] as const;
const syncKey = ["sync"] as const;
const libraryKey = ["library"] as const;
const jobsKey = ["jobs"] as const;
export const settingsKey = ["settings"] as const;
const transfersKey = ["transfers"] as const;

export function useRecords<K extends Kind>(kind: K) {
  return useQuery({ queryKey: recordsKey(kind), queryFn: () => gateway.list(kind) });
}

/** Enregistre avec affichage immédiat, puis retour arrière en cas d'erreur. */
export function useSave<K extends Kind>(kind: K) {
  const client = useQueryClient();
  const key = recordsKey(kind);
  return useMutation({
    mutationFn: ({ id, patch }: { id: string | null; patch: Patch<K> }) => gateway.save(kind, id, patch),
    onMutate: async ({ id, patch }) => {
      await client.cancelQueries({ queryKey: key });
      const previous = client.getQueryData<EntityMap[K][]>(key);
      if (id) {
        client.setQueryData<EntityMap[K][]>(key, (all) => all?.map((r) => (r.id === id ? { ...r, ...patch } : r)));
      }
      return previous;
    },
    onError: (_error, _input, previous) => client.setQueryData(key, previous),
    // Une routine peut créer des contenus ou des tâches.
    onSettled: () => client.invalidateQueries({ queryKey: kind === "routine" ? ["records"] : key }),
  });
}

export function useRemove(kind: Kind) {
  const client = useQueryClient();
  const refresh = () => client.invalidateQueries({ queryKey: recordsKey(kind) });
  const remove = useMutation({ mutationFn: (id: string) => gateway.remove(kind, id), onSettled: refresh });
  const restore = useMutation({ mutationFn: (id: string) => gateway.restore(kind, id), onSettled: refresh });
  return { remove, restore };
}

export function useSyncStatus() {
  return useQuery({ queryKey: syncKey, queryFn: gateway.syncStatus });
}

export const useSettings = () => useQuery({ queryKey: settingsKey, queryFn: gateway.settings });

/** Demandé dès l'ouverture des paramètres : la première lecture peut être longue. */
export const useFonts = () => useQuery({ queryKey: ["fonts"], queryFn: gateway.fonts });

/** Mots et durée à l'oral, selon la vitesse de parole choisie. */
export function useScriptStats() {
  const rate = useSettings().data?.wordsPerMinute ?? 150;
  return (script: string) => scriptStats(script, rate);
}

/** Téléphones acceptés. */
export const usePhones = () => useQuery({ queryKey: phonesKey, queryFn: gateway.phones, staleTime: 0 });
const phonesKey = ["phones"] as const;

export const useTransfers = () => useQuery({ queryKey: transfersKey, queryFn: gateway.transfers });
/** Fabriqués et mesurés à la première demande. */
export const useEffects = () => useQuery({ queryKey: ["effects"], queryFn: gateway.soundEffects });
export const useLibrary = () => useQuery({ queryKey: libraryKey, queryFn: gateway.library });
export const useJobs = () => useQuery({ queryKey: jobsKey, queryFn: gateway.jobs }).data ?? NO_JOBS;
const NO_JOBS: Job[] = [];

export function useWaveform(hash: string | undefined) {
  return useQuery({ queryKey: ["waveform", hash], queryFn: () => gateway.waveform(hash!), enabled: hash !== undefined }).data;
}

export const useSpeech = () => useQuery({ queryKey: ["speech"], queryFn: gateway.speech });

const NO_SPANS: Span[] = [];
/** Moments où la voix parle, pour baisser la musique. */
export function useVoiceSpans(contentId: string, cues: Cue[], lanes: Lane[]): Span[] {
  const voices = cues.filter((c) => c.track === "voice").map((c) => [c.assetId, c.startMs, c.inMs, c.durationMs, c.volume * laneVolume(lanes, c.track, c.lane) > 0]);
  const { data } = useQuery({
    queryKey: ["waveform", "spans", contentId, voices],
    queryFn: () => gateway.voiceSpans(contentId),
    placeholderData: (former) => former,
    enabled: voices.length > 0,
  });
  return voices.length > 0 ? (data ?? NO_SPANS) : NO_SPANS;
}

/** Nom du son traité. `undefined` pendant sa préparation, `null` sans traitement. */
export function useTreated(treatment: Treatment, hash: string | undefined): string | null | undefined {
  const wanted = !sameTreatment(treatment, RAW);
  const { data, isError } = useQuery({
    queryKey: ["treated", hash, treatment],
    queryFn: () => gateway.treatVoice(hash!, treatment),
    enabled: wanted && hash !== undefined,
    // Rust ne garde que les derniers essais.
    staleTime: 0,
  });
  return wanted && !isError ? data : null;
}

/** Table de couleurs calculée par Rust, la même que pour l'export. `undefined` : rien à changer. */
export function useColorTable(grade: Grade): ArrayBuffer | undefined {
  const plain = isPlain(grade);
  // La force n'agit que sur un filtre ou une table.
  const wanted = Object.keys(PLAIN).map((key) => grade[key as keyof Grade]);
  const { data } = useQuery({
    queryKey: ["table", wanted],
    queryFn: () => gateway.colorTable(grade),
    enabled: !plain,
    placeholderData: (former) => former,
    gcTime: 60_000,
  });
  return plain || !data?.byteLength ? undefined : data;
}

/** Enregistrement de l'écran en cours. */
export const useScreen = () => useQuery({ queryKey: screenKey, queryFn: gateway.screenState }).data ?? NO_SCREEN;
const screenKey = ["screen"] as const;
const NO_SCREEN: CaptureState = { step: "idle", elapsedMs: 0, assetId: null, sceneId: null, title: null, error: null };

/** Image des étapes d'un modèle de transition, dessinée à la première demande. */
export function useStrip(asset: Asset | undefined, aspect: Aspect): string | undefined {
  return useQuery({
    queryKey: ["strip", asset?.hash, asset?.blend, aspect],
    queryFn: () => gateway.transitionStrip(asset!.id, aspect),
    enabled: asset !== undefined && asset.blend !== null,
  }).data;
}

/** Images d'un GIF, préparées à la première demande. */
export function useFrames(asset: Asset): string | undefined {
  return useQuery({ queryKey: ["frames", asset.hash], queryFn: () => gateway.animationFrames(asset.id), enabled: isAnimated(asset) }).data;
}

/** Adresses des fichiers servis par ce PC, ou `undefined` si le fichier n'y est pas encore. */
export function useMediaUrls() {
  const base = useQuery({ queryKey: ["media-url"], queryFn: gateway.mediaUrl }).data;
  const { data: library } = useLibrary();
  return useMemo(() => {
    const available = new Set(library?.available);
    const proxies = new Set(library?.proxies);
    const posters = new Set(library?.posters);
    const url = (kind: string, hash: string | undefined) =>
      base && hash && available.has(hash) ? `${base}/${kind}/${hash}` : undefined;
    return {
      has: (hash: string) => available.has(hash),
      /** L'adresse change quand la version légère est prête, pour que le lecteur la prenne. */
      film: (hash: string | undefined) => url("film", hash)?.concat(proxies.has(hash!) ? "?leger" : ""),
      file: (hash: string | undefined) => url("fichier", hash),
      voice: (name: string) => (base ? `${base}/voix/${name}` : undefined),
      strip: (name: string | undefined) => (base && name ? `${base}/modele/${name}` : undefined),
      poster: (hash: string | undefined) => (hash && posters.has(hash) ? url("image", hash) : undefined),
      /** Image d'une vidéo à cet instant, dès que sa version légère existe. */
      moment: (hash: string | undefined, atMs: number) => (hash && proxies.has(hash) ? url("instant", hash)?.concat(`.${Math.max(0, Math.floor(atMs / 200) * 200)}`) : undefined),
      live: (contentId: string, step: number) => (base ? `${base}/direct/${contentId}?${step}` : undefined),
      effect: (id: string) => (base ? `${base}/bruit/${id}` : undefined),
      online: (id: string) => (base ? `${base}/ligne/${id}` : undefined),
      thumbnail: (id: string) => (base ? `${base}/vignette/${id}` : undefined),
      upload: (contentId: string | null, name: string) => `${base}/import/${contentId ?? "bibliotheque"}?nom=${encodeURIComponent(name)}`,
    };
  }, [base, library]);
}
export type MediaUrls = ReturnType<typeof useMediaUrls>;

/** À monter une seule fois : relie les événements de Rust au cache. */
export function useLiveUpdates(onMessage: (text: string) => void) {
  const client = useQueryClient();
  useEffect(() => {
    const stops = [
      gateway.onRecordsChanged(() => void client.invalidateQueries({ queryKey: ["records"] })),
      gateway.onMediaChanged(() => {
        void client.invalidateQueries({ queryKey: libraryKey });
        void client.invalidateQueries({ queryKey: ["waveform"] });
      }),
      gateway.onSpeechChanged(() => void client.invalidateQueries({ queryKey: ["speech"] })),
      gateway.onJobsChanged(() => void client.invalidateQueries({ queryKey: jobsKey })),
      gateway.onTransfersChanged(() => void client.invalidateQueries({ queryKey: transfersKey })),
      gateway.onMessage(onMessage),
      gateway.onScreenChanged((state) => client.setQueryData(screenKey, state)),
      gateway.onPhonesChanged(() => void client.invalidateQueries({ queryKey: phonesKey })),
      gateway.onSyncChanged(() => void client.invalidateQueries({ queryKey: syncKey })),
    ];
    return () => stops.forEach((stop) => void stop.then((off) => off()));
  }, [client, onMessage]);
}
