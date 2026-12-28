// A new card, or one that will be another one. What it will look like stands next to it and
// changes at once. Every field can stay empty.

import { useServer } from "../at.ts";
import { useLoad } from "../load.ts";
import { Named } from "../Named.tsx";
import { sentence } from "../panel/Panel.tsx";
import type { Rows } from "../panel/Table.tsx";
import { Button, Sign } from "../parts/Button.tsx";
import { LongField, NumberField, TextField } from "../parts/Field.tsx";
import { hueOf } from "../parts/chart/colours.ts";
import { List, type Choice } from "../parts/List.tsx";
import { useEffect, useRef, useState, type ReactNode } from "../react.ts";
import type { State } from "../state.ts";
import { theme } from "../theme.ts";
import { colourOf, ROWS, ViewCard } from "./ViewCard.tsx";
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
        {/* A card has either layers or a ready-made part. */}
        {shows.show === null && <Row words="Chart">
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
          <Button kind="text" isOff={tables.length === 0} onClick={addLayer}>
            {shows.draw.length === 0 ? "+ Line, bars, points or band" : "+ Another line, bars, points or band"}
          </Button>
        </Row>}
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
            <NumberField className="rows-of" words="Rows" unit="rows" from={1} to={100} value={shows.rows ?? ROWS} onType={(rows) => set({ rows: Math.round(rows) })} />
          )}
        </Row>
        <Row words="Text">
          <LongField className="wide" words="Text" value={shows.text ?? ""} onType={(text) => set({ text: text || null })} />
        </Row>
        <Row words="">
          <Button kind="main" isSend isOff={isNothing || form.isSending}>{form.isNew ? "Add card" : "Save card"}</Button>
          <Button onClick={form.drop}>Cancel</Button>
          {why && <p className="tone-note" role="alert"><Named text={sentence(why)} /></p>}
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
  <TextField className="text" words={words} hint={hint} value={value ?? ""} isFirst={isFirst} onType={(text) => onType(text || null)} />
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
function Select({ words, value, all, none, onPick }: SelectProps) {
  const choices: Choice[] = all.map((one) => ({ value: one }));
  if (value !== null && value !== "" && !all.includes(value)) choices.unshift({ value });
  if (none !== undefined) choices.unshift({ value: "", words: none });
  return <List isCode words={words} value={value ?? ""} all={choices} onPick={(one) => onPick(one || null)} />;
}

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
      <div>
        <List
          words="How it is drawn"
          value={way}
          all={WAYS.map((way) => ({ value: way, words: WORDS[way] }))}
          onPick={(way) => onChange((layer) => ({ ...layer, way: way as Way }))}
        />
        {way === "band" ? <>from {column(0, "Lower column")} to {column(1, "Upper column")} in</> : <>of {column(0, "Column")} from</>}
        <Select words="Table" value={from} all={tables} onPick={pickTable} />
        <List
          words="Colour"
          value={colour}
          all={COLOURS.map((one) => ({ value: one, colour: hueOf[one] }))}
          onPick={(colour) => onChange((layer) => ({ ...layer, colour: colour as Colour }))}
        />
        <Text words="Name in the chart" hint="name" value={name} onType={(name) => onChange((layer) => ({ ...layer, name }))} />
      </div>
      <Sign words={`Remove ${WORDS[way].toLowerCase()} ${at + 1}`} sign={theme.signs.close} onClick={onDelete} />
    </div>
  );
}

type ColumnProps = { words: string; value: string; known: Column[] | null; onPick: (name: string) => void };

/** Before the first run nobody knows the columns, and one can type the name. */
const ColumnOf = ({ words, value, known, onPick }: ColumnProps) =>
  known
    ? <Select words={words} value={value} all={known.map(({ name }) => name)} onPick={(name) => onPick(name ?? "")} />
    : <TextField isCode className="short" words={words} hint="column" value={value} onType={onPick} />;

function Across({ from, state, value, onPick }: { from: string; state: State; value: string | null; onPick: (name: string | null) => void }) {
  const known = useColumns(from, state);
  return <ColumnOf words="Column from left to right" value={value ?? ""} known={known} onPick={(name) => onPick(name || null)} />;
}
