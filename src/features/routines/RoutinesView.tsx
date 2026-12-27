import { useState, type FormEvent } from "react";
import { Plus, Repeat, Trash } from "@phosphor-icons/react";
import { useRecords, useSave } from "../../data/hooks";
import { WEEKDAYS } from "../../domain/dates";
import type { Routine } from "../../domain/types";
import { Button, IconButton, Input, Select } from "../../ui/controls";
import { Empty, LoadError, SkeletonRows, useToast } from "../../ui/feedback";
import { usePatch } from "../usePatch";
import { useUndoableRemove } from "../useUndoableRemove";

const TARGETS: Record<Routine["target"], string> = { content: "Contenu", task: "Tâche" };
const DAY_OPTIONS = Object.fromEntries(WEEKDAYS.map((day, i) => [String(i + 1), day]));

function sentence({ weekday, count, target }: Routine) {
  const noun = target === "content" ? "contenu" : "tâche";
  return `Chaque ${WEEKDAYS[weekday - 1]}, créer ${count} ${noun}${count > 1 ? "s" : ""}`;
}

export function RoutinesView() {
  const { data, isError, error, refetch } = useRecords("routine");
  const patch = usePatch("routine");
  const remove = useUndoableRemove("routine");
  return (
    <>
      <header className="view-head">
        <h1>Routines</h1>
      </header>
      <div className="view-body">
        <div className="column">
          <AddRoutine />
          {isError && <LoadError error={error} retry={() => void refetch()} />}
          {!data && !isError && <SkeletonRows count={3} />}
          {data?.length === 0 && (
            <Empty icon={Repeat} title="Aucune routine" text="Une routine prépare les fiches chaque semaine, au jour choisi. Par exemple, trois idées de vidéos tous les lundis." />
          )}
          {data?.map((r) => (
            <div className="row" key={r.id}>
              <input type="checkbox" aria-label={`Activer ${r.title}`} checked={r.active} onChange={(e) => patch(r.id, { active: e.target.checked })} />
              <div className="grow">
                <strong>{r.title}</strong>
                <div className="muted">{r.active ? sentence(r) : "En pause"}</div>
              </div>
              <IconButton label={`Supprimer ${r.title}`} icon={Trash} onClick={() => remove(r.id, r.title)} />
            </div>
          ))}
        </div>
      </div>
    </>
  );
}

function AddRoutine() {
  const save = useSave("routine");
  const toast = useToast();
  const [title, setTitle] = useState("");
  const [target, setTarget] = useState<Routine["target"]>("content");
  const [weekday, setWeekday] = useState("1");
  const [count, setCount] = useState("3");
  const submit = (e: FormEvent) => {
    e.preventDefault();
    save.mutate(
      { id: null, patch: { title: title.trim(), target, weekday: Number(weekday), count: Number(count) } },
      { onSuccess: () => setTitle(""), onError: (err) => toast({ text: String(err), tone: "error" }) },
    );
  };
  return (
    <form className="toolbar" onSubmit={submit}>
      <div className="grow">
        <Input label="Nom de la routine" placeholder="Idée de vidéo" value={title} onChange={(e) => setTitle(e.target.value)} />
      </div>
      <Select label="Chaque" value={weekday} options={DAY_OPTIONS} onChange={setWeekday} />
      <Input label="Nombre" type="number" min={1} max={10} required value={count} onChange={(e) => setCount(e.target.value)} />
      <Select label="Créer" value={target} options={TARGETS} onChange={setTarget} />
      <Button variant="primary" type="submit" icon={Plus} disabled={!title.trim() || save.isPending}>Ajouter</Button>
    </form>
  );
}
