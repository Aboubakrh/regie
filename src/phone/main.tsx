import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import { QueryClientProvider } from "@tanstack/react-query";
import { queryClient } from "../data/hooks";
import { setTransport } from "../data/transport";
import { ToastProvider } from "../ui/feedback";
import { initPreferences } from "../ui/preferences";
import { join, transport } from "./link";
import { PhoneApp } from "./PhoneApp";
import "../styles.css";
import "./phone.css";

setTransport(transport);
initPreferences();
// Un nouveau code visé pendant que la page est déjà ouverte.
window.addEventListener("hashchange", () => location.hash && location.reload());
void join();

createRoot(document.getElementById("root")!).render(
  <StrictMode>
    <QueryClientProvider client={queryClient}>
      <ToastProvider>
        <PhoneApp />
      </ToastProvider>
    </QueryClientProvider>
  </StrictMode>,
);
