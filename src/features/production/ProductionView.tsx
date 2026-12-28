import { FilmSlate, HardDrive, Plus } from "@phosphor-icons/react";
import { useJobs, useLibrary, useMediaUrls, useRecords, type MediaUrls, useScriptStats } from "../../data/hooks";
import { shortDate, today } from "../../domain/dates";
import { aspectRatio, isLate, jobLabel, statusLabel } from "../../domain/labels";
import { clock, fileSize, isPicture, nextStep, productionOf, type Production, isFilled } from "../../domain/timeline";
import type { Job } from "../../domain/types";
import { Button, Hint, Progress } from "../../ui/controls";
import { Empty, LoadError, Skeleton } from "../../ui/feedback";
import { LiveImage } from "../atelier/Stage";

interface Props {
  onOpen: (id: string) => void;
  onCreate: () => void;
}

export function ProductionView({ onOpen, onCreate }: Props) {
  const contents = useRecords("content");
  const scenes = useRecords("scene");
  const cues = useRecords("cue");
  const assets = useRecords("asset");
  const { data: library } = useLibrary();
  const urls = useMediaUrls();
  const jobs = useJobs();
  const scriptStats = useScriptStats();
  const failed = [contents, scenes, cues, assets].find((q) => q.isError);
  const ready = contents.data && scenes.data && cues.data && assets.data;

  const videos = ready
    ? contents.data.filter((c) => c.format === "video" && c.status !== "published").map((c) => productionOf(c, scenes.data, cues.data, assets.data))
    : [];
  // La date la plus proche d'abord ; sans date, à la fin.
  const byDate = (a: Production, b: Production) => (a.content.scheduledFor ?? "9").localeCompare(b.content.scheduledFor ?? "9");
  const active = videos.filter((v) => v.placed.length > 0).sort(byDate);
  const waiting = videos.filter((v) => v.placed.length === 0).sort((a, b) => Number(b.content.script !== "") - Number(a.content.script !== "") || byDate(a, b));

  return (
    <>
      <header className="view-head">
        <h1>En production</h1>
        <div className="end">
          {library && library.usedBytes > 0 && <Hint icon={HardDrive}>{`${fileSize(library.usedBytes)} de fichiers sur ce PC`}</Hint>}
          <Button variant="primary" icon={Plus} onClick={onCreate} title="Ctrl + N">Nouveau contenu</Button>
        </div>
      </header>
      <div className="view-body">
        {failed && <LoadError error={failed.error} retry={() => void failed.refetch()} />}
        {!ready && !failed && (
          <div role="status" aria-label="Chargement">
            {[0, 1, 2].map((i) => (
              <div className="production" key={i}><Skeleton width={90} height={160} /><div className="production-text"><Skeleton width="45%" height={20} /><Skeleton height={34} /></div></div>
            ))}
          </div>
        )}
        {ready && active.length === 0 && (
          <Empty
            icon={FilmSlate}
            title="Aucune vidéo en production"
            text={waiting.length > 0 ? "Ouvre une vidéo ci-dessous et découpe-la en plans : son avancement s’affichera ici." : "Crée une vidéo, écris son script, puis découpe-la en plans dans le montage."}
          />
        )}
        {active.map((p) => (
          <ProductionRow key={p.content.id} production={p} jobs={jobs.filter((j) => j.contentId === p.content.id)} urls={urls} onOpen={() => onOpen(p.content.id)} />
        ))}
        {waiting.length > 0 && (
          <section className="section">
            <header><h2>À démarrer</h2><span className="muted">{waiting.length}</span></header>
            {waiting.map(({ content }) => (
              <div className="row" key={content.id}>
                <button type="button" className="link grow" onClick={() => onOpen(content.id)}>{content.title}</button>
                <span className="muted">{content.script ? `Script prêt, ${scriptStats(content.script).duration}` : "Script à écrire"}</span>
              </div>
            ))}
          </section>
        )}
      </div>
    </>
  );
}

interface RowProps {
  production: Production;
  jobs: Job[];
  urls: MediaUrls;
  onOpen: () => void;
}

function ProductionRow({ production, jobs, urls, onOpen }: RowProps) {
  const { content, placed, total, covered } = production;
  const render = jobs.find((j) => j.kind === "render");
  const others = jobs.filter((j) => j !== render);
  // L'image la plus parlante : l'assemblage en direct, la dernière vidéo, ou le premier plan prêt.
  const poster = urls.poster(production.lastRender?.hash) ?? urls.poster(placed.find((p) => isPicture(p.asset))?.asset?.hash);
  return (
    <article className="production">
      <button type="button" className="production-image" style={{ aspectRatio: aspectRatio[content.aspect] }} aria-label={`Ouvrir ${content.title}`} onClick={onOpen}>
        {render ? (
          <LiveImage contentId={content.id} step={Math.round((render.progress ?? 0) * 100)} urls={urls} />
        ) : poster ? (
          <img src={poster} alt="" />
        ) : (
          <FilmSlate size={24} aria-hidden />
        )}
      </button>
      <div className="production-text">
        <header>
          <h2><button type="button" className="link" onClick={onOpen}>{content.title}</button></h2>
          {content.scheduledFor && (
            <span className={`nowrap ${isLate(content, today()) ? "late" : "muted"}`}>{shortDate(content.scheduledFor)}</span>
          )}
        </header>
        <p>
          <strong>{nextStep(production)}</strong>
          <span className="muted"> {clock(covered)} d’images sur {clock(total)}, {statusLabel[content.status].toLowerCase()}</span>
        </p>
        <div className="film-strip" role="img" aria-label={`${placed.length - production.missing} plans prêts sur ${placed.length}`}>
          {placed.map((p) => {
            const image = isPicture(p.asset) ? urls.poster(p.asset?.hash) : undefined;
            return (
              <span
                key={p.scene.id}
                className={isFilled(p) ? "filled" : p.scene.state}
                title={`Plan ${p.number}. ${p.scene.narration}`}
                style={{ flexGrow: p.scene.durationMs, backgroundImage: image && `url("${image}")`, backgroundColor: (!p.asset && p.scene.backdrop) || undefined }}
              />
            );
          })}
        </div>
        {render && (
          <div className="job-line"><span>Export {Math.round((render.progress ?? 0) * 100)} %</span><Progress value={render.progress} label="Export" /></div>
        )}
        {others.map((j) => (
          <div className="job-line" key={j.id}>
            <span className="ellipsis">{jobLabel[j.kind]} : {j.label}{j.bytes !== null && `, ${fileSize(j.bytes)}`}</span>
            <Progress value={j.progress} label={j.label} />
          </div>
        ))}
      </div>
    </article>
  );
}
