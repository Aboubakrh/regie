/** Une seule info-bulle pour toute l'application : le nom d'une icône, son raccourci et une précision. */
import { useEffect, useRef } from "react";

const TARGET = "[title], [data-tip], .button, .icon-button, .tabs.icons button";
const DELAY = 380;
/** Juste après une bulle, la suivante s'ouvre sans attendre. */
const WARM = 400;

const cut = (e: HTMLElement) => e.scrollWidth > e.clientWidth + 1;

function read(target: HTMLElement, title: string | null) {
  const words = target.querySelector<HTMLElement>(":scope > .words");
  const name = words && words.offsetWidth <= 1 ? (target.getAttribute("aria-label") ?? words.textContent ?? "").trim() : "";
  const more = (target.dataset.tip ?? title ?? "").trim();
  if (target.dataset.more) return { name: more, more: target.dataset.more };
  if (name) return { name, more: more === name ? "" : more };
  // Répéter ce qui est déjà lisible n'aide pas.
  if (more === target.innerText.trim() && ![target, ...target.querySelectorAll<HTMLElement>("*")].some(cut)) return { name: "", more: "" };
  return { name: more, more: "" };
}

export function Tooltips() {
  const ref = useRef<HTMLDivElement>(null);
  useEffect(() => {
    const tip = ref.current!;
    let timer = 0;
    let closedAt = -Infinity;
    /** `title` : retiré pendant le survol, sinon le système afficherait aussi le sien. */
    let held: { target: HTMLElement; title: string | null } | null = null;

    const close = () => {
      window.clearTimeout(timer);
      if (!tip.hidden) closedAt = performance.now();
      if (tip.matches(":popover-open")) tip.hidePopover();
      tip.hidden = true;
    };
    const leave = () => {
      close();
      if (held && held.title !== null && !held.target.hasAttribute("title")) held.target.setAttribute("title", held.title);
      held = null;
    };
    const open = () => {
      if (!held?.target.isConnected) return leave();
      const { target, title } = held;
      const { name, more } = read(target, title);
      if (!name) return;
      const [, text, key] = name.match(/^(.*) \(([^()]+)\)$/) ?? [null, name, ""];
      tip.replaceChildren();
      const line = tip.appendChild(document.createElement("strong"));
      line.textContent = text;
      if (key) tip.appendChild(document.createElement("kbd")).textContent = key;
      if (more) tip.appendChild(document.createElement("span")).textContent = more;
      tip.classList.toggle("long", !more && name.length > 48);
      tip.hidden = false;
      // Une fenêtre ouverte couvre toute la page : la bulle passe au-dessus.
      tip.showPopover?.();
      const [box, own] = [target.getBoundingClientRect(), tip.getBoundingClientRect()];
      const inside = (at: number, size: number, room: number) => Math.max(6, Math.min(room - size - 6, at));
      const aside = target.closest(".sidebar") !== null;
      const below = box.bottom + 6 + own.height < window.innerHeight - 6;
      const x = aside ? box.right + 8 : box.left + (box.width - own.width) / 2;
      const y = aside ? box.top + (box.height - own.height) / 2 : below ? box.bottom + 6 : box.top - own.height - 6;
      tip.style.left = `${inside(x, own.width, window.innerWidth)}px`;
      tip.style.top = `${inside(y, own.height, window.innerHeight)}px`;
    };
    const enter = (e: Event) => {
      const target = e.target instanceof Element ? e.target.closest<HTMLElement>(TARGET) : null;
      if (target === held?.target) return;
      leave();
      if (!target || (e instanceof PointerEvent && e.buttons !== 0)) return;
      held = { target, title: target.getAttribute("title") };
      target.removeAttribute("title");
      if (e.type === "focusin" ? target.matches(":focus-visible") : performance.now() - closedAt < WARM) open();
      else if (e.type !== "focusin") timer = window.setTimeout(open, target.matches(".hint") ? 120 : DELAY);
    };
    const press = (e: Event) => {
      close();
      closedAt = -Infinity;
      if (held?.target.matches(".hint") && held.target.contains(e.target as Node)) open();
    };
    const out = (e: PointerEvent) => e.relatedTarget === null && leave();
    const key = (e: KeyboardEvent) => e.key !== "Tab" && close();
    document.addEventListener("pointerover", enter, true);
    document.addEventListener("focusin", enter);
    document.addEventListener("pointerout", out, true);
    document.addEventListener("click", press, true);
    document.addEventListener("pointerdown", close, true);
    document.addEventListener("scroll", close, true);
    document.addEventListener("keydown", key, true);
    window.addEventListener("blur", leave);
    return () => {
      leave();
      document.removeEventListener("pointerover", enter, true);
      document.removeEventListener("focusin", enter);
      document.removeEventListener("pointerout", out, true);
      document.removeEventListener("click", press, true);
      document.removeEventListener("pointerdown", close, true);
      document.removeEventListener("scroll", close, true);
      document.removeEventListener("keydown", key, true);
      window.removeEventListener("blur", leave);
    };
  }, []);
  return <div ref={ref} className="tooltip" popover="manual" aria-hidden hidden />;
}
