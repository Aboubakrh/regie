import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import { isTauri } from "@tauri-apps/api/core";
import { QueryClientProvider } from "@tanstack/react-query";
import { App } from "./app/App";
import { queryClient } from "./data/hooks";
import { ToastProvider } from "./ui/feedback";
import { initTheme } from "./ui/theme";
import "./styles.css";

initTheme();
// `npm run dev` seul : des données d'exemple remplacent Rust dans le navigateur.
if (import.meta.env.DEV && !isTauri()) (await import("./data/browserDemo")).startDemo();

// Sans cela, un fichier lâché au mauvais endroit remplacerait toute l'application.
for (const type of ["dragover", "drop"]) window.addEventListener(type, (e) => e.preventDefault());

createRoot(document.getElementById("root")!).render(
  <StrictMode>
    <QueryClientProvider client={queryClient}>
      <ToastProvider>
        <App />
      </ToastProvider>
    </QueryClientProvider>
  </StrictMode>,
);
