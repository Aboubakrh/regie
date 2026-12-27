import { createContext, useCallback, useContext, useRef, useState, type ReactNode } from "react";
import type { Icon } from "@phosphor-icons/react";
import { WarningCircle } from "@phosphor-icons/react";
import { Button } from "./controls";

interface Toast {
  text: string;
  tone?: "error";
  action?: { label: string; run: () => void };
}

const ToastContext = createContext<(toast: Toast) => void>(() => {});
export const useToast = () => useContext(ToastContext);

export function ToastProvider({ children }: { children: ReactNode }) {
  const [toast, setToast] = useState<Toast | null>(null);
  const timer = useRef<number>(undefined);
  const show = useCallback((next: Toast) => {
    window.clearTimeout(timer.current);
    setToast(next);
    timer.current = window.setTimeout(() => setToast(null), next.action ? 7000 : 4000);
  }, []);
  return (
    <ToastContext.Provider value={show}>
      {children}
      <div className="toast-region" role="status">
        {toast && (
          <div className={`toast ${toast.tone ?? ""}`}>
            <span>{toast.text}</span>
            {toast.action && (
              <button
                type="button"
                onClick={() => {
                  toast.action?.run();
                  setToast(null);
                }}
              >
                {toast.action.label}
              </button>
            )}
          </div>
        )}
      </div>
    </ToastContext.Provider>
  );
}

export function Skeleton({ width = "100%", height = 14 }: { width?: number | string; height?: number }) {
  return <span className="skeleton" style={{ width, height }} aria-hidden />;
}

export function SkeletonRows({ count = 6 }: { count?: number }) {
  const widths = ["52%", "38%", "61%", "45%"];
  return (
    <div role="status" aria-label="Chargement">
      {Array.from({ length: count }, (_, i) => (
        <div className="row skeleton-row" key={i}>
          <Skeleton width={widths[i % widths.length]} />
          <Skeleton width={72} />
        </div>
      ))}
    </div>
  );
}

interface EmptyProps {
  icon: Icon;
  title: string;
  text: string;
  children?: ReactNode;
}

export function Empty({ icon: Glyph, title, text, children }: EmptyProps) {
  return (
    <div className="empty">
      <Glyph size={30} weight="light" aria-hidden />
      <h2>{title}</h2>
      <p>{text}</p>
      {children}
    </div>
  );
}

export function LoadError({ error, retry }: { error: unknown; retry: () => void }) {
  return (
    <Empty icon={WarningCircle} title="Lecture impossible" text={String(error)}>
      <Button onClick={retry}>Réessayer</Button>
    </Empty>
  );
}
