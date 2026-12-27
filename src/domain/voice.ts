import type { Treatment } from "./types";

export const RAW: Treatment = { noise: 0, warmth: 0, clarity: 0, compression: 0, sibilance: 0, room: 0, pitch: 0, leveled: false, loud: false };

export const VOICE_PRESETS: { name: string; hint: string; treatment: Treatment }[] = [
  { name: "Brute", hint: "Ta voix, telle quelle", treatment: RAW },
  { name: "Voix off", hint: "Nette et régulière", treatment: { ...RAW, noise: 35, warmth: 20, clarity: 45, compression: 50, sibilance: 25, leveled: true } },
  { name: "Radio", hint: "Grave et très présente", treatment: { ...RAW, noise: 40, warmth: 65, clarity: 55, compression: 85, sibilance: 40, pitch: -1, leveled: true } },
  { name: "Chaleureuse", hint: "Douce et proche", treatment: { ...RAW, noise: 30, warmth: 60, clarity: 15, compression: 35, sibilance: 35, leveled: true } },
  { name: "Lieu bruyant", hint: "Nettoyage fort", treatment: { ...RAW, noise: 90, warmth: 25, clarity: 50, compression: 40, sibilance: 30, leveled: true } },
];

const FIELDS = Object.keys(RAW) as (keyof Treatment)[];
export const sameTreatment = (a: Treatment, b: Treatment) => FIELDS.every((field) => a[field] === b[field]);
