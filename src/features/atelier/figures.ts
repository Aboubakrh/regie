import {
  ArrowsClockwise, Bell, BookOpen, Brain, Bug, Calendar, Camera, ChartBar, ChartLineUp, ChatCircle, Clock, Cloud, Code, Cpu, CreditCard, Database, Desktop, DeviceMobile, DownloadSimple, Envelope, File, Folder, Gear, GitBranch, Globe,
  GraduationCap, HardDrives, Heart, House, Key, Laptop, Lightbulb, Lightning, Link, Lock, MagnifyingGlass, MapPin, Microphone, Money, Package, Play, Plug, Question, Robot, Rocket, Shield, ShoppingCart, Star, Terminal, ThumbsUp, Trophy,
  UploadSimple, User, Users, Warning, WifiHigh, type Icon,
} from "@phosphor-icons/react";
import type { Card, Entrance, Figure, Patch } from "../../domain/types";
import { PLAIN_CARD, wordCount } from "../../domain/card";
import { SAMPLE_CODE } from "../../domain/code";
import type { Size } from "../../domain/picture";

export const PICTOGRAMS: [string, Icon][] = [
  ["Ordinateur", Desktop], ["Portable", Laptop], ["Téléphone", DeviceMobile], ["Serveur", HardDrives], ["Base de données", Database], ["Nuage", Cloud], ["Processeur", Cpu], ["Code", Code], ["Terminal", Terminal], ["Branche Git", GitBranch],
  ["Paquet", Package], ["Bug", Bug], ["Réglage", Gear], ["Prise", Plug], ["Dossier", Folder], ["Fichier", File], ["Lien", Link], ["Télécharger", DownloadSimple], ["Envoyer", UploadSimple], ["Boucle", ArrowsClockwise], ["Internet", Globe], ["Wi-Fi", WifiHigh],
  ["Cadenas", Lock], ["Clé", Key], ["Bouclier", Shield], ["Personne", User], ["Équipe", Users], ["Message", ChatCircle], ["E-mail", Envelope], ["Cloche", Bell], ["Recherche", MagnifyingGlass], ["Idée", Lightbulb], ["Cerveau", Brain], ["Robot", Robot],
  ["Fusée", Rocket], ["Éclair", Lightning], ["Horloge", Clock], ["Calendrier", Calendar], ["Courbe", ChartLineUp], ["Barres", ChartBar], ["Argent", Money], ["Carte", CreditCard], ["Panier", ShoppingCart], ["Trophée", Trophy], ["Étoile", Star],
  ["Cœur", Heart], ["Pouce", ThumbsUp], ["Attention", Warning], ["Question", Question], ["Livre", BookOpen], ["Diplôme", GraduationCap], ["Maison", House], ["Lieu", MapPin], ["Lecture", Play], ["Caméra", Camera], ["Micro", Microphone],
];

/** Taille de départ, en parts du petit côté de la vidéo. */
const SIZES: Record<Exclude<Figure, "text" | "code">, [number, number]> = {
  icon: [0.3, 0.3], arrow: [0.42, 0.16], curve: [0.36, 0.28], line: [0.5, 0.05], box: [0.55, 0.3], circle: [0.45, 0.3], block: [0.5, 0.09], check: [0.22, 0.18], cross: [0.18, 0.18],
};
export const isStroke = (figure: Figure) => !["text", "icon", "block"].includes(figure);

export function figurePatch(card: Card, figure: Exclude<Figure, "text" | "code">, frame: Size, path = ""): Patch<"layer"> {
  const unit = Math.min(frame.w, frame.h);
  const [w, h] = SIZES[figure];
  return {
    card: { ...card, figure, path },
    w: (w * unit) / frame.w,
    h: (h * unit) / frame.h,
    // Un surligneur laisse lire ce qu'il couvre.
    opacity: figure === "block" ? 40 : 100,
  };
}

/** Styles de texte prêts à l'emploi. */
export const TEXT_STYLES: Record<string, Partial<Card>> = {
  Titre: { font: "sans", color: "#FFFFFF", backing: "outline", back: "#1E1C1B" },
  Plaque: { font: "sans", color: "#1E1C1B", backing: "plate", back: "#FBFAF6" },
  Code: { font: "code", color: "#8FB4FF", backing: "plate", back: "#1B1C1E", align: "left" },
  Livre: { font: "serif", color: "#1E1C1B", backing: "plate", back: "#FBFAF6" },
  "À la main": { font: "hand", color: "#FFFFFF", backing: "outline", back: "#1E1C1B" },
};
export const TEXT_CARD: Card = { ...PLAIN_CARD, ...TEXT_STYLES.Titre, text: "Ton texte" };
export const ARROW_CARD: Card = { ...PLAIN_CARD, figure: "arrow", color: "#FF5C5C", backing: "outline", back: "#FBFAF6", size: 0.08 };

export const CODE_CARD: Card = { ...PLAIN_CARD, figure: "code", font: "code", text: SAMPLE_CODE.text, code: SAMPLE_CODE.code };

/** Temps qu'il faut pour écrire ce texte à un rythme lisible. */
export function pace(card: Card, entrance: Entrance, durationMs: number): number {
  const wanted = card.figure !== "text" ? (entrance === "write" ? 600 : 300) : entrance === "write" ? 45 * card.text.length : entrance === "words" ? 200 * wordCount(card.text) : 300;
  return Math.round(Math.min(durationMs / 2, 5000, Math.max(300, wanted)));
}
