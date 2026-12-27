import type { ReactNode } from "react";
import source from "../../../docs/GUIDE.md?raw";

const guide = source.replaceAll("'", "’").replace(/ ([:;?!])/g, "\u00a0$1");

/** Les quelques formes de Markdown utilisées par le guide, rien de plus. */
function inline(text: string): ReactNode[] {
  return text.split(/(\*\*.+?\*\*|`.+?`)/).map((part, i) => {
    if (part.startsWith("**")) return <strong key={i}>{part.slice(2, -2)}</strong>;
    if (part.startsWith("`")) return <code key={i}>{part.slice(1, -1)}</code>;
    return part;
  });
}

function block(text: string, key: number): ReactNode {
  const lines = text.split("\n");
  if (text.startsWith("### ")) return <h3 key={key}>{text.slice(4)}</h3>;
  if (/^\d+\. /.test(text)) return <ol key={key}>{lines.map((l, i) => <li key={i}>{inline(l.replace(/^\d+\. /, ""))}</li>)}</ol>;
  if (text.startsWith("- ")) return <ul key={key}>{lines.map((l, i) => <li key={i}>{inline(l.slice(2))}</li>)}</ul>;
  return <p key={key}>{inline(text)}</p>;
}

const chapters = guide
  .split(/^## /m)
  .slice(1)
  .map((chapter) => {
    const [title, ...body] = chapter.split("\n");
    return { title, blocks: body.join("\n").trim().split(/\n{2,}/) };
  });

export function GuideView() {
  return (
    <>
      <header className="view-head"><h1>Guide</h1></header>
      <div className="guide">
        <nav aria-label="Chapitres">
          {chapters.map(({ title }, i) => (
            <button key={title} type="button" className="nav-item" onClick={() => document.getElementById(`chapitre-${i}`)?.scrollIntoView({ block: "start" })}>
              {title}
            </button>
          ))}
        </nav>
        <article>
          {chapters.map(({ title, blocks }, i) => (
            <section key={title} id={`chapitre-${i}`}>
              <h2>{title}</h2>
              {blocks.map(block)}
            </section>
          ))}
        </article>
      </div>
    </>
  );
}
