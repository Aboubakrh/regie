import { useSettings } from "../../data/hooks";
import { languageName } from "../../domain/languages";
import { Select } from "../../ui/controls";
import { setPreferences, usePreferences } from "../../ui/preferences";

/** `null` : Régie reconnaît la langue parmi celles choisies dans les paramètres. */
export function useSpokenLanguage(): string | null {
  const spoken = useSettings().data?.speechLanguages ?? [];
  const { spokenLanguage } = usePreferences();
  return spokenLanguage && spoken.includes(spokenLanguage) ? spokenLanguage : null;
}

export function LanguageSelect() {
  const spoken = useSettings().data?.speechLanguages ?? [];
  const language = useSpokenLanguage();
  if (spoken.length === 1) return null;
  const options = { auto: "Reconnue automatiquement", ...Object.fromEntries(spoken.map((code) => [code, languageName(code)])) };
  return <Select label="Langue parlée" value={language ?? "auto"} options={options} onChange={(code) => setPreferences({ spokenLanguage: code === "auto" ? null : code })} />;
}
