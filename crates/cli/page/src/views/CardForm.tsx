// A new card, or one that will be another one. What it will look like stands next to it and
// changes at once. Every field can stay empty.

import { useServer } from "../at.ts";
import { useLoad } from "../load.ts";
import { Named } from "../Named.tsx";
import { sentence } from "../panel/Panel.tsx";
import type { Rows } from "../panel/Table.tsx";
import { useEffect, useRef, useState, type ReactNode } from "../react.ts";
import type { State } from "../state.ts";
import { colourOf, HUES, ROWS, ViewCard } from "./ViewCard.tsx";
import {
  COLOURS, fillColumns, finished, firstColumns, isThere, saysNothing, sourceOf, sourcesFor, valueOf, versionOf, WAYS,
  type Colour, type Column, type Fits, type Layer, type Shows, type Way,
} from "./views.ts";

const WORDS: Record<Way, string> = { line: "Line", bars: "Bars", points: "Points", band: "Band" };

/** The card that somebody works on, and what to do with it. */
export type Form = {
  shows: Shows;
  isNew: boolean;
  isSending: boolean;
  /** `how` gets what is there then, because the columns of a table can come later. */
  write: (how: (shows: Shows) => Shows) => void;
  /** Gives why it is not saved, or nothing if it is. */
  save: () => Promise<string | null>;
  drop: () => void;
};

/** A new chart begins with the step that is `chosen`. */
type Props = { form: Form; state: State; chosen: string | null };

export function CardForm({ form, state, chosen }: Props) {
  const { shows } = form;
  const [why, setWhy] = useState<string | null>(null);
  const steps = state.steps ?? [];
  const set = (some: Partial<Shows>) => form.write((shows) => ({ ...shows, ...some }));
  const setLayer = (at: number, how: (layer: Layer) => Layer) =>
    form.write((shows) => ({ ...shows, draw: shows.draw.map((layer, i) => (i === at ? how(layer) : layer)) }));
  const tables = sourcesFor("table", steps);
  const pictures = sourcesFor("picture", steps);
  const isNothing = saysNothing(finished(shows));
  const addLayer = () => {
    const last = shows.draw.at(-1);
    // A single number makes no line.
    const isSingle = (table: string) => {
      const found = valueOf(sourceOf(table, steps)!);
      return typeof found === "object" && "value" in found;
    };
    const own = tables.find((table) => (table === chosen || table.startsWith(`${chosen}.`)) && !isSingle(table));
    // What a step made says more than the data that came in.
    const made = tables.find((table) => sourceOf(table, steps)?.step.kind !== "data");
    const from = last?.from ?? own ?? made ?? tables[0] ?? "";
    set({ draw: [...shows.draw, { way: last?.way ?? "line", columns: [], from, name: null, colour: null }] });
  };
  return (
    <div className="views two">
      <form
        className="card-form"
        aria-label={form.isNew ? "New card" : "Change the card"}
        onSubmit={(event) => {
          event.preventDefault();
          if (isNothing || form.isSending) return;
          void form.save().then(setWhy);
        }}
      >
        <Row words="Title">
          <Text words="Title" value={shows.title} onType={(title) => set({ title })} isFirst />
        </Row>
        <Row words="Large value">
          <Choose words="Large value" fits="value" state={state} value={shows.value} onPick={(value) => set({ value })} />
          <Text words="What it says" hint="what it says" value={shows.note} onType={(note) => set({ note })} />
        </Row>
        <Row words="Chart">
          {shows.draw.map((layer, at) => (
            <OneLayer
              key={at}
              layer={layer}
              at={at}
              tables={tables}
              state={state}
              onChange={(how) => setLayer(at, how)}
              onColumns={(columns, isOther) =>
                form.write((shows) => ({
                  ...shows,
                  across: shows.across ?? firstColumns(columns).across,
                  draw: shows.draw.map((layer, i) => (i === at ? fillColumns(layer, columns, isOther) : layer)),
                }))}
              onDelete={() => set({ draw: shows.draw.filter((_, i) => i !== at) })}
            />
          ))}
          <button type="button" className="link" disabled={tables.length === 0} onClick={addLayer}>
            {shows.draw.length === 0 ? "+ Line, bars, points or band" : "+ Another line, bars, points or band"}
          </button>
        </Row>
        {shows.draw.length > 0 && (
          <Row words="Across">
            <Across from={shows.draw[0]!.from} state={state} value={shows.across} onPick={(across) => set({ across })} />
          </Row>
        )}
        {(pictures.length > 0 || shows.picture !== null) && (
          <Row words="Picture">
            <Choose words="Picture" fits="picture" state={state} value={shows.picture} onPick={(picture) => set({ picture })} />
          </Row>
        )}
        <Row words="Table">
          <Choose words="Table" fits="table" state={state} value={shows.table} onPick={(table) => set({ table })} />
          {shows.table !== null && (
            <label className="rows-of">
              <input
                className="field"
                type="number"
                min={1}
                max={100}
                value={shows.rows ?? ROWS}
                onChange={({ target }) => {
                  const rows = Math.round(target.valueAsNumber);
                  set({ rows: Number.isNaN(rows) ? null : Math.max(1, Math.min(100, rows)) });
                }}
              />
              rows
            </label>
          )}
        </Row>
        <Row words="Text">
          <textarea className="field" aria-label="Text" rows={3} value={shows.text ?? ""} onChange={(event) => set({ text: event.target.value || null })} />
        </Row>
        <Row words="">
          <button type="submit" className="go" aria-disabled={isNothing || form.isSending || undefined}>
            {form.isNew ? "Add card" : "Save card"}
          </button>
          <button type="button" className="link" onClick={form.drop}>Cancel</button>
          {why && <p className="tone-note small" role="alert"><Named text={sentence(why)} /></p>}
        </Row>
      </form>
      <section className="view-card" aria-label="What it looks like">
        <ViewCard shows={{ ...finished(shows), title: shows.title }} state={state} />
        {isNothing && <p className="soft">What you choose shows here.</p>}
      </section>
    </div>
  );
}

const Row = ({ words, children }: { words: string; children: ReactNode }) => (
  <div className="row">
    <span className="soft">{words}</span>
    <div>{children}</div>
  </div>
);

type TextProps = { words: string; hint?: string; value: string | null; onType: (text: string | null) => void; isFirst?: boolean };

const Text = ({ words, hint, value, onType, isFirst }: TextProps) => (
  <input
    className="field text"
    aria-label={words}
    placeholder={hint}
    value={value ?? ""}
    autoFocus={isFirst}
    autoComplete="off"
    onChange={(event) => onType(event.target.value || null)}
  />
);

type SelectProps = {
  words: string;
  value: string | null;
  all: readonly string[];
  /** What stands there if nothing is chosen. Without it, something has to be. */
  none?: string;
  onPick: (one: string | null) => void;
};

/** What was chosen stays, also if it is not there now. */
const Select = ({ words, value, all, none, onPick }: SelectProps) => (
  <select className="field code" aria-label={words} value={value ?? ""} onChange={(event) => onPick(event.target.value || null)}>
    {none !== undefined && <option value="">{none}</option>}
    {value !== null && value !== "" && !all.includes(value) && <option value={value}>{value}</option>}
    {all.map((one) => <option key={one} value={one}>{one}</option>)}
  </select>
);

type ChooseProps = { words: string; fits: Fits; state: State; value: string | null; onPick: (one: string | null) => void };

const Choose = ({ fits, state, ...rest }: ChooseProps) => (
  <Select {...rest} all={sourcesFor(fits, state.steps ?? [])} none="none" />
);

/** The columns of a table. Nothing as long as nobody knows them. */
function useColumns(from: string, state: State): Column[] | null {
  const { read } = useServer();
  const source = sourceOf(from, state.steps ?? []);
  const isKnown = source !== null && isThere(source);
  const what = JSON.stringify([from, isKnown && versionOf(source.step, state)]);
  const { value } = useLoad(what, async (signal) => {
    if (!isKnown) return null;
    const { step, result } = source;
    const { columns } = await read<Rows>(step.name, "rows", { most: 1, ...(result && { result }) }, signal);
    return { from, columns };
  });
  return value?.from === from ? value.columns : null;
}

type LayerProps = {
  layer: Layer;
  at: number;
  tables: string[];
  state: State;
  onChange: (how: (layer: Layer) => Layer) => void;
  /** It is known what there is to choose from, and whether somebody chose another table. */
  onColumns: (columns: Column[], isOther: boolean) => void;
  onDelete: () => void;
};

function OneLayer({ layer, at, tables, state, onChange, onColumns, onDelete }: LayerProps) {
  const { way, columns, from, name } = layer;
  const known = useColumns(from, state);
  const isOther = useRef(false);
  useEffect(() => {
    if (!known) return;
    onColumns(known, isOther.current);
    isOther.current = false;
  }, [known, way]);
  const pickTable = (from: string | null) => {
    isOther.current = true;
    onChange((layer) => ({ ...layer, from: from ?? "" }));
  };
  const colour = colourOf(layer, at);
  const column = (i: number, words: string) => (
    <ColumnOf
      words={words}
      value={columns[i] ?? ""}
      known={known}
      onPick={(name) => onChange((layer) => ({ ...layer, columns: Object.assign([...layer.columns], { [i]: name }) }))}
    />
  );
  return (
    <div className="layer" role="group" aria-label={`${WORDS[way]} ${at + 1}`}>
      <select className="field" aria-label="How it is drawn" value={way} onChange={({ target }) => onChange((layer) => ({ ...layer, way: target.value as Way }))}>
        {WAYS.map((way) => <option key={way} value={way}>{WORDS[way]}</option>)}
      </select>
      {way === "band" ? <>from {column(0, "Lower column")} to {column(1, "Upper column")} in</> : <>of {column(0, "Column")} from</>}
      <Select words="Table" value={from} all={tables} onPick={pickTable} />
      <span className="hue">
        <i style={{ background: HUES[colour] }} />
        <select className="field" aria-label="Colour" value={colour} onChange={({ target }) => onChange((layer) => ({ ...layer, colour: target.value as Colour }))}>
          {COLOURS.map((one) => <option key={one} value={one}>{one}</option>)}
        </select>
      </span>
      <Text words="Name in the chart" hint="name" value={name} onType={(name) => onChange((layer) => ({ ...layer, name }))} />
      <button type="button" className="link" aria-label={`Remove ${WORDS[way].toLowerCase()} ${at + 1}`} onClick={onDelete}>Remove</button>
    </div>
  );
}

type ColumnProps = { words: string; value: string; known: Column[] | null; onPick: (name: string) => void };

/** Before the first run nobody knows the columns, and one can type the name. */
const ColumnOf = ({ words, value, known, onPick }: ColumnProps) =>
  known
    ? <Select words={words} value={value} all={known.map(({ name }) => name)} onPick={(name) => onPick(name ?? "")} />
    : <input className="field code short" aria-label={words} placeholder="column" value={value} spellCheck={false} onChange={(event) => onPick(event.target.value)} />;

function Across({ from, state, value, onPick }: { from: string; state: State; value: string | null; onPick: (name: string | null) => void }) {
  const known = useColumns(from, state);
  return <ColumnOf words="Column from left to right" value={value ?? ""} known={known} onPick={(name) => onPick(name || null)} />;
}
