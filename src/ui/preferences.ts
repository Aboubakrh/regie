/** Préférences d'affichage de ce PC, appliquées avant le premier rendu. */
import { useSyncExternalStore } from "react";
import { gateway } from "../data/gateway";
import type { Format, Platform, Section, Style } from "../domain/types";

export type Theme = "system" | "light" | "dark";

export interface Preferences {
  theme: Theme;
  /** Police installée sur le PC, ou `null` pour celle de Régie. */
  font: string | null;
  zoom: number;
  calm: boolean;
  startPage: Section;
  platform: Platform;
  format: Format;
  style: Style;
  /** Volets modifiés, par nom. */
  panels: Partial<Record<string, { size: number; open: boolean }>>;
  /** Taille du texte en mode lecture, en pixels. */
  readerText: number;
  microphone: string | null;
  /** Les bords s'aimantent dans la ligne de temps. */
  magnet: boolean;
  /** `null` : reconnue automatiquement. */
  spokenLanguage: string | null;
}

const KEY = "regie-preferences";
export const DEFAULTS: Preferences = {
  theme: "system", font: null, zoom: 1, calm: false, startPage: "production", platform: "tiktok", format: "video", style: "editorial",
  panels: {}, readerText: 23, microphone: null, magnet: true, spokenLanguage: null,
};
export const ZOOM = { min: 0.8, max: 1.5, step: 0.1 };
const dark = window.matchMedia("(prefers-color-scheme: dark)");

function read(): Preferences {
  try {
    const former = localStorage.getItem("regie-theme");
    return { ...DEFAULTS, ...(former && { theme: former as Theme }), ...JSON.parse(localStorage.getItem(KEY) ?? "{}") };
  } catch {
    return DEFAULTS;
  }
}

let current = read();
const listeners = new Set<() => void>();

function apply() {
  const root = document.documentElement;
  root.dataset.theme = current.theme === "system" ? (dark.matches ? "dark" : "light") : current.theme;
  root.toggleAttribute("data-calm", current.calm);
  if (current.font) root.style.setProperty("--font", JSON.stringify(current.font));
  else root.style.removeProperty("--font");
}

export function setPreferences(patch: Partial<Preferences>) {
  const zoom = patch.zoom ?? current.zoom;
  // Les pas de 0,1 ne tombent pas juste en binaire.
  const next = { ...current, ...patch, zoom: Math.round(Math.min(ZOOM.max, Math.max(ZOOM.min, zoom)) * 10) / 10 };
  if (next.zoom !== current.zoom) void gateway.setZoom(next.zoom);
  current = next;
  localStorage.setItem(KEY, JSON.stringify(current));
  apply();
  listeners.forEach((run) => run());
}

export function initPreferences() {
  apply();
  if (current.zoom !== 1) void gateway.setZoom(current.zoom);
  dark.addEventListener("change", apply);
  window.addEventListener("keydown", (e) => {
    if (!(e.ctrlKey || e.metaKey)) return;
    const zoom = { "+": current.zoom + ZOOM.step, "=": current.zoom + ZOOM.step, "-": current.zoom - ZOOM.step, "0": 1 }[e.key];
    if (zoom === undefined) return;
    e.preventDefault();
    setPreferences({ zoom });
  });
}

const subscribe = (run: () => void) => {
  listeners.add(run);
  return () => void listeners.delete(run);
};
export const usePreferences = () => useSyncExternalStore(subscribe, () => current);
export const startPage = () => current.startPage;
