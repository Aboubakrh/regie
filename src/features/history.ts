/** Ce qu'on peut annuler dans l'atelier. */
import { useSyncExternalStore } from "react";

interface Step {
  undo: () => Promise<unknown>;
  redo: () => Promise<unknown>;
}

const LONGEST = 100;
let past: Step[][] = [];
let future: Step[][] = [];
let group: Step[] | null = null;
let busy = false;
let state = { undo: false, redo: false };
const listeners = new Set<() => void>();

function changed() {
  state = { undo: past.length > 0, redo: future.length > 0 };
  listeners.forEach((run) => run());
}

export const history = {
  add(step: Step) {
    if (group) return void group.push(step);
    past = [...past.slice(1 - LONGEST), [step]];
    future = [];
    changed();
  },
  /** Plusieurs changements qui s'annulent d'un seul coup. */
  async together(work: () => Promise<unknown>) {
    if (group) return void (await work());
    const steps: Step[] = [];
    group = steps;
    try {
      await work();
    } finally {
      group = null;
      if (steps.length > 0) {
        past = [...past.slice(1 - LONGEST), steps];
        future = [];
        changed();
      }
    }
  },
  async undo() {
    const steps = past.at(-1);
    if (!steps || busy) return;
    busy = true;
    past = past.slice(0, -1);
    try {
      for (const step of [...steps].reverse()) await step.undo();
      future = [...future, steps];
    } finally {
      busy = false;
      changed();
    }
  },
  async redo() {
    const steps = future.at(-1);
    if (!steps || busy) return;
    busy = true;
    future = future.slice(0, -1);
    try {
      for (const step of steps) await step.redo();
      past = [...past, steps];
    } finally {
      busy = false;
      changed();
    }
  },
  clear() {
    past = [];
    future = [];
    changed();
  },
};

const subscribe = (run: () => void) => {
  listeners.add(run);
  return () => void listeners.delete(run);
};
export const useHistory = () => useSyncExternalStore(subscribe, () => state);
