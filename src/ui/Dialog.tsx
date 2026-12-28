import { useEffect, useRef, type ReactNode } from "react";
import { X } from "@phosphor-icons/react";
import { Hint, IconButton } from "./controls";

interface Props {
  title: string;
  onClose: () => void;
  children: ReactNode;
  wide?: boolean;
  hint?: string;
}

export function Dialog({ title, onClose, children, wide = false, hint }: Props) {
  const ref = useRef<HTMLDialogElement>(null);
  useEffect(() => {
    const dialog = ref.current;
    dialog?.showModal();
    // Par défaut, le navigateur place le focus sur le premier bouton de l'en-tête.
    (dialog?.querySelector<HTMLElement>("input, select, textarea") ?? dialog)?.focus();
    return () => dialog?.close();
  }, []);
  return (
    <dialog
      ref={ref}
      tabIndex={-1}
      className={wide ? "dialog wide" : "dialog"}
      aria-label={title}
      onCancel={(e) => {
        e.preventDefault();
        onClose();
      }}
      onMouseDown={(e) => e.target === e.currentTarget && onClose()}
    >
      <div className="dialog-body">
        <header className="dialog-head">
          <h2>{title}{hint && <Hint>{hint}</Hint>}</h2>
          <IconButton label="Fermer" icon={X} onClick={onClose} />
        </header>
        {children}
      </div>
    </dialog>
  );
}
