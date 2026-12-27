/** Textes et dessins posés sur la vidéo. Écrit le même SVG que `domain/card.rs` : l'atelier montre ce qui sera exporté. */
import type { Card, CardFont, Entrance, Figure } from "./types";
import type { Size } from "./picture";

export const PLAIN_CARD: Card = { figure: "text", text: "", font: "sans", size: 0.08, color: "#FFFFFF", backing: "none", back: "#1E1C1B", align: "center", path: "", thickness: 0.012 };

/** Noms déclarés dans `styles.css`, sur les fichiers utilisés par l'export. */
export const fontFamily: Record<CardFont, string> = { sans: "Regie Sans", serif: "Regie Serif", hand: "Regie Hand", code: "Regie Code" };

const LINE = 1.2;
const MARGIN = 0.4;
const BASELINE = 0.34;

type Point = [number, number];
const limit = (v: number, low: number, high: number) => Math.min(high, Math.max(low, v));
const n = (v: number) => v.toFixed(2);
const color = (hex: string, other: string) => (/^#[0-9a-f]{6}$/i.test(hex) ? hex : other);
// eslint-disable-next-line no-control-regex
const escape = (text: string) => text.replace(/[\u0000-\u001f\u007f-\u009f]/g, "").replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;");
export const linesOf = (text: string) => (text === "" ? [] : text.replace(/\r?\n$/, "").split("\n"));
const piecesOf = (line: string, byWord: boolean) => (byWord ? (line.match(/[^ ]* |[^ ]+$/g) ?? []) : Array.from(line));
export const wordCount = (text: string) => linesOf(text).reduce((sum, line) => sum + piecesOf(line, true).length, 0);

/** `unit` : petit côté de la vidéo. `shown` va de 0, rien, à 1, tout. */
export function cardSvg(card: Card, size: Size, unit: number, entrance: Entrance, shown: number): string {
  const { w, h } = size;
  const part = limit(shown, 0, 1);
  const small = Math.min(w, h);
  const letters = limit(card.size, 0.01, 1) * unit;
  let body = "";
  if (card.backing === "plate" && (card.figure === "text" || card.figure === "icon")) {
    const radius = Math.min(0.12 * small, card.figure === "text" ? 0.22 * letters : small);
    body += `<rect width="${n(w)}" height="${n(h)}" rx="${n(radius)}" fill="${color(card.back, "#1E1C1B")}"/>`;
  }
  if (card.figure === "text") body += textOf(card, size, letters, entrance === "words", part);
  else if (card.figure === "icon") body += iconOf(card, size, part);
  else if (card.figure === "block") body += `<rect width="${n(w * part)}" height="${n(h)}" fill="${color(card.color, "#FFFFFF")}"/>`;
  else body += strokesOf(card, size, unit, part);
  return `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 ${n(w)} ${n(h)}">${body}</svg>`;
}

const outline = (card: Card, width: number) =>
  card.backing === "outline" ? ` stroke="${color(card.back, "#1E1C1B")}" stroke-width="${n(width)}" stroke-linejoin="round" paint-order="stroke"` : "";

function textOf(card: Card, { w, h }: Size, size: number, byWord: boolean, shown: number): string {
  const lines = linesOf(card.text).map((line) => piecesOf(line, byWord));
  const [x, anchor] = card.align === "left" ? [MARGIN * size, "start"] : card.align === "right" ? [w - MARGIN * size, "end"] : [w / 2, "middle"];
  const total = lines.reduce((sum, line) => sum + line.length, 0);
  let passed = 0;
  let body = "";
  lines.forEach((line, i) => {
    const y = h / 2 + (i - (lines.length - 1) / 2) * LINE * size + BASELINE * size;
    // Ce qui n'est pas encore dit garde sa place : rien ne bouge.
    const spans: [number, string][] = [];
    for (const piece of line) {
      const ahead = shown * total - passed++;
      const seen = byWord ? limit(ahead, 0, 1) : ahead >= 1 ? 1 : 0;
      const last = spans.at(-1);
      if (last && last[0] === seen) last[1] += piece;
      else spans.push([seen, piece]);
    }
    body += `<text x="${n(x)}" y="${n(y)}" text-anchor="${anchor}" font-family="${fontFamily[card.font]}" font-size="${n(size)}" fill="${color(card.color, "#FFFFFF")}"${outline(card, 0.16 * size)} xml:space="preserve">`;
    body += spans.map(([seen, text]) => `<tspan fill-opacity="${n(seen)}" stroke-opacity="${n(seen)}">${escape(text)}</tspan>`).join("");
    body += "</text>";
  });
  return body;
}

let clips = 0;
function iconOf(card: Card, { w, h }: Size, shown: number): string {
  const margin = card.backing === "plate" ? 0.16 : 0.03;
  const side = Math.min(w, h) * (1 - 2 * margin);
  const id = `part${clips++}`;
  return `<clipPath id="${id}"><rect width="${n(256 * shown)}" height="256"/></clipPath><path clip-path="url(#${id})" transform="translate(${n((w - side) / 2)} ${n((h - side) / 2)}) scale(${(side / 256).toFixed(4)})" d="${card.path.replace(/[^0-9A-Za-z .,-]/g, "")}" fill="${color(card.color, "#FFFFFF")}"${outline(card, 14)}/>`;
}

function strokesOf(card: Card, { w, h }: Size, unit: number, shown: number): string {
  const thick = limit(card.thickness, 0.001, 0.2) * unit;
  const edge = 0.3 * thick;
  const inset = thick / 2 + edge;
  const shapes = figureOf(card.figure, Math.max(1, w - 2 * inset), Math.max(1, h - 2 * inset)).map((line) => line.map(([x, y]): Point => [inset + x, inset + y]));
  const path = trace(shapes, shown);
  if (!path) return "";
  const draw = (width: number, hex: string) => `<path d="${path}" fill="none" stroke="${hex}" stroke-width="${n(width)}" stroke-linecap="round" stroke-linejoin="round"/>`;
  return (card.backing === "outline" ? draw(thick + 2 * edge, color(card.back, "#1E1C1B")) : "") + draw(thick, color(card.color, "#FFFFFF"));
}

/** Traits d'une figure, dans l'ordre où la main les ferait. */
function figureOf(kind: Figure, w: number, h: number): Point[][] {
  const head = ([x, y]: Point, angle: number, size: number): Point[] => {
    const wing = (turn: number): Point => [x - size * Math.cos(angle + turn), y - size * Math.sin(angle + turn)];
    return [wing(0.6), [x, y], wing(-0.6)];
  };
  switch (kind) {
    case "arrow":
      return [[[0, h / 2], [w, h / 2]], head([w, h / 2], 0, Math.min(w * 0.45, h / 2 / Math.sin(0.6)))];
    case "curve": {
      const [a, b, c]: Point[] = [[0, h], [w * 0.1, h * 0.1], [w, h * 0.35]];
      const mix = (t: number, i: 0 | 1) => (1 - t) ** 2 * a[i] + 2 * t * (1 - t) * b[i] + t * t * c[i];
      return [Array.from({ length: 33 }, (_, i): Point => [mix(i / 32, 0), mix(i / 32, 1)]), head(c, Math.atan2(c[1] - b[1], c[0] - b[0]), Math.min(w, h) * 0.35)];
    }
    case "line":
      return [[[0, h / 2], [w, h / 2]]];
    case "box":
      return [[[0, 0], [w, 0], [w, h], [0, h], [0, 0]]];
    case "circle": {
      const at = (i: number) => (i / 72) * 2 * Math.PI - Math.PI / 2;
      return [Array.from({ length: 73 }, (_, i): Point => [(w / 2) * (1 + Math.cos(at(i))), (h / 2) * (1 + Math.sin(at(i)))])];
    }
    case "check":
      return [[[0, h * 0.55], [w * 0.36, h], [w, 0]]];
    case "cross":
      return [[[0, 0], [w, h]], [[w, 0], [0, h]]];
    default:
      return [];
  }
}

/** Début des traits, jusqu'à la part `shown` de leur longueur. */
function trace(shapes: Point[][], shown: number): string {
  const far = (a: Point, b: Point) => Math.hypot(b[0] - a[0], b[1] - a[1]);
  const pairs = (shape: Point[]) => shape.slice(1).map((b, i): [Point, Point] => [shape[i], b]);
  let left = shapes.flatMap(pairs).reduce((sum, [a, b]) => sum + far(a, b), 0) * shown;
  let path = "";
  for (const shape of shapes) {
    if (left <= 0) break;
    path += `M${n(shape[0][0])} ${n(shape[0][1])}`;
    for (const [a, b] of pairs(shape)) {
      if (left <= 0) break;
      const long = far(a, b);
      const part = long > 0 ? Math.min(1, left / long) : 1;
      path += `L${n(a[0] + (b[0] - a[0]) * part)} ${n(a[1] + (b[1] - a[1]) * part)}`;
      left -= long;
    }
  }
  return path;
}

let ruler: CanvasRenderingContext2D | null = null;
/** Largeur d'un texte pour des lettres de taille 1. */
async function widthOf(font: CardFont): Promise<(text: string) => number> {
  const face = `100px "${fontFamily[font]}"`;
  await document.fonts.load(face, "Aé0").catch(() => undefined);
  ruler ??= document.createElement("canvas").getContext("2d");
  return (text) => {
    if (!ruler) return text.length * 0.6;
    ruler.font = face;
    return ruler.measureText(text).width / 100;
  };
}

/** Coupe les lignes trop longues pour l'écran, puis donne au calque la taille de son texte. `frame` est en parts de la hauteur. */
export async function fitText(card: Card, frame: Size): Promise<{ card: Card; w: number; h: number }> {
  const width = await widthOf(card.font);
  const unit = Math.min(frame.w, frame.h);
  const room = (0.92 * frame.w) / (card.size * unit) - 2 * MARGIN;
  const folded = linesOf(card.text).flatMap((line) => {
    if (width(line) <= room) return [line];
    const made: string[] = [];
    for (const word of line.split(" ")) {
      const longer = made.length > 0 ? `${made.at(-1)} ${word}` : word;
      if (made.length > 0 && width(longer) <= room) made[made.length - 1] = longer;
      else made.push(word);
    }
    return made;
  });
  const widest = Math.max(1, ...folded.map(width));
  const size = card.size * unit;
  return {
    card: { ...card, text: folded.join("\n") },
    w: ((widest + 2 * MARGIN) * size) / frame.w,
    h: ((Math.max(1, folded.length) * LINE + 0.3) * size) / frame.h,
  };
}
