import { Fragment, useDeferredValue, useState } from "react";
import { FilmStrip, MagnifyingGlass, Plus } from "@phosphor-icons/react";
import { useRecords, useSave } from "../../data/hooks";
import { shortDate, today } from "../../domain/dates";
import { STATUSES, formatLabel, isLate, platformLabel, scriptStats, statusLabel } from "../../domain/labels";
import type { Content, Platform } from "../../domain/types";
import { Button, Input, Select } from "../../ui/controls";
import { Empty, LoadError, SkeletonRows, useToast } from "../../ui/feedback";
import { STARTER_IDEAS } from "./starterIdeas";

const PLATFORM_FILTER: Record<Platform | "all", string> = { all: "Toutes les plateformes", ...platformLabel };
const fold = (text: string) => text.normalize("NFD").replace(/\p{Diacritic}/gu, "").toLowerCase();

export function ContentsView({ onOpen, onCreate }: { onOpen: (id: string) => void; onCreate: () => void }) {
  const { data, isError, error, refetch } = useRecords("content");
  const [search, setSearch] = useState("");
  const [platform, setPlatform] = useState<Platform | "all">("all");
  const needle = fold(useDeferredValue(search).trim());
  const visible = data?.filter(
    (c) =>
      (platform === "all" || c.platform === platform) &&
      fold(`${c.title} ${c.hook} ${c.script} ${c.hashtags}`).includes(needle),
  );

  return (
    <>
      <header className="view-head">
        <h1>Contenus</h1>
        <div className="end">
          <Button variant="primary" icon={Plus} onClick={onCreate} title="Ctrl + N">
            Nouveau contenu
          </Button>
        </div>
      </header>
      <div className="view-body">
        {isError && <LoadError error={error} retry={() => void refetch()} />}
        {!data && !isError && <SkeletonRows count={9} />}
        {data?.length === 0 && <NoContent />}
        {data && data.length > 0 && (
          <>
            <div className="toolbar">
              <div className="grow">
                <Input label="Rechercher" type="search" placeholder="Titre, accroche, script" value={search} onChange={(e) => setSearch(e.target.value)} />
              </div>
              <Select label="Plateforme" value={platform} options={PLATFORM_FILTER} onChange={setPlatform} />
            </div>
            {visible?.length ? (
              <ContentTable contents={visible} onOpen={onOpen} />
            ) : (
              <Empty icon={MagnifyingGlass} title="Aucun résultat" text="Essaie un autre mot ou une autre plateforme." />
            )}
          </>
        )}
      </div>
    </>
  );
}

function ContentTable({ contents, onOpen }: { contents: Content[]; onOpen: (id: string) => void }) {
  const now = today();
  return (
    <table className="table">
      <thead>
        <tr>
          <th scope="col">Titre</th>
          <th scope="col">Plateforme</th>
          <th scope="col">Format</th>
          <th scope="col">Durée</th>
          <th scope="col">Date prévue</th>
        </tr>
      </thead>
      <tbody>
        {STATUSES.map((status) => {
          const group = contents.filter((c) => c.status === status);
          if (group.length === 0) return null;
          return (
            <Fragment key={status}>
              <tr className="group">
                <th colSpan={5} scope="rowgroup">
                  {statusLabel[status]} <span className="muted">{group.length}</span>
                </th>
              </tr>
              {group.map((c) => {
                const { words, duration } = scriptStats(c.script);
                return (
                  <tr key={c.id}>
                    <td>
                      <button type="button" className="link" onClick={() => onOpen(c.id)}>
                        {c.title}
                      </button>
                    </td>
                    <td>{platformLabel[c.platform]}</td>
                    <td>{formatLabel[c.format]}</td>
                    <td>{words > 0 ? duration : <span className="muted">Sans script</span>}</td>
                    <td className={isLate(c, now) ? "late" : undefined}>
                      {c.scheduledFor ? shortDate(c.scheduledFor) : <span className="muted">Non planifié</span>}
                    </td>
                  </tr>
                );
              })}
            </Fragment>
          );
        })}
      </tbody>
    </table>
  );
}

function NoContent() {
  const { mutateAsync, isPending } = useSave("content");
  const toast = useToast();
  const addIdeas = async () => {
    try {
      for (const patch of STARTER_IDEAS) await mutateAsync({ id: null, patch });
    } catch (e) {
      toast({ text: String(e), tone: "error" });
    }
  };
  return (
    <Empty icon={FilmStrip} title="Aucun contenu pour l’instant" text="Crée le premier, ou pars de dix idées de vidéos tech avec leur accroche.">
      <Button onClick={() => void addIdeas()} disabled={isPending}>
        Ajouter dix idées
      </Button>
    </Empty>
  );
}
