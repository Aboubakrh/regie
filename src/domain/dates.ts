/** Dates de calendrier au format AAAA-MM-JJ, toujours en heure locale. */
export function toIso(date: Date): string {
  const pad = (n: number) => String(n).padStart(2, "0");
  return `${date.getFullYear()}-${pad(date.getMonth() + 1)}-${pad(date.getDate())}`;
}

export function fromIso(iso: string): Date {
  const [year, month, day] = iso.split("-").map(Number);
  return new Date(year, month - 1, day);
}

export const today = () => toIso(new Date());

export function addDays(iso: string, days: number): string {
  const date = fromIso(iso);
  date.setDate(date.getDate() + days);
  return toIso(date);
}

export function weekOf(iso: string): string[] {
  const monday = addDays(iso, -((fromIso(iso).getDay() + 6) % 7));
  return Array.from({ length: 7 }, (_, i) => addDays(monday, i));
}

const format = (options: Intl.DateTimeFormatOptions) => {
  const formatter = new Intl.DateTimeFormat("fr-FR", options);
  // En français, le premier du mois s’écrit « 1er ».
  return (iso: string) => formatter.format(fromIso(iso)).replace(/\b1(?= \p{L})/u, "1er");
};
export const dayName = format({ weekday: "long" });
export const dayNumber = format({ day: "numeric" });
export const shortDate = format({ weekday: "short", day: "numeric", month: "short" });
export const longDate = format({ day: "numeric", month: "long" });

export const WEEKDAYS = ["lundi", "mardi", "mercredi", "jeudi", "vendredi", "samedi", "dimanche"];

export function relativeTime(instant: string, now = Date.now()): string {
  const minutes = Math.round((now - new Date(instant).getTime()) / 60_000);
  if (minutes < 1) return "à l’instant";
  if (minutes < 60) return `il y a ${minutes} min`;
  if (minutes < 60 * 24) return `il y a ${Math.round(minutes / 60)} h`;
  return `le ${longDate(toIso(new Date(instant)))}`;
}
