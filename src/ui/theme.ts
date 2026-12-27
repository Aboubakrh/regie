import { useEffect, useState } from "react";

export type Theme = "system" | "light" | "dark";
const KEY = "regie-theme";
const dark = window.matchMedia("(prefers-color-scheme: dark)");

function stored(): Theme {
  const value = localStorage.getItem(KEY);
  return value === "light" || value === "dark" ? value : "system";
}

function apply(theme: Theme) {
  const resolved = theme === "system" ? (dark.matches ? "dark" : "light") : theme;
  document.documentElement.dataset.theme = resolved;
}

/** À appeler avant le premier rendu, pour éviter un flash clair. */
export const initTheme = () => apply(stored());

export function useTheme() {
  const [theme, setTheme] = useState(stored);
  useEffect(() => {
    localStorage.setItem(KEY, theme);
    const sync = () => apply(theme);
    sync();
    dark.addEventListener("change", sync);
    return () => dark.removeEventListener("change", sync);
  }, [theme]);
  return [theme, setTheme] as const;
}
