/** Petits outils communs à tout ce qui s'écrit en SVG. */
export const limit = (v: number, low: number, high: number) => Math.min(high, Math.max(low, v));
export const n = (v: number) => v.toFixed(2);
export const color = (hex: string, other: string) => (/^#[0-9a-f]{6}$/i.test(hex) ? hex : other);
// eslint-disable-next-line no-control-regex
export const escape = (text: string) => text.replace(/[\u0000-\u001f\u007f-\u009f]/g, "").replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;");
export const linesOf = (text: string) => (text === "" ? [] : text.replace(/\r?\n$/, "").split("\n"));
