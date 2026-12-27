/** Écrit les dessins de l'atelier dans un fichier, que `tests/cards.rs` compare à ceux de l'export. */
// @ts-expect-error : ce script tourne avec Node, hors de l'app.
import { writeFileSync } from "node:fs";
import { cardSvg, PLAIN_CARD } from "../src/domain/card";
import type { Card, Entrance } from "../src/domain/types";

const cards: Partial<Card>[] = [
  { text: "Un index\nva <plus> vite & bien", backing: "plate", back: "#2E4A96" },
  { text: "  deux  espaces\n\nligne vide\n", backing: "outline", align: "left", font: "code" },
  { text: "À droite", align: "right", font: "hand", color: "rouge" },
  { figure: "icon", path: "M0,0H256V256Z\"/>", backing: "plate" },
  { figure: "icon", path: "M0,0H256V256Z", backing: "outline", color: "#ff5c5c" },
  ...(["arrow", "curve", "line", "box", "circle", "block", "check", "cross"] as const).map((figure) => ({ figure, backing: "outline" as const, thickness: 0.013 })),
];
const sizes: [number, number][] = [[402.4, 151.2], [90, 640]];
const cases = cards.flatMap((change) =>
  sizes.flatMap(([w, h]) =>
    (["write", "words"] as Entrance[]).flatMap((entrance) =>
      [0, 0.37, 1].map((shown) => {
        const card = { ...PLAIN_CARD, ...change };
        // Le nom de la police et le numéro de découpe sont propres à l'atelier.
        const svg = cardSvg(card, { w, h }, 1080, entrance, shown).replace(/font-family="[^"]*"/g, 'font-family="F"').replace(/part\d+/g, "part");
        return { card, w, h, entrance, shown, svg };
      }),
    ),
  ),
);
writeFileSync("src-tauri/tests/cartes.json", JSON.stringify(cases));
