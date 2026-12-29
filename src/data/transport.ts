/** Chemin vers Rust : direct dans la fenêtre, par le réseau dans un téléphone. */
import { invoke as invokeHere } from "@tauri-apps/api/core";
import { listen as listenHere } from "@tauri-apps/api/event";

export interface Transport {
  invoke: <T>(command: string, args?: Record<string, unknown>) => Promise<T>;
  listen: <T>(event: string, run: (event: { payload: T }) => void) => Promise<() => void>;
}

let current: Transport = { invoke: invokeHere, listen: listenHere };
export const setTransport = (transport: Transport) => void (current = transport);

export const invoke: Transport["invoke"] = (command, args) => current.invoke(command, args);
export const listen: Transport["listen"] = (event, run) => current.listen(event, run);
