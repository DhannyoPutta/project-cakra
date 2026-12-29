// The menu on the canvas that adds a chart of a result. One press takes it, with columns that fit.

import "./charts.css";
import "../views/making.css";
import { useServer } from "../at.ts";
import type { Send } from "../change.ts";
import { Named } from "../Named.tsx";
import { Button, Press } from "../parts/Button.tsx";
import { TextField } from "../parts/Field.tsx";
import { List } from "../parts/List.tsx";
import { Message } from "../parts/Message.tsx";
import { Picture } from "../parts/Picture.tsx";
import { useMemo, useState } from "../react.ts";
import { Refusal } from "../server.ts";
import { noResultYet, type State } from "../state.ts";
import { useColumns } from "../views/fields.tsx";
import type { PartKind } from "../views/making.ts";
import { isThere, sourceOf, type Show, type Shows } from "../views/views.ts";
import { drawable, fitting, found, isReady, type Fit } from "./charts.ts";

type Props = {
  /** The result where the wire was pulled. Without it, one can choose. */
  from: string | null;
  /** What to begin with then. */
  chosen: string | null;
  parts: PartKind[];
  state: State;
  /** Gives why it is not there, or nothing if it is. */
  add: (shows: Partial<Shows>) => ReturnType<Send>;
  /** It needs something more, which the form asks for. */
  ask: (show: Show) => void;
};

export function NewChart({ from, chosen, parts, state, add, ask }: Props) {
  const server = useServer();
  const steps = state.steps ?? [];
  const sources = drawable(steps);
  const [picked, pick] = useState(() => (sources.find(({ name }) => name === chosen || name.startsWith(`${chosen}.`)) ?? sources[0])?.name ?? "");
  const source = sources.find(({ name }) => name === (from ?? picked)) ?? null;
  const [words, setWords] = useState("");
  const [why, setWhy] = useState<string | null>(null);
  const [isSending, setSending] = useState(false);
  const columns = useColumns(source?.is === "table" ? source.name : "", state);
  const known = source?.is === "images" ? NO_COLUMNS : columns;
  const images = sources.find(({ is }) => is === "images")?.name ?? "";
  const own = source && sourceOf(source.name, steps);
  const rows = own?.step.results.length === 1 ? own.step.rows : null;
  const fits = useMemo(
    () => (source && known ? fitting(parts, source, images, known, rows) : []),
    [parts, source?.name, source?.is, images, known, rows],
  );
  if (!source || !own) return <p className="soft">There is no table or image to draw yet. Add data or a step first.</p>;
  const seen = found(fits, words);
  const send = (sending: ReturnType<Send>) => {
    setSending(true);
    void sending.then((why) => {
      setWhy(why);
      setSending(false);
    });
  };
  /** Only a look at the rows tells whether they fit. If not, the form shows why. */
  const take = async (show: Show) => {
    try {
      const figure = await server.figure({ part: show.part, settings: show.settings }, new AbortController().signal);
      if (figure.is === "nothing") {
        ask(show);
        return null;
      }
    } catch (error) {
      if (!(error instanceof Refusal)) return "`cakrawala board` does not answer.";
      ask(show);
      return null;
    }
    return add({ show });
  };
  const choose = (fit: Fit) => {
    if (fit.lacks !== null || isSending) return;
    if (!isReady(fit)) return ask(fit.show);
    send(take(fit.show));
  };
  const trouble = why && <Message is="note" role="alert"><Named text={why} /></Message>;
  return (
    <section className="new-chart" aria-label={`Chart of ${source.name}`}>
      {from === null ? (
        <div className="of"><b>Chart of</b><List isCode words="Result" value={source.name} all={sources.map(({ name }) => ({ value: name }))} onPick={pick} /></div>
      ) : <p><b>Chart of <span className="code">{source.name}</span></b></p>}
      {own.step.standing.is === "inside" ? (
        <>
          <p className="soft">
            <Named text={`\`${own.step.name}\` runs inside other steps, so its columns are not known yet. Begin with a small table. Then it keeps its result, and the table can become a chart.`} />
          </p>
          <Button kind="main" isOff={isSending} onClick={() => send(add({ table: source.name, rows: 5 }))}>Add the table</Button>
          {trouble}
        </>
      ) : !isThere(own) ? (
        <p className="soft">{noResultYet(own.step)} Its columns are known when it ran, and then you can add a chart.</p>
      ) : (
        <>
          <TextField
            className="search"
            words="Search all charts"
            hint="Search, for example “spread”"
            isSearch
            isFirst
            value={words}
            onType={setWords}
            onKey={(event) => {
              const first = seen.find(({ lacks }) => lacks === null);
              if (event.key === "Enter" && first) choose(first);
            }}
          />
          <div className="choices">
            {seen.map((fit) => {
              const { part, lacks, asks } = fit;
              return (
                <Press key={part.name} className="tile" title={part.about} aria-disabled={lacks !== null || undefined} onClick={() => choose(fit)}>
                  <Picture of={part.name} />
                  {part.title}
                  {(lacks ?? asks) !== null && <span className="soft small">{lacks ?? `Asks for: ${asks!.toLowerCase()}`}</span>}
                </Press>
              );
            })}
            {seen.length === 0 && known && parts.length > 0 && <p className="soft">No chart has these words.</p>}
          </div>
          {trouble}
          <p className="soft small">It takes columns that fit, so the chart shows at once.</p>
        </>
      )}
    </section>
  );
}

const NO_COLUMNS: [] = [];
