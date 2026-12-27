// What the tabs of a step say about it in an earlier run. Only to look at.

import { Here, useServer } from "../at.ts";
import { showCode } from "../code/codemirror.ts";
import { useLoad } from "../load.ts";
import { Named } from "../Named.tsx";
import { Results } from "../panel/Results.tsx";
import { Note, sentence, versionOf, type Seen } from "../panel/Panel.tsx";
import type { OfStep } from "../panel/areas.ts";
import { useEffect, useMemo, useRef, useState, type ReactNode } from "../react.ts";
import type { Read } from "../server.ts";
import { Told } from "../story/Story.tsx";
import { ViewCard, Wrong } from "../views/ViewCard.tsx";
import { howItWent, type Then } from "./history.ts";

type Props = { step: Seen; state: Then };

/** Its parts ask the server for what they were in that run. */
function InThen({ state, children }: { state: Then; children: ReactNode }) {
  const server = useServer();
  const { id } = state.past;
  return <Here value={useMemo(() => server.asOf(id), [server, id])}>{children}</Here>;
}

type OtherTab = Exclude<OfStep, "Story">;

export const StepThen = ({ tab, step, state }: Props & { tab: OtherTab }) => (
  <InThen state={state}><Body tab={tab} step={step} state={state} /></InThen>
);

function Body({ tab, step, state }: Props & { tab: OtherTab }) {
  switch (tab) {
    case "Result":
      return <Results step={step} state={state} runThis={null} />;
    case "Code":
      return <CodeThen step={step} />;
    case "Setup":
      return <SetupThen step={step} state={state} />;
    case "Output":
      return step.standing.message
        ? <pre className="tone-extreme">{step.standing.message}</pre>
        : <Note>The history keeps what a step gave, and not what it printed.</Note>;
    case "Why":
      return <p>{howItWent(step.standing)}</p>;
  }
}

function CodeThen({ step }: { step: Seen }) {
  const { read } = useServer();
  const { value, problem } = useLoad(`code ${versionOf(step)}`, (signal) => read<Read>(step.name, "code", {}, signal));
  if (problem) return <Note>{sentence(problem)}</Note>;
  if (!value) return null;
  const { run, file, text } = value;
  return (
    <div className="code-of-step">
      {run !== null && <pre className="run">{run}</pre>}
      {file && <p className="soft small code">{file}</p>}
      {text !== null && <Shown file={file ?? step.name} text={text} />}
    </div>
  );
}

const NO_LINES: ReadonlySet<number> = new Set();

function Shown({ file, text }: { file: string; text: string }) {
  const place = useRef<HTMLDivElement>(null);
  useEffect(() => showCode(place.current!, file, text, NO_LINES), [file, text]);
  return <div ref={place} className="editor" />;
}

const Line = ({ words, children }: { words: string; children: ReactNode }) => (
  <div className="row">
    <span className="soft">{words}</span>
    <div>{children}</div>
  </div>
);

function SetupThen({ step, state }: Props) {
  const { settings, may } = step.setup;
  const waits = (state.wires ?? []).filter(({ to, input }) => to === step.name && input === null);
  const allowed = may && [
    ...(may.everything ? ["everything on this computer"] : []),
    ...(may.network ? ["the internet"] : []),
    ...(may.gpu ? ["the graphics card"] : []),
    ...may.paths.map((path) => `\`${path}\``),
  ];
  if (step.kind === "data") return <div className="setup"><Line words="File"><span className="code">{step.file}</span></Line></div>;
  return (
    <div className="setup">
      <Line words="Gets">
        {step.inputs.length + waits.length === 0 && <span className="soft">nothing</span>}
        {step.inputs.map(({ name, from, result }) => (
          <span key={`${name} ${from} ${result}`} className="one">
            <span className="code">{name}</span> from <span className="code">{result === "output" ? from : `${from}.${result}`}</span>
          </span>
        ))}
        {waits.map(({ from, answer }) => (
          <span key={`after ${from} ${answer}`} className="one">
            {answer === null ? "after" : "when"} <span className="code">{from}</span>{answer !== null && ` says ${answer}`}
          </span>
        ))}
      </Line>
      <Line words="Gives">
        {step.results.map(({ name, type }) => (
          <span key={name} className="one"><span className="code">{name}</span> {type}</span>
        ))}
      </Line>
      {settings && settings.length > 0 && (
        <Line words="Settings">
          {settings.map(({ name, value }) => (
            <span key={name} className="one"><span className="code">{name}</span> {value}</span>
          ))}
        </Line>
      )}
      {allowed && allowed.length > 0 && <Line words="May use"><Named text={allowed.join(", ")} /></Line>}
    </div>
  );
}

/** The story as it was, with the results of that run. */
export const StoryThen = ({ step, state }: { step: string; state: Then }) => (
  <InThen state={state}><Told key={`${state.past.id} ${step}`} step={step} state={state} /></InThen>
);

/** The views as they were, with the results of that run. */
export function ViewsThen({ state }: { state: Then }) {
  const { views } = state;
  const [picked, pick] = useState<string | null>(null);
  const shown = views.find(({ name }) => name === picked) ?? views[0];
  if (!shown) return <p className="soft">There was no view in this run.</p>;
  const { mistake, cards, title, name } = shown;
  return (
    <InThen state={state}>
      <div className="views">
        <div className="bar">
          {views.length > 1 ? (
            <select className="field" aria-label="View" value={name} onChange={(event) => pick(event.target.value)}>
              {views.map(({ name, title }) => <option key={name} value={name}>{title ?? name}</option>)}
            </select>
          ) : <h2>{title ?? name}</h2>}
        </div>
        {mistake && <Wrong {...mistake} />}
        <div className="cards">
          {cards.map((card, at) => (
            <section key={`${name} ${at}`} className="view-card" aria-label={card.title ?? `Card ${at + 1}`}>
              {card.mistake ? <><h3>{card.title}</h3><Wrong {...card.mistake} /></> : <ViewCard shows={card} state={state} />}
            </section>
          ))}
        </div>
      </div>
    </InThen>
  );
}
