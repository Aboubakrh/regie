import { useState, type DragEvent } from "react";
import { CalendarDot, CaretLeft, CaretRight, Plus } from "@phosphor-icons/react";
import { useRecords, useScriptStats } from "../../data/hooks";
import { addDays, dayName, dayNumber, longDate, shortDate, today, weekOf } from "../../domain/dates";
import { isLate, platformLabel, statusLabel } from "../../domain/labels";
import type { Content } from "../../domain/types";
import { Button, IconButton } from "../../ui/controls";
import { LoadError, Skeleton } from "../../ui/feedback";
import { usePatch } from "../usePatch";

interface Props {
  onOpen: (id: string) => void;
  onCreate: (date?: string) => void;
}

const DRAG_TYPE = "text/plain";

export function WeekView({ onOpen, onCreate }: Props) {
  const now = today();
  const [anchor, setAnchor] = useState(now);
  const contents = useRecords("content");
  const days = weekOf(anchor);

  return (
    <>
      <header className="view-head">
        <h1>Semaine du {longDate(days[0])}</h1>
        <IconButton label="Semaine précédente" icon={CaretLeft} onClick={() => setAnchor(addDays(anchor, -7))} />
        <Button icon={CalendarDot} onClick={() => setAnchor(now)} disabled={days.includes(now)}>
          Aujourd’hui
        </Button>
        <IconButton label="Semaine suivante" icon={CaretRight} onClick={() => setAnchor(addDays(anchor, 7))} />
        <div className="end">
          <Button variant="primary" icon={Plus} onClick={() => onCreate()} title="Ctrl + N">
            Nouveau contenu
          </Button>
        </div>
      </header>
      {contents.isError ? (
        <div className="view-body">
          <LoadError error={contents.error} retry={() => void contents.refetch()} />
        </div>
      ) : (
        <div className="week">
          <div className="days">
            {days.map((day, i) => (
              <Day
                key={day}
                day={day}
                isToday={day === now}
                contents={contents.data?.filter((c) => c.scheduledFor === day)}
                skeletons={(i % 3) + 1}
                onOpen={onOpen}
                onCreate={() => onCreate(day)}
              />
            ))}
          </div>
          <aside className="week-side">
            <LateContents contents={contents.data ?? []} now={now} onOpen={onOpen} />
            <TodayTasks now={now} />
          </aside>
        </div>
      )}
    </>
  );
}

interface DayProps {
  day: string;
  isToday: boolean;
  contents: Content[] | undefined;
  skeletons: number;
  onOpen: (id: string) => void;
  onCreate: () => void;
}

function Day({ day, isToday, contents, skeletons, onOpen, onCreate }: DayProps) {
  const [over, setOver] = useState(false);
  const patch = usePatch("content");
  const drop = (e: DragEvent) => {
    e.preventDefault();
    setOver(false);
    const id = e.dataTransfer.getData(DRAG_TYPE);
    if (id) patch(id, { scheduledFor: day });
  };
  return (
    <section
      className={`day ${isToday ? "today" : ""} ${over ? "over" : ""}`}
      onDragOver={(e) => {
        e.preventDefault();
        setOver(true);
      }}
      onDragLeave={(e) => !e.currentTarget.contains(e.relatedTarget as Node | null) && setOver(false)}
      onDrop={drop}
    >
      <header className="day-head">
        <span>
          {dayName(day).slice(0, 3)} {dayNumber(day)}
        </span>
        <IconButton label={`Ajouter un contenu le ${longDate(day)}`} icon={Plus} onClick={onCreate} />
      </header>
      <div className="day-list">
        {contents
          ? contents.map((c) => <Slot key={c.id} content={c} onOpen={onOpen} />)
          : Array.from({ length: skeletons }, (_, i) => <Skeleton key={i} height={84} />)}
      </div>
    </section>
  );
}

function Slot({ content, onOpen }: { content: Content; onOpen: (id: string) => void }) {
  const scriptStats = useScriptStats();
  const { words, duration } = scriptStats(content.script);
  const published = content.status === "published";
  return (
    <button
      type="button"
      className={`slot ${isLate(content, today()) ? "is-late" : ""}`}
      draggable
      onDragStart={(e) => {
        e.dataTransfer.setData(DRAG_TYPE, content.id);
        e.dataTransfer.effectAllowed = "move";
      }}
      onClick={() => onOpen(content.id)}
    >
      <small>{platformLabel[content.platform]}</small>
      <strong>{content.title}</strong>
      <small className={published ? "published" : undefined}>
        {statusLabel[content.status]}
        {words > 0 && `, ${duration}`}
      </small>
    </button>
  );
}

function LateContents({ contents, now, onOpen }: { contents: Content[]; now: string; onOpen: (id: string) => void }) {
  const late = contents.filter((c) => isLate(c, now));
  if (late.length === 0) return null;
  return (
    <section className="side-block">
      <header className="late">
        <h2>En retard</h2>
        <span>{late.length}</span>
      </header>
      <div className="stack">
        {late.map((c) => (
          <button type="button" className="slot is-late" key={c.id} onClick={() => onOpen(c.id)}>
            <strong>{c.title}</strong>
            <small>Prévu {shortDate(c.scheduledFor!)}</small>
          </button>
        ))}
      </div>
    </section>
  );
}

function TodayTasks({ now }: { now: string }) {
  const { data } = useRecords("task");
  const patch = usePatch("task");
  const tasks = data?.filter((t) => t.due !== null && (t.due === now || (t.due < now && !t.done)));
  return (
    <section className="side-block">
      <header>
        <h2>À faire aujourd’hui</h2>
        {tasks && tasks.length > 0 && (
          <span className="muted">
            {tasks.filter((t) => t.done).length} sur {tasks.length}
          </span>
        )}
      </header>
      {!tasks && <Skeleton height={60} />}
      {tasks?.length === 0 && <p className="muted">Rien de prévu. Les tâches datées d’aujourd’hui s’affichent ici.</p>}
      {tasks?.map((t) => (
        <label className={`row ${t.done ? "done" : ""}`} key={t.id}>
          <input type="checkbox" checked={t.done} onChange={(e) => patch(t.id, { done: e.target.checked })} />
          <span className="grow">{t.title}</span>
          {t.due! < now && <span className="late">{shortDate(t.due!)}</span>}
        </label>
      ))}
    </section>
  );
}
