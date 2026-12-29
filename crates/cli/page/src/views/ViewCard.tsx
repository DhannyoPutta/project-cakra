// One card of a view. The order is always the same, whatever the file says first. It only
// shows results that are there, and never starts anything.

import { useServer } from "../at.ts";
import { useFile, useLoad } from "../load.ts";
import { Named } from "../Named.tsx";
import { Note, sentence } from "../panel/Panel.tsx";
import { Grid, type Rows } from "../panel/Table.tsx";
import { Figure } from "../parts/chart/Figure.tsx";
import type { Look } from "../parts/chart/look.ts";
import type { AskRow } from "../parts/chart/plot.ts";
import type { AskImage } from "../parts/chart/Marked.tsx";
import { useMemo, type ReactNode } from "../react.ts";
import { Safe } from "../Safe.tsx";
import type { State, Step } from "../state.ts";
import { figureOf, type Drawn, type Layered } from "./layers.ts";
import {
  COLOURS, isThere, isWhole, sourceOf, stepOf, resultsOf, usedBy, valueOf, versionOf, type Colour, type Layer, type Show, type Shows, type Source,
} from "./views.ts";

export const colourOf = ({ colour }: Layer, index: number): Colour => colour ?? COLOURS[index % COLOURS.length]!;

/** Of a table, if the card does not say how many. */
export const ROWS = 5;

type Props = {
  shows: Shows;
  state: State;
  /** What to say about something wrong in the card, with the line if it is in a file. */
  acts?: ReactNode;
  /** The steps that a proposal changes. What is not there or wrong now can be there after it. */
  coming?: ReadonlySet<string>;
  /** On the canvas. */
  isSmall?: boolean;
};

const NONE: ReadonlySet<string> = new Set();

export function ViewCard({ shows, state, acts, coming = NONE, isSmall = false }: Props) {
  const steps = state.steps ?? [];
  const { title, value, note, across, draw, show, picture, table, rows, text, style } = shows;
  const layers = draw.filter(isWhole);
  const called = title ?? "without a title";
  // With a large value, the note says what that is.
  const hasNote = note !== null && value === null;
  const { look, isSoon, says } = useStyle(style, state, coming);
  const about = { title: called, hasNote, look, isShared: typeof style === "string", state, coming, isSmall };
  return (
    <>
      <div className="title-line">
        <h3>{title}</h3>
        <Age steps={steps} shows={shows} />
        {acts}
      </div>
      <Safe words="This card cannot be shown. This is a bug on our side. Your files are as they were.">
        {value !== null
          ? <From name={value} steps={steps} coming={coming}>{(source) => <Value source={source} name={value} note={note} coming={coming} />}</From>
          : note && <p className="soft card-note">{note}</p>}
        {isSoon && <div className="no-chart" />}
        {!isSoon && layers.length > 0 && across !== null && <Layers layers={layers} across={across} {...about} />}
        {!isSoon && show !== null && <Part show={show} {...about} />}
        {says}
        {picture !== null && <From name={picture} steps={steps} coming={coming}>{(source) => <Picture source={source} state={state} />}</From>}
        {table !== null && <From name={table} steps={steps} coming={coming}>{(source) => <Few source={source} most={rows ?? ROWS} state={state} />}</From>}
        {text && <p className="says">{text}</p>}
      </Safe>
    </>
  );
}

/** Whether something on it is not what the project would give now. */
function Age({ steps, shows }: { steps: Step[]; shows: Shows }) {
  const old = usedBy(shows).flatMap((name) => {
    const step = sourceOf(name, steps)?.step;
    return step?.old ? [step] : [];
  });
  if (old.length === 0) return null;
  const names = [...new Set(old.map(({ name }) => name))].join(", ");
  const isSure = old.some(({ old }) => old !== "maybe");
  return (
    <span className="small tone-note" title={`From an earlier run: ${names}`}>
      {isSure ? "Out of date" : "May be out of date"}
    </span>
  );
}

type FromProps = { name: string; steps: Step[]; coming: ReadonlySet<string>; children: (source: Source) => ReactNode };

/** Something from a result, or that it is not there yet. */
function From({ name, steps, coming, children }: FromProps) {
  const source = sourceOf(name, steps);
  if (!source && isComing(name, coming)) return <Soon name={name} />;
  if (!source) return <Wrong message={`there is no step \`${name}\``} />;
  if (!isThere(source)) return <None names={[name]} steps={steps} coming={coming} />;
  return children(source);
}

const isComing = (name: string, coming: ReadonlySet<string>) => coming.has(stepOf(name));

/** `why` is what is in the way now. */
const Soon = ({ name, why }: { name: string; why?: string }) => (
  <p className="soft">
    <Named
      text={why === undefined
        ? `\`${stepOf(name)}\` comes with this proposal, and has a result after the next run.`
        : `${large(sentence(why))} This proposal changes \`${stepOf(name)}\`, so that can be different after the next run.`}
    />
  </p>
);

/** Steps of a database cannot have `save`. */
const KEEPS = "Add a chart of it on the canvas. Then it keeps its result, and this card can show it too.";

function None({ names, steps, coming = NONE }: { names: string[]; steps: Step[]; coming?: ReadonlySet<string> }) {
  const next = names.find((name) => sourceOf(name, steps) === null && isComing(name, coming));
  if (next !== undefined) return <Soon name={next} />;
  const inner = names.filter((name) => sourceOf(name, steps)?.step.standing.is === "inside");
  const isOfDatabase = inner.some((name) => sourceOf(name, steps)!.step.kind === "database");
  const all = inner.length > 0 ? inner : names;
  const listed = all.map((name) => `\`${name}\``).join(" and ");
  const [has, runs, its, it] = all.length > 1 ? ["have", "run", "their", "them"] : ["has", "runs", "its", "it"];
  return (
    <p className="soft">
      <Named
        text={inner.length > 0
          // No run ever gives it one.
          ? `${listed} ${runs} inside other steps and ${has} no result of ${its} own. ${isOfDatabase ? KEEPS : `To show ${it} here, add \`save = true\` to ${it} in \`cakrawala.toml\`.`}`
          : `${listed} ${has} no result yet.`}
      />
    </p>
  );
}

/** What is wrong with a card, and where in its file. */
export const Wrong = ({ line, message }: { line?: number | null; message: string }) => (
  <p className="tone-extreme wrong"><Named text={line ? `Line ${line}: ${sentence(message)}` : large(sentence(message))} /></p>
);

const large = (words: string) => words.charAt(0).toUpperCase() + words.slice(1);

type ValueProps = { source: Source; name: string; note: string | null; coming: ReadonlySet<string> };

function Value({ source, name, note, coming }: ValueProps) {
  const found = valueOf(source);
  if (found === "soon") return null;
  if ("why" in found && isComing(name, coming)) return <Soon name={name} why={`\`${name}\` ${found.why}`} />;
  if ("why" in found) return <Wrong message={`\`${name}\` ${found.why}`} />;
  return (
    <p className="large soft">
      <b>{found.value ?? "empty"}</b> {note}
    </p>
  );
}

type Styled = { look: Look | null; isSoon?: boolean; says: ReactNode };

/** How the chart looks, if the card says it itself or names a result. Without that result, the
 * chart is there and looks as usual. */
function useStyle(style: Shows["style"], state: State, coming: ReadonlySet<string>): Styled {
  const { read } = useServer();
  const steps = state.steps ?? [];
  const name = typeof style === "string" ? style : null;
  const source = name === null ? null : sourceOf(name, steps);
  const isReady = source !== null && isThere(source);
  const { value, problem } = useLoad(JSON.stringify([name, isReady, isReady && versionOf(source.step, state)]), (signal) =>
    isReady ? read<Look>(source.step.name, "style", source.result === null ? {} : { result: source.result }, signal) : Promise.resolve(null));
  // The same as long as it says the same, or each chart would be drawn again whenever a step runs.
  const own = useMemo(() => (name === null ? (style as Look | null) : null), [JSON.stringify(style)]);
  if (name === null) return { look: own, says: null };
  if (!source && !isComing(name, coming)) return { look: null, says: <Wrong message={`there is no step \`${name}\``} /> };
  if (!isReady) return { look: null, says: <None names={[name]} steps={steps} coming={coming} /> };
  // Not first with other colours.
  if (value === null && problem === null) return { look: null, isSoon: true, says: null };
  return { look: value, says: problem === null ? null : isComing(name, coming) ? <Soon name={name} why={problem} /> : <Wrong message={problem} /> };
}

type ChartProps = { title: string; hasNote: boolean; look: Look | null; isShared: boolean; state: State; coming: ReadonlySet<string>; isSmall: boolean };
type LayersProps = ChartProps & { layers: Layer[]; across: string };

/** All layers come together, because they share one scale. */
function Layers({ layers, across, title, hasNote, look, isShared, state, coming, isSmall }: LayersProps) {
  const { read } = useServer();
  const steps = state.steps ?? [];
  const sources = layers.map(({ from }) => sourceOf(from, steps));
  const missing = layers.filter((_, i) => !sources[i] || !isThere(sources[i])).map(({ from }) => from);
  const keyOf = ({ way, columns, from }: Layer) => JSON.stringify([way, columns, from, across]);
  const versions = sources.map((source) => source && versionOf(source.step, state));
  const what = JSON.stringify([missing.length, layers.map(keyOf), versions]);
  const { value } = useLoad(what, (signal) =>
    Promise.all(
      (missing.length > 0 ? [] : layers).map(async (layer, i) => {
        const { step, result } = sources[i]!;
        const [column, upper] = layer.columns as [string, string?];
        const about = { way: layer.way, across, column, ...(upper && { upper }), ...(result && { result }) };
        try {
          return { key: keyOf(layer), layer, drawn: await read<Drawn>(step.name, "drawn", about, signal) };
        } catch (error) {
          return { key: keyOf(layer), layer, problem: (error as Error).message };
        }
      }),
    ),
  );
  // What is typed into a form changes no numbers, so nothing is read again for it.
  const looks = JSON.stringify(layers.map(({ name, colour }) => [name, colour]));
  const figure = useMemo(() => {
    const all = value ?? [];
    return figureOf(all.flatMap(({ key, layer, drawn }, i): Layered[] => {
      const now = layers[i] && keyOf(layers[i]) === key ? layers[i] : layer;
      return drawn ? [{ way: now.way, name: nameOf(now, layers), colour: colourOf(now, i), drawn }] : [];
    }), across);
  }, [value, looks]);
  if (missing.length > 0) return <None names={[...new Set(missing)]} steps={steps} coming={coming} />;
  if (!value) return <div className="no-chart" />;
  const wrong = value.findIndex(({ problem }) => problem !== undefined);
  // It can need a column that only the new code gives.
  const { from } = layers[wrong] ?? value[wrong]?.layer ?? { from: "" };
  if (wrong >= 0 && isComing(from, coming)) return <Soon name={from} why={value[wrong]!.problem!} />;
  // The line of now. Something above it in the file can be longer since then.
  if (wrong >= 0) return <Wrong line={(layers[wrong] ?? value[wrong]!.layer).line} message={value[wrong]!.problem!} />;
  return <Figure figure={figure} title={title} hasNote={hasNote} look={look} isShared={isShared} isSmall={isSmall} />;
}

/** A ready-made part. The engine knows what it needs, and gives something that can be drawn. */
function Part({ show, title, hasNote, look, isShared, state, coming, isSmall }: ChartProps & { show: Show }) {
  const server = useServer();
  const steps = state.steps ?? [];
  const names = resultsOf(show);
  const sources = names.map((name) => sourceOf(name, steps));
  const missing = names.filter((_, i) => !sources[i] || !isThere(sources[i]));
  const versions = sources.map((source) => source && versionOf(source.step, state));
  const what = JSON.stringify([missing.length, show.part, show.settings, versions]);
  const { value: figure, problem } = useLoad(what, (signal) =>
    missing.length > 0 ? Promise.resolve(null) : server.figure({ part: show.part, settings: show.settings }, signal));
  const askImage = useMemo((): AskImage => ({
    what,
    load: (of, file, signal) => {
      const source = sourceOf(of, steps)!;
      return server.fetchImage(source.step.name, source.result, file, signal);
    },
  }), [what]);
  const ask = useMemo((): AskRow => (row, signal) => server.rowOf({ part: show.part, settings: show.settings }, row, signal), [what]);
  if (missing.length > 0) return <None names={missing} steps={steps} coming={coming} />;
  const next = names.find((name) => isComing(name, coming));
  if (problem && next !== undefined) return <Soon name={next} why={problem} />;
  if (problem) return <Wrong line={show.line} message={problem} />;
  return figure ? <Figure figure={figure} title={title} hasNote={hasNote} look={look} isShared={isShared} isSmall={isSmall} ask={ask} askImage={askImage} /> : <div className="no-chart" />;
}

/** The name in the file, or what tells it from the others. */
function nameOf({ name, columns, from }: Layer, all: Layer[]): string {
  if (name) return name;
  const column = columns.join(" to ");
  const isOnly = all.filter((other) => other.columns.join(" to ") === column).length === 1;
  return isOnly ? column : `${column} of ${from}`;
}

type PartProps = { source: Source; state: State };

function Picture({ source: { step, result }, state }: PartProps) {
  const { fetchFile } = useServer();
  const name = result ?? step.results[0]!.name;
  const { address, problem } = useFile(`${name} ${versionOf(step, state)}`, (signal) => fetchFile(step.name, name, signal));
  if (problem) return <Note>{sentence(problem)}</Note>;
  return address && <img className="picture" src={address} alt={`${name} of ${step.name}`} />;
}

function Few({ source: { step, result }, most, state }: PartProps & { most: number }) {
  const { read } = useServer();
  type Counted = Rows & { all_rows: number | null };
  const { value: table, problem } = useLoad(`${result} ${most} ${versionOf(step, state)}`, (signal) =>
    read<Counted>(step.name, "rows", { most, ...(result && { result }) }, signal),
  );
  if (problem) return <Note>{sentence(problem)}</Note>;
  if (!table) return null;
  const shown = table.rows.length;
  return (
    <>
      <div className="few"><Grid table={table} /></div>
      {table.has_more && (
        <p className="small soft">
          {table.all_rows === null ? `The first ${shown} rows` : `${shown} of ${table.all_rows.toLocaleString("en")} rows`}
        </p>
      )}
    </>
  );
}
