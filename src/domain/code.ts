/** Un éditeur de code dessiné. Écrit le même SVG que `domain/code.rs` : l'atelier montre ce qui sera exporté. */
import { escape, limit, linesOf, n } from "./svg";
import type { Code, CodeAction, CodeStep } from "./types";
import type { Size } from "./picture";

/** Mesures en parts de la taille des lettres. La police a une largeur fixe. */
const CHAR = 0.6;
const LINE = 1.55;
const SIDE = 0.9;
const GAP = 1.1;
const TOP = 0.7;
const HEAD = 2.3;
const PANEL = 1.9;
const FOOT = 0.6;
const BASE = 0.34;

/** Durée des passages, en millisecondes. */
const FADE = 200;
const CUTTING = 600;
const ARRIVAL = 250;

type Kind = "plain" | "key" | "text" | "number" | "name" | "comment";
interface Theme {
  page: string;
  panel: string;
  line: string;
  muted: string;
  accent: string;
  gone: string;
  letters: Record<Kind, string>;
}
const LIGHT: Theme = { page: "#FBFAF6", panel: "#F0EDE4", line: "#D9D5C9", muted: "#8B877D", accent: "#2E4A96", gone: "#C0392B", letters: { plain: "#1E1C1B", key: "#9E4230", text: "#3B6B4B", number: "#8A5A00", name: "#2E4A96", comment: "#8B877D" } };
const DARK: Theme = { page: "#1B1C1E", panel: "#26272A", line: "#3A3B3F", muted: "#85847F", accent: "#8FB4FF", gone: "#FF7A6B", letters: { plain: "#E9E7E1", key: "#F0987F", text: "#A9C99A", number: "#E3C07A", name: "#8FB4FF", comment: "#85847F" } };

const KEYS = new Set("abstract and as async await bool break case catch char class const continue crate def default del delete do double elif else enum except export extends extern false False final finally float fn for foreach from func function go if impl implements import in instanceof int interface is lambda let long loop match mod move mut namespace new nil None not null of or override package pass private protected pub public raise readonly return self Self static struct super switch this throw throws trait true True try type typeof undefined union unsafe unsigned use using var virtual void when where while with yield echo fi then done".split(" "));
const SQL = new Set("select from where insert into values update set delete join left right inner outer on group by order having limit create table primary foreign key references index and or not null as distinct union all drop alter add exists in is like between desc asc default".split(" "));

const rows = (text: string) => linesOf(text).map((line) => Array.from(line.replace(/\r/g, "").replace(/\t/g, "  ")));
const ease = (v: number) => {
  const t = limit(v, 0, 1);
  return t * t * (3 - 2 * t);
};
const isWord = (c: string | undefined) => c !== undefined && /[\p{Alphabetic}0-9_$]/u.test(c);

/** Découpe chaque ligne en morceaux de même couleur. */
function colored(lines: string[][], name: string): [Kind, string][][] {
  const extension = name.split(".").at(-1)!.toLowerCase();
  const is = (list: string) => list.split(" ").includes(extension);
  const hash = is("py sh bash zsh rb yml yaml toml dockerfile env r terminal");
  const sql = is("sql");
  const markup = is("html xml vue svelte svg");
  const tags = markup || is("jsx tsx");
  const mark = hash ? "#" : sql || is("lua") ? "--" : markup || is("css") ? "" : "//";
  const block = markup ? ["<!--", "-->"] : hash ? ["", ""] : ["/*", "*/"];
  // Ce qui ferme un commentaire ou un texte commencé plus haut.
  let open: [Kind, string] | null = null;
  return lines.map((c) => {
    const done: [Kind, string][] = [];
    const starts = (i: number, what: string) => what !== "" && Array.from(what).every((x, k) => c[i + k] === x);
    const endOf = (from: number, what: string) => {
      for (let i = from; i < c.length; i++) if (starts(i, what)) return i + what.length;
      return -1;
    };
    const until = (from: number, stop: (x: string) => boolean) => {
      let k = from;
      while (k < c.length && !stop(c[k])) k++;
      return k;
    };
    /** Va jusqu'à `close`, ou laisse ouvert pour la ligne suivante. */
    const reach = (from: number, kind: Kind, close: string): [Kind, number] => {
      const end = endOf(from, close);
      open = end < 0 ? [kind, close] : null;
      return [kind, end < 0 ? c.length : end];
    };
    const next = (i: number): [Kind, number] => {
      if (open) return reach(i, open[0], open[1]);
      if (starts(i, mark)) return ["comment", c.length];
      if (starts(i, block[0])) return reach(i + block[0].length, "comment", block[1]);
      if (hash && starts(i, '"""')) return reach(i + 3, "text", '"""');
      if (c[i] === '"' || c[i] === "`" || (c[i] === "'" && !markup)) {
        let end = i + 1;
        while (end < c.length && c[end] !== c[i]) end += c[end] === "\\" ? 2 : 1;
        if (end < c.length) return ["text", end + 1];
        if (c[i] !== "`") return ["plain", i + 1];
        open = ["text", "`"];
        return ["text", c.length];
      }
      if (/[0-9]/.test(c[i])) return ["number", until(i, (x) => !isWord(x) && x !== ".")];
      if (!isWord(c[i])) return ["plain", i + 1];
      const end = until(i, (x) => !isWord(x));
      const text = c.slice(i, end).join("");
      const before = c[i - 1] === "/" ? i - 2 : i - 1;
      const tag = tags && c[before] === "<" && !isWord(c[before - 1]);
      if (tag || (sql ? SQL.has(text.toLowerCase()) : !markup && KEYS.has(text))) return ["key", end];
      return [c[end] === "(" ? "name" : !markup && /\p{Uppercase}/u.test(c[i]) ? "number" : "plain", end];
    };
    for (let i = 0; i < c.length; ) {
      const [kind, to] = next(i);
      const text = c.slice(i, to).join("");
      const last = done.at(-1);
      if (last?.[0] === kind) last[1] += text;
      else done.push([kind, text]);
      i = to;
    }
    return done;
  });
}

interface Line {
  /** De 0, absente, à 1. */
  room: number;
  /** Lettres déjà tapées. */
  typed: number;
  mark: number;
  gone: number;
}
const covers = (s: CodeStep, i: number) => s.from <= i + 1 && i < s.to;
const of = (code: Code, action: CodeAction) => code.steps.filter((s) => s.action === action);

/** État de chaque ligne, et celle où se trouve le curseur. */
function stateOf(code: Code, lines: string[][], at: number): { state: Line[]; caret: number } {
  const state = lines.map((l): Line => ({ room: 1, typed: l.length, mark: 0, gone: 0 }));
  const writes = of(code, "write");
  let caret = -1;
  // Une ligne n'est tapée qu'une fois, par la première étape qui la demande.
  const owners = lines.map((_, i) => writes.findIndex((s) => covers(s, i)));
  writes.forEach((step, k) => {
    const own = lines.flatMap((_, i) => (owners[i] === k ? [i] : []));
    const since = at - step.atMs;
    const part = since < 0 ? -1 : step.lengthMs === 0 ? 1 : Math.min(1, since / step.lengthMs);
    const typed = part * own.reduce((sum, i) => sum + lines[i].length + 1, 0);
    let before = 0;
    for (const i of own) {
      state[i].room = part >= 0 && typed >= before ? 1 : 0;
      state[i].typed = Math.floor(limit(typed - before, 0, lines[i].length));
      if (state[i].room > 0 && part < 1) caret = i;
      before += lines[i].length + 1;
    }
  });
  for (const step of code.steps) {
    const since = at - step.atMs;
    state.forEach((line, i) => {
      if (!covers(step, i)) return;
      if (step.action === "mark") line.mark = Math.max(line.mark, limit(Math.min(since / FADE, (step.lengthMs - since) / FADE), 0, 1));
      if (step.action === "cut") {
        const part = since / CUTTING;
        line.gone = Math.max(line.gone, limit(part * 2.5, 0, 1));
        line.room *= 1 - ease(part * 2 - 1);
      }
    });
  }
  return { state, caret };
}

/** Place qu'il faut à tout le code, en parts de la taille des lettres. */
function measure(code: Code, text: string) {
  const lines = rows(text);
  const results = of(code, "result").map((step) => ({ step, lines: rows(step.text) }));
  const tallest = Math.max(0, ...results.map((r) => r.lines.length));
  const widest = Math.max(8, ...lines.map((l) => l.length), ...results.flatMap((r) => r.lines.map((l) => l.length)));
  const digits = String(lines.length).length;
  const start = SIDE + digits * CHAR + GAP;
  const head = code.name.trim() === "" ? 0 : HEAD;
  const panel = results.length === 0 ? 0 : PANEL + tallest * LINE + FOOT;
  return { lines, results, digits, start, head, panel, w: start + widest * CHAR + SIDE, h: head + 2 * TOP + lines.length * LINE + panel };
}

/** `letters` : taille voulue des lettres. Elles rapetissent pour que tout le code tienne. */
export function codeSvg(code: Code, text: string, { w, h }: Size, letters: number, family: string, at: number): string {
  const theme = code.dark ? DARK : LIGHT;
  const { lines, results, digits, start, head, panel, ...need } = measure(code, text);
  const size = Math.min(letters, w / need.w, h / need.h);
  const edge = 0.07 * size;
  const wide = n(w - 2 * edge);
  const font = (s: number) => `font-family="${family}" font-size="${n(s)}" xml:space="preserve"`;
  let out = `<rect width="${n(w)}" height="${n(h)}" rx="${n(0.5 * size)}" fill="${theme.line}"/><rect x="${n(edge)}" y="${n(edge)}" width="${wide}" height="${n(h - 2 * edge)}" rx="${n(0.43 * size)}" fill="${theme.page}"/>`;
  if (head > 0) {
    const long = Array.from(code.name).length * CHAR * 0.85;
    out += `<text x="${n(SIDE * size)}" y="${n((HEAD / 2 + BASE * 0.85) * size)}" ${font(0.85 * size)} fill="${theme.letters.plain}">${escape(code.name)}</text><rect x="${n(edge)}" y="${n(HEAD * size)}" width="${wide}" height="${n(edge)}" fill="${theme.line}"/><rect x="${n(SIDE * size)}" y="${n((HEAD - 0.07) * size)}" width="${n(long * size)}" height="${n(0.14 * size)}" fill="${theme.accent}"/>`;
  }
  const { state, caret } = stateOf(code, lines, at);
  const strongest = Math.max(0, ...state.map((l) => l.mark));
  const pieces = colored(lines, code.name);
  let top = head + TOP;
  let number = 0;
  state.forEach((line, i) => {
    if (line.room <= 0) return;
    number++;
    const tall = LINE * line.room;
    for (const [strength, hex] of [[line.mark, theme.accent], [line.gone, theme.gone]] as const) {
      if (strength > 0) out += `<rect x="${n(edge)}" y="${n(top * size)}" width="${wide}" height="${n(tall * size)}" fill="${hex}" fill-opacity="${n(0.14 * strength)}"/><rect x="${n(edge)}" y="${n(top * size)}" width="${n(0.22 * size)}" height="${n(tall * size)}" fill="${hex}" fill-opacity="${n(strength)}"/>`;
    }
    const base = (top + tall / 2 + BASE) * size;
    const clear = (1 - 0.65 * (strongest - line.mark)) * line.room;
    out += `<g opacity="${n(clear)}"><text x="${n((SIDE + digits * CHAR) * size)}" y="${n(base)}" text-anchor="end" ${font(size)} fill="${theme.muted}">${number}</text><text x="${n(start * size)}" y="${n(base)}" ${font(size)}>`;
    let left = line.typed;
    for (const [kind, all] of pieces[i]) {
      const seen = Array.from(all).slice(0, left);
      left -= seen.length;
      if (seen.length > 0) out += `<tspan fill="${theme.letters[kind]}">${escape(seen.join(""))}</tspan>`;
    }
    out += "</text></g>";
    if (caret === i) out += `<rect x="${n((start + line.typed * CHAR) * size)}" y="${n(base - 0.85 * size)}" width="${n(0.1 * size)}" height="${n(1.1 * size)}" fill="${theme.accent}"/>`;
    top += tall;
  });
  const shown = results.filter((r) => at >= r.step.atMs).reduce<(typeof results)[number] | null>((best, r) => (!best || r.step.atMs >= best.step.atMs ? r : best), null);
  if (shown) {
    const come = ease((at - shown.step.atMs) / ARRIVAL);
    const y = h - (panel - 0.5 * (1 - come)) * size;
    out += `<g opacity="${n(come)}"><rect x="${n(edge)}" y="${n(y)}" width="${wide}" height="${n(h - edge - y)}" rx="${n(0.43 * size)}" fill="${theme.panel}"/><rect x="${n(edge)}" y="${n(y)}" width="${wide}" height="${n(edge)}" fill="${theme.line}"/><text x="${n(SIDE * size)}" y="${n(y + 1.25 * size)}" ${font(0.8 * size)} fill="${theme.muted}">Résultat</text>`;
    shown.lines.forEach((line, i) => {
      out += `<text x="${n(SIDE * size)}" y="${n(y + (PANEL + (i + 0.5) * LINE + BASE) * size)}" ${font(size)} fill="${theme.letters.plain}">${escape(line.join(""))}</text>`;
    });
    out += "</g>";
  }
  return out;
}

/** Lettres trop petites pour être lues sur un téléphone, en part du petit côté de la vidéo. */
export const SMALL_LETTERS = 0.026;
/** Taille voulue quand la place ne manque pas. */
const WANTED = 0.042;

/** Taille de l'éditeur pour ce code. `frame` est en parts de la hauteur. */
export function fitCode(code: Code, text: string, frame: Size, wanted = WANTED): { size: number; w: number; h: number } {
  const need = measure(code, text);
  const unit = Math.min(frame.w, frame.h);
  const letters = Math.min(wanted * unit, (0.94 * frame.w) / need.w, (0.86 * frame.h) / need.h);
  // Un éditeur étroit au milieu de l'écran fait vide.
  return { size: letters / unit, w: Math.max(need.w * letters, 0.8 * unit) / frame.w, h: (need.h * letters) / frame.h };
}

/** Temps de frappe agréable à suivre. */
export const typing = (text: string) => limit(Math.round(text.length * 38), 400, 12_000);

/** Quand le code change, chaque étape garde ses lignes. */
export function followText(steps: CodeStep[], before: string, after: string): CodeStep[] {
  const [a, b] = [linesOf(before), linesOf(after)];
  let head = 0;
  while (head < a.length && head < b.length && a[head] === b[head]) head++;
  let tail = 0;
  while (tail < a.length - head && tail < b.length - head && a[a.length - 1 - tail] === b[b.length - 1 - tail]) tail++;
  const by = b.length - a.length;
  return steps.flatMap((step) => {
    if (step.action === "result") return [step];
    if (step.from <= 1 && step.to >= a.length) return [{ ...step, from: 1, to: Math.max(1, b.length), lengthMs: step.action === "write" ? typing(after) : step.lengthMs }];
    const from = step.from > a.length - tail ? step.from + by : step.from;
    const to = step.to > head ? step.to + by : step.to;
    return to < from || from > b.length ? [] : [{ ...step, from, to }];
  });
}

/** Une nouvelle étape passe avant les anciennes : ses lignes ne sont plus tapées ailleurs. */
export function addStep(steps: CodeStep[], step: CodeStep, lines: number): CodeStep[] {
  if (step.action !== "write") return [...steps, step];
  const writes = [step, ...steps.filter((s) => s.action === "write")];
  const owners = new Set(Array.from({ length: lines }, (_, i) => writes.findIndex((s) => covers(s, i))));
  return [...writes.filter((_, k) => owners.has(k)), ...steps.filter((s) => s.action !== "write")];
}

/** Ce qui précède une coupe est déjà fait. */
export const shiftSteps = (code: Code | null | undefined, by: number): Code | null => (code ? { ...code, steps: code.steps.map((s) => ({ ...s, atMs: Math.round(s.atMs - by) })) } : null);

const SAMPLE = `function saluer(nom) {
  return "Bonjour " + nom;
}

saluer("Awa");`;
export const SAMPLE_CODE: { text: string; code: Code } = {
  text: SAMPLE,
  code: { name: "app.js", dark: false, steps: [{ action: "write", atMs: 300, lengthMs: typing(SAMPLE), from: 1, to: 5, text: "" }] },
};
