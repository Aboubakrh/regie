/** Langues comprises par Whisper. Les plus rares sont nettement moins bien transcrites. */
const CODES =
  "fr en es pt de it nl ar zh ja ko ru uk pl tr hi bn ur fa he id ms vi th tl sv da no fi is et lv lt cs sk hu ro bg el hr sr sl bs mk sq hy ka az kk uz tg tk mn ta te ml kn mr gu pa si ne my km lo jw su sw ha yo ln sn so am af mg mt ca gl eu oc br cy la lb be tt ba yi sa sd as bo fo nn mi haw ps ht".split(" ");

const names = new Intl.DisplayNames("fr", { type: "language" });
const capital = (text: string) => text.charAt(0).toUpperCase() + text.slice(1);
export const languageName = (code: string) => capital(names.of(code === "jw" ? "jv" : code) ?? code);
export const LANGUAGES = CODES.map((code) => ({ code, name: languageName(code) })).sort((a, b) => a.name.localeCompare(b.name, "fr"));
