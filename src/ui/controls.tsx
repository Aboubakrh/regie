import {
  useEffect,
  useId,
  useRef,
  useState,
  type ButtonHTMLAttributes,
  type InputHTMLAttributes,
  type ReactNode,
  type TextareaHTMLAttributes,
} from "react";
import { Question, type Icon } from "@phosphor-icons/react";

/** Le clic ne transmet jamais son événement : il finirait pris pour une donnée. */
interface ClickProps extends Omit<ButtonHTMLAttributes<HTMLButtonElement>, "onClick"> {
  onClick?: () => void;
}

interface ButtonProps extends ClickProps {
  variant?: "primary" | "plain" | "danger";
  icon?: Icon;
  /** Garde les mots à côté de l'icône, quand ils portent une valeur ou un nom. */
  worded?: boolean;
}

/** Avec une icône, les mots passent dans l'info-bulle. Ils restent dans les fenêtres, où l'on décide. */
export function Button({ variant = "plain", icon: Glyph, worded, title, children, onClick, ...rest }: ButtonProps) {
  return (
    <button type="button" className={`button ${variant} ${Glyph && !worded ? "pictured" : ""}`} data-tip={title} {...rest} onClick={() => onClick?.()}>
      {Glyph && <Glyph size={18} aria-hidden />}
      {Glyph ? <span className="words">{children}</span> : children}
    </button>
  );
}

/** Une explication rangée derrière un point d'interrogation. */
export function Hint({ children, icon: Glyph = Question }: { children: string; icon?: Icon }) {
  return <button type="button" className="hint" aria-label={children} data-tip={children}><Glyph size={16} aria-hidden /></button>;
}

interface IconButtonProps extends ClickProps {
  label: string;
  icon: Icon;
}

export function IconButton({ label, icon: Glyph, onClick, ...rest }: IconButtonProps) {
  return (
    <button type="button" className="icon-button" aria-label={label} data-tip={label} {...rest} onClick={() => onClick?.()}>
      <Glyph size={18} aria-hidden />
    </button>
  );
}

interface SelectProps<T extends string> {
  label: string;
  value: T;
  options: Record<T, string>;
  onChange: (value: T) => void;
  hideLabel?: boolean;
}

export function Select<T extends string>({ label, value, options, onChange, hideLabel }: SelectProps<T>) {
  const id = useId();
  return (
    <div className="field">
      <label htmlFor={id} className={hideLabel ? "sr-only" : undefined}>
        {label}
      </label>
      <select id={id} value={value} onChange={(e) => onChange(e.target.value as T)}>
        {(Object.entries(options) as [T, string][]).map(([key, text]) => (
          <option key={key} value={key}>
            {text}
          </option>
        ))}
      </select>
    </div>
  );
}

type InputProps = InputHTMLAttributes<HTMLInputElement> & { label: string; hideLabel?: boolean };

export function Input({ label, hideLabel, ...rest }: InputProps) {
  const id = useId();
  return (
    <div className="field">
      <label htmlFor={id} className={hideLabel ? "sr-only" : undefined}>
        {label}
      </label>
      <input id={id} {...rest} />
    </div>
  );
}

const SAVE_DELAY = 600;

/**
 * Garde la saisie locale et l'enregistre après une courte pause, à la perte
 * du focus et à la fermeture. Une valeur venue de l'autre PC s'affiche
 * seulement si rien n'est en cours de frappe.
 */
function useDraft(value: string, onSave: (value: string) => void) {
  const [draft, setDraft] = useState(value);
  const pending = useRef<string | null>(null);
  const timer = useRef<number>(undefined);
  const save = useRef(onSave);
  useEffect(() => {
    save.current = onSave;
  });

  const flush = useRef(() => {
    window.clearTimeout(timer.current);
    if (pending.current === null) return;
    const text = pending.current;
    pending.current = null;
    save.current(text);
  }).current;

  useEffect(() => {
    if (pending.current === null) setDraft(value);
  }, [value]);
  useEffect(() => flush, [flush]);

  const change = (text: string) => {
    setDraft(text);
    pending.current = text;
    window.clearTimeout(timer.current);
    timer.current = window.setTimeout(flush, SAVE_DELAY);
  };
  return { draft, change, flush };
}

type DraftAreaProps = Omit<TextareaHTMLAttributes<HTMLTextAreaElement>, "value" | "onChange"> & {
  label: string;
  value: string;
  onSave: (value: string) => void;
  aside?: (draft: string) => ReactNode;
  singleLine?: boolean;
  hideLabel?: boolean;
};

export function DraftArea({ label, value, onSave, aside, singleLine, hideLabel, ...rest }: DraftAreaProps) {
  const id = useId();
  const ref = useRef<HTMLTextAreaElement>(null);
  const { draft, change, flush } = useDraft(value, onSave);
  // La zone grandit avec le texte.
  useEffect(() => {
    const area = ref.current;
    if (!area) return;
    area.style.height = "auto";
    area.style.height = `${area.scrollHeight + 2}px`;
  }, [draft]);
  return (
    <div className="field">
      <div className={hideLabel ? "sr-only" : "field-head"}>
        <label htmlFor={id}>{label}</label>
        {aside && <span className="muted">{aside(draft)}</span>}
      </div>
      <textarea
        id={id}
        ref={ref}
        rows={1}
        value={draft}
        onChange={(e) => change(singleLine ? e.target.value.replace(/\n/g, " ") : e.target.value)}
        onKeyDown={(e) => {
          if (singleLine && e.key === "Enter") {
            e.preventDefault();
            e.currentTarget.blur();
          }
        }}
        onBlur={flush}
        {...rest}
      />
    </div>
  );
}

interface NumberFieldProps {
  label: string;
  /** En millisecondes, affiché en secondes. */
  value: number;
  min?: number;
  max?: number;
  onSave: (value: number) => void;
}

/** Durée saisie en secondes, enregistrée à la validation. */
export function SecondsField({ label, value, min = 0, max = 600_000, onSave }: NumberFieldProps) {
  const text = (value / 1000).toFixed(1).replace(".", ",");
  const [draft, setDraft] = useState(text);
  useEffect(() => setDraft(text), [text]);
  const commit = () => {
    const parsed = Math.round(Number(draft.replace(",", ".")) * 1000);
    if (!Number.isFinite(parsed) || draft.trim() === "") return setDraft(text);
    const next = Math.min(max, Math.max(min, parsed));
    if (next !== value) onSave(next);
    else setDraft(text);
  };
  return (
    <Input
      label={label}
      inputMode="decimal"
      value={draft}
      onChange={(e) => setDraft(e.target.value)}
      onBlur={commit}
      onKeyDown={(e) => e.key === "Enter" && commit()}
    />
  );
}

interface RangeProps {
  label: string;
  value: number;
  min: number;
  max: number;
  step: number;
  format: (value: number) => string;
  onSave: (value: number) => void;
  /** Pendant le geste, pour montrer le résultat sans l’enregistrer. */
  onDraft?: (value: number) => void;
}

/** Curseur enregistré au relâchement, pour ne pas écrire à chaque pixel. */
export function RangeField({ label, value, min, max, step, format, onSave, onDraft }: RangeProps) {
  const id = useId();
  const [draft, setDraft] = useState(value);
  useEffect(() => setDraft(value), [value]);
  // `value` suit déjà le geste quand il y a un brouillon : on retient plutôt que le curseur a bougé.
  const moved = useRef(false);
  const change = (next: number) => {
    moved.current = true;
    setDraft(next);
    onDraft?.(next);
  };
  const commit = () => {
    if (moved.current) onSave(draft);
    moved.current = false;
  };
  return (
    <div className="field">
      <div className="field-head">
        <label htmlFor={id}>{label}</label>
        <span className="muted">{format(draft)}</span>
      </div>
      <input id={id} type="range" min={min} max={max} step={step} value={draft} onChange={(e) => change(Number(e.target.value))} onPointerUp={commit} onKeyUp={commit} onBlur={commit} />
    </div>
  );
}

export function VolumeField(props: Pick<RangeProps, "label" | "value" | "onSave">) {
  return <RangeField {...props} min={0} max={2} step={0.05} format={(v) => `${Math.round(v * 100)} %`} />;
}

interface TabsProps<T extends string> {
  label: string;
  value: T;
  options: Partial<Record<T, string>>;
  /** Remplacent les mots, qui passent dans l'info-bulle. */
  icons?: Record<T, Icon>;
  onChange: (value: T) => void;
}

export function Tabs<T extends string>({ label, value, options, icons, onChange }: TabsProps<T>) {
  return (
    <div className={`tabs ${icons ? "icons" : ""}`} role="group" aria-label={label}>
      {(Object.entries(options) as [T, string][]).map(([key, text]) => {
        const Glyph: Icon | undefined = icons?.[key];
        return (
          <button type="button" key={key} aria-pressed={key === value} aria-label={text} data-tip={Glyph && text} onClick={() => onChange(key)}>
            {Glyph ? <Glyph size={18} weight={key === value ? "fill" : "regular"} aria-hidden /> : text}
          </button>
        );
      })}
    </div>
  );
}

export function Progress({ value, label }: { value: number | null; label: string }) {
  return (
    <span className={`progress ${value === null ? "unknown" : ""}`} role="progressbar" aria-label={label} aria-valuemin={0} aria-valuemax={100} aria-valuenow={value === null ? undefined : Math.round(value * 100)}>
      <span style={{ width: `${(value ?? 0.3) * 100}%` }} />
    </span>
  );
}
