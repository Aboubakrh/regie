/** Liaison entre ce téléphone et le PC. Rien d'autre ne parle au réseau. */
import { useSyncExternalStore } from "react";
import type { Transport } from "../data/transport";
import { digest, hex, sign } from "./sign";

interface Pass {
  id: string;
  key: string;
}
/** `lost` : le PC ne répond pas, on réessaie. `closed` : ce téléphone n'est pas accepté. */
export type LinkState = "joining" | "open" | "lost" | "closed";

const KEEP = "regie-liaison";
let pass: Pass | null = null;
let ahead = 0;
let state: LinkState = "joining";
let reason = "";
const watchers = new Set<() => void>();
const heard = new Map<string, Set<(event: { payload: never }) => void>>();

function become(next: LinkState, why = "") {
  if (state === next && reason === why) return;
  [state, reason] = [next, why];
  watchers.forEach((run) => run());
}
const subscribe = (run: () => void) => {
  watchers.add(run);
  return () => void watchers.delete(run);
};
export const useLink = () => useSyncExternalStore(subscribe, () => state);
export const closedReason = () => reason;

const UNREACHABLE = "Ton PC ne répond pas. Vérifie que Régie est ouvert et que le Wi-Fi est le même.";
const REFUSED = "Ce téléphone n’est plus accepté par ton PC. Affiche un nouveau code dans Régie, page Appareils, puis vise-le.";

/** L'heure du téléphone peut être décalée : les signatures suivent celle du PC. */
async function setClock() {
  const answer = await fetch("/heure", { cache: "no-store" });
  ahead = Number(await answer.json()) - Date.now();
}

function headers(method: string, target: string, content: string): Record<string, string> {
  const moment = String(Math.round(Date.now() + ahead));
  const nonce = hex(crypto.getRandomValues(new Uint8Array(16)));
  return { "X-Telephone": pass!.id, "X-Moment": moment, "X-Numero": nonce, "X-Signature": sign(pass!.key, [method, target, moment, nonce, content].join("\n")) };
}

async function send(method: "GET" | "POST", target: string, body?: string, signal?: AbortSignal): Promise<Response> {
  if (!pass) throw REFUSED;
  const ask = () => fetch(target, { method, body, signal, cache: "no-store", headers: headers(method, target, digest(body ?? "")) });
  let answer: Response;
  try {
    answer = await ask();
    if (answer.status === 401) {
      await setClock();
      answer = await ask();
    }
  } catch {
    become("lost");
    throw UNREACHABLE;
  }
  if (answer.status === 401) {
    become("closed", REFUSED);
    throw REFUSED;
  }
  become("open");
  if (!answer.ok) throw await answer.text();
  return answer;
}

export const transport: Transport = {
  async invoke<T>(command: string, args: Record<string, unknown> = {}) {
    if (command === "media_url") return `/media/${sign(pass!.key, "media")}` as T;
    const answer = await send("POST", `/action/${command}`, JSON.stringify(args));
    return (command === "color_table" ? answer.arrayBuffer() : answer.json()) as Promise<T>;
  },
  async listen(event, run) {
    const runs = heard.get(event) ?? new Set();
    heard.set(event, runs.add(run as never));
    return () => void runs.delete(run as never);
  },
};

const tell = (event: string, payload?: unknown) => heard.get(event)?.forEach((run) => run({ payload: payload as never }));
const pause = (ms: number) => new Promise((done) => setTimeout(done, ms));

/** Attend les nouvelles du PC, l'une après l'autre. */
async function follow() {
  let revision = 0;
  const everything = ["records-changed", "media-changed", "jobs-changed", "speech-changed"];
  while (state !== "closed") {
    // Un téléphone rangé dans une poche n'a rien à demander.
    if (document.hidden) {
      await pause(1000);
      continue;
    }
    // Une veille coupe la liaison sans prévenir : on n'attend pas la réponse pour toujours.
    const limit = new AbortController();
    const timer = setTimeout(() => limit.abort(), 35_000);
    try {
      const news = await (await send("GET", `/nouvelles/${revision}`, undefined, limit.signal)).json();
      const topics: string[] = revision === 0 ? everything : news.topics;
      revision = news.revision;
      topics.forEach((topic) => tell(topic));
      news.messages.forEach((text: string) => tell("message", text));
    } catch {
      revision = 0;
      await pause(2500);
    }
    clearTimeout(timer);
  }
}

const deviceName = () => {
  const agent = navigator.userAgent;
  const kind = /iPhone/.test(agent) ? "iPhone" : /iPad/.test(agent) || (/Macintosh/.test(agent) && navigator.maxTouchPoints > 1) ? "iPad" : /Android/.test(agent) ? (/Mobile/.test(agent) ? "Téléphone Android" : "Tablette Android") : "Navigateur";
  // Deux téléphones pareils se distinguent dans la liste du PC.
  return `${kind} ${hex(crypto.getRandomValues(new Uint8Array(1))).toUpperCase()}`;
};

async function pair(secret: string) {
  const name = deviceName();
  const answer = await fetch("/lier", { method: "POST", body: JSON.stringify({ name, proof: sign(secret, `lier\n${name}`) }) });
  if (!answer.ok) throw "Ce code a expiré ou a déjà servi. Affiche un nouveau code sur ton PC.";
  const id: string = await answer.json();
  // Relié de nouveau, ce téléphone ne laisse pas son ancienne place dans la liste.
  const former = pass;
  if (former) await send("POST", "/action/quitter", "{}").catch(() => {});
  pass = { id, key: sign(secret, `cle\n${id}`) };
  localStorage.setItem(KEEP, JSON.stringify(pass));
}

export async function join() {
  try {
    pass = JSON.parse(localStorage.getItem(KEEP) ?? "null");
  } catch {
    pass = null;
  }
  const secret = /^#([0-9a-f]{64})$/.exec(location.hash)?.[1];
  if (secret) window.history.replaceState(null, "", "/");
  try {
    await setClock();
    if (secret) await pair(secret);
  } catch (e) {
    if (!pass) return become("closed", typeof e === "string" ? e : UNREACHABLE);
  }
  if (!pass) return become("closed", "Affiche le code sur ton PC, puis vise-le avec l’appareil photo de ce téléphone.");
  become("open");
  void follow();
}

export async function leave() {
  await send("POST", "/action/quitter", "{}").catch(() => {});
  localStorage.removeItem(KEEP);
  pass = null;
  become("closed", "Ce téléphone n’est plus relié. Affiche un code sur ton PC pour le relier de nouveau.");
}

export const downloadUrl = (assetId: string) => `/media/${sign(pass?.key ?? "", "media")}/telecharger/${assetId}`;

/** Envoie un fichier du téléphone. `fetch` ne dit pas où en est l'envoi. */
export function upload<T>(contentId: string, file: File, onProgress: (part: number) => void, signal: AbortSignal): Promise<T> {
  // Le navigateur réécrit certaines lettres de l'adresse : on signe celle qui part vraiment.
  const url = new URL(`/envoyer/${contentId}?nom=${encodeURIComponent(file.name)}`, location.origin);
  return new Promise((done, fail) => {
    const request = new XMLHttpRequest();
    request.open("POST", url);
    for (const [name, value] of Object.entries(headers("POST", url.pathname + url.search, "flux"))) request.setRequestHeader(name, value);
    request.upload.onprogress = (e) => onProgress(e.total ? e.loaded / e.total : 0);
    request.onload = () => (request.status === 200 ? done(JSON.parse(request.responseText)) : fail(request.responseText || "Envoi refusé"));
    request.onerror = () => fail("L’envoi s’est arrêté. Garde cette page ouverte et recommence.");
    request.onabort = () => fail("Envoi arrêté");
    signal.addEventListener("abort", () => request.abort());
    request.send(file);
  });
}
