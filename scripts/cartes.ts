/** Écrit les dessins de l'atelier dans un fichier, que `tests/cards.rs` compare à ceux de l'export. */
// @ts-expect-error : ce script tourne avec Node, hors de l'app.
import { writeFileSync } from "node:fs";
import { cardSvg, PLAIN_CARD } from "../src/domain/card";
import { refit } from "../src/domain/formats";
import type { Aspect, Card, CodeStep, Entrance } from "../src/domain/types";

const cards: Partial<Card>[] = [
  { text: "Un index\nva <plus> vite & bien", backing: "plate", back: "#2E4A96" },
  { text: "  deux  espaces\n\nligne vide\n", backing: "outline", align: "left", font: "code" },
  { text: "À droite", align: "right", font: "hand", color: "rouge" },
  { figure: "icon", path: "M0,0H256V256Z\"/>", backing: "plate" },
  { figure: "icon", path: "M0,0H256V256Z", backing: "outline", color: "#ff5c5c" },
  ...(["arrow", "curve", "line", "box", "circle", "block", "check", "cross"] as const).map((figure) => ({ figure, backing: "outline" as const, thickness: 0.013 })),
];
const text = "/* un\ndeux */ const âge = 12.5; // <fin>\n\tsaluer(\"Awa \\\" &\", `ici\nlà ${âge}`)\nreturn Vec::new()";
const steps: CodeStep[] = [
  { action: "write", atMs: 1500, lengthMs: 900, from: 3, to: 3, text: "" },
  { action: "write", atMs: -200, lengthMs: 2000, from: 1, to: 5, text: "" },
  { action: "mark", atMs: 1000, lengthMs: 2100, from: 2, to: 3, text: "" },
  { action: "cut", atMs: 2650, lengthMs: 0, from: 1, to: 1, text: "" },
  { action: "result", atMs: 2900, lengthMs: 0, from: 0, to: 0, text: "Bonjour\n<Awa>" },
];
const codes = ["app.ts", "", "a.py", "page.html", "q.SQL", "App.tsx"].map((name, i): Partial<Card> => ({ figure: "code", size: 0.03, text: i === 3 ? "<!-- a\nb --><p class=\"x\">l'eau</p>\n<Bloc />" : i === 4 ? "SELECT nom -- tout\nFROM t WHERE x = 'é'" : text, code: { name, dark: i % 2 === 1, steps } }));
cards.push(...codes);
const sizes: [number, number][] = [[402.4, 151.2], [90, 640]];
const cases = cards.flatMap((change) =>
  sizes.flatMap(([w, h]) =>
    (["write", "words"] as Entrance[]).flatMap((entrance) =>
      (change.code ? [0, 0.4, 0.68, 0.93, 1] : [0, 0.37, 1]).map((shown) => {
        const at = shown * 3000;
        const card = { ...PLAIN_CARD, ...change };
        // Le nom de la police et le numéro de découpe sont propres à l'atelier.
        const svg = cardSvg(card, { w, h }, 1080, entrance, shown, at).replace(/font-family="[^"]*"/g, 'font-family="F"').replace(/part\d+/g, "part");
        return { card, w, h, entrance, shown, at, svg };
      }),
    ),
  ),
);
writeFileSync("src-tauri/tests/cartes.json", JSON.stringify(cases));

const aspects: Aspect[] = ["portrait", "square", "landscape"];
const boxes = [[0.5, 0.5, 1, 1], [0.5, 0.275, 1, 0.55], [0.275, 0.5, 0.55, 1], [0.5, 0.12, 0.8, 0.1], [0.9, 0.95, 0.15, 0.08], [0.5, 0.5, 0.96, 0.3], [1.1, 0.5, 0.4, 0.4], [0.3, 0.6, 0.3, 0.95]];
const formats = aspects.flatMap((from) => aspects.flatMap((to) => boxes.map(([x, y, w, h]) => ({ from, to, box: [x, y, w, h], ...refit({ x, y, w, h }, from, to) }))));
writeFileSync("src-tauri/tests/formats.json", JSON.stringify(formats));
