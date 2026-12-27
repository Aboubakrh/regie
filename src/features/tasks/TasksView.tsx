import { useState, type FormEvent } from "react";
import { CheckSquare, Plus, Trash } from "@phosphor-icons/react";
import { useRecords, useSave } from "../../data/hooks";
import { shortDate, today } from "../../domain/dates";
import type { Task } from "../../domain/types";
import { Button, IconButton, Input } from "../../ui/controls";
import { DateInput } from "../../ui/DateInput";
import { Empty, LoadError, SkeletonRows, useToast } from "../../ui/feedback";
import { usePatch } from "../usePatch";
import { useUndoableRemove } from "../useUndoableRemove";

const NO_AREA = "Sans domaine";

function byArea(tasks: Task[]): [string, Task[]][] {
  const groups = Map.groupBy(tasks, (t) => t.area || NO_AREA);
  return [...groups].sort(([a], [b]) => a.localeCompare(b, "fr"));
}

const byDue = (a: Task, b: Task) => (a.due ?? "9999").localeCompare(b.due ?? "9999");

export function TasksView() {
  const { data, isError, error, refetch } = useRecords("task");
  const [showDone, setShowDone] = useState(false);
  const open = data?.filter((t) => !t.done).sort(byDue);
  const done = data?.filter((t) => t.done);
  const areas = [...new Set(data?.map((t) => t.area).filter(Boolean))];

  return (
    <>
      <header className="view-head">
        <h1>Tâches</h1>
      </header>
      <div className="view-body">
        <div className="column">
          <QuickAdd areas={areas} />
          {isError && <LoadError error={error} retry={() => void refetch()} />}
          {!data && !isError && <SkeletonRows />}
          {data?.length === 0 && (
            <Empty icon={CheckSquare} title="Rien à faire" text="Note ici tout le reste : études, clients, projets. Une tâche datée apparaît aussi dans ta semaine." />
          )}
          {open && byArea(open).map(([area, tasks]) => (
            <section className="section" key={area}>
              <header>
                <h2>{area}</h2>
                <span className="muted">{tasks.length}</span>
              </header>
              {tasks.map((t) => <TaskRow key={t.id} task={t} />)}
            </section>
          ))}
          {done && done.length > 0 && (
            <>
              <Button aria-expanded={showDone} onClick={() => setShowDone(!showDone)}>
                {showDone ? "Masquer" : "Afficher"} les tâches terminées ({done.length})
              </Button>
              {showDone && done.map((t) => <TaskRow key={t.id} task={t} />)}
            </>
          )}
        </div>
      </div>
    </>
  );
}

function QuickAdd({ areas }: { areas: string[] }) {
  const save = useSave("task");
  const toast = useToast();
  const [title, setTitle] = useState("");
  const [area, setArea] = useState("");
  const [due, setDue] = useState<string | null>(null);
  const submit = (e: FormEvent) => {
    e.preventDefault();
    save.mutate(
      { id: null, patch: { title: title.trim(), area: area.trim(), due } },
      // Le domaine et la date restent, pour noter plusieurs tâches de suite.
      { onSuccess: () => setTitle(""), onError: (err) => toast({ text: String(err), tone: "error" }) },
    );
  };
  return (
    <form className="toolbar" onSubmit={submit}>
      <div className="grow">
        <Input label="Nouvelle tâche" value={title} onChange={(e) => setTitle(e.target.value)} />
      </div>
      <Input label="Domaine" list="areas" placeholder="Études, clients" value={area} onChange={(e) => setArea(e.target.value)} />
      <datalist id="areas">{areas.map((a) => <option key={a} value={a} />)}</datalist>
      <DateInput label="Échéance" value={due} onChange={setDue} />
      <Button variant="primary" type="submit" icon={Plus} disabled={!title.trim() || save.isPending}>Ajouter</Button>
    </form>
  );
}

function TaskRow({ task }: { task: Task }) {
  const patch = usePatch("task");
  const remove = useUndoableRemove("task");
  const late = !task.done && task.due !== null && task.due < today();
  return (
    <div className={`row ${task.done ? "done" : ""}`}>
      <input type="checkbox" aria-label={task.title} checked={task.done} onChange={(e) => patch(task.id, { done: e.target.checked })} />
      <span className="grow">{task.title}</span>
      {task.due && <span className={late ? "late" : "muted"}>{shortDate(task.due)}</span>}
      <IconButton label={`Supprimer ${task.title}`} icon={Trash} onClick={() => remove(task.id, task.title)} />
    </div>
  );
}
