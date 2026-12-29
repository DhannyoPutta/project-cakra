// What a view is (`crates/engine/src/views.rs`), and what it needs from the project. Knows
// nothing of the page.

import { kindOf } from "../panel/kinds.ts";
import { HUES, type Hue } from "../parts/chart/figure.ts";
import type { Look } from "../parts/chart/look.ts";
import { valueWords, type State, type Step } from "../state.ts";

export const WAYS = ["line", "bars", "points", "band"] as const;
export type Way = (typeof WAYS)[number];

/** In the order in which the layers of a chart get them. */
export const COLOURS = HUES;
export type Colour = Hue;

/** Where something is wrong in the file, and what. */
export type Wrong = { line: number | null; message: string };

export type Layer = {
  way: Way;
  /** One, or the lower and the upper one of a band. */
  columns: string[];
  /** A step, or one of its results, such as `forecast.cups`. */
  from: string;
  name: string | null;
  colour: Colour | null;
  line?: number;
};

/** A ready-made part with its settings (`crates/engine/src/parts.rs`). */
export type Show = {
  part: string;
  settings: Record<string, string | number | boolean>;
  line?: number;
};

export type Shows = {
  title: string | null;
  value: string | null;
  note: string | null;
  across: string | null;
  draw: Layer[];
  /** Instead of a chart made of layers. */
  show: Show | null;
  picture: string | null;
  table: string | null;
  rows: number | null;
  text: string | null;
  /** How the chart looks, or the result that says it. */
  style: string | Look | null;
};

export type Card = Shows & { line: number; mistake: Wrong | null };

export type View = {
  /** Of its file, without the ending. */
  name: string;
  title: string | null;
  version: string;
  mistake: Wrong | null;
  cards: Card[];
};

/** One thing that somebody did (`crates/engine/src/views/change.rs`). */
export type Change =
  | { do: "add_view"; title: string }
  | { do: "delete_view"; view: string; version: string }
  | { do: "add_card"; view: string; shows: Shows }
  | { do: "set_card"; view: string; version: string; at: number; shows: Shows }
  | { do: "delete_card"; view: string; version: string; at: number };

export const EMPTY: Shows = {
  title: null, value: null, note: null, across: null, draw: [], show: null, picture: null, table: null, rows: null, text: null, style: null,
};

/** Without where it stands in the file. */
export function showsOf({ title, value, note, across, draw, show, picture, table, rows, text, style }: Shows): Shows {
  const layer = ({ way, columns, from, name, colour }: Layer): Layer => ({ way, columns, from, name, colour });
  return { title, value, note, across, draw: draw.map(layer), show: show && inOrder(show), picture, table, rows, text, style };
}

/** Two that say the same look the same as text. */
const inOrder = ({ part, settings }: Show): Show => ({
  part, settings: Object.fromEntries(Object.entries(settings).sort(([one], [other]) => (one < other ? -1 : 1))),
});

export const isSame = (one: Shows, other: Shows) => JSON.stringify(showsOf(one)) === JSON.stringify(showsOf(other));

/** What two versions of a page have next to each other, without the cards that both have. A card
 * with the same title is the same one, and the rest is new or gone. */
export type Pair = { before: Card | null; now: Card | null };

export function differing(before: Card[], now: Card[]): Pair[] {
  const left = [...before];
  const pull = (is: (card: Card) => boolean): Card | null => {
    const at = left.findIndex(is);
    return at < 0 ? null : left.splice(at, 1)[0]!;
  };
  // First all that are the same, so that none of them is taken for the earlier one of another.
  const open = now.filter((card) => pull((one) => isSame(one, card)) === null);
  const pairs = open.map((card): Pair => ({
    before: pull((one) => one.title === card.title),
    now: card,
  }));
  return [...pairs, ...left.map((card): Pair => ({ before: card, now: null }))];
}

/** Where a card is now that was at this place. Somebody can have changed the file since then.
 * Nothing if it is gone or not clear. */
export function placeOf(cards: Shows[], at: number, before: Shows): number | null {
  if (cards[at] && isSame(cards[at], before)) return at;
  const all = cards.flatMap((card, i) => (isSame(card, before) ? [i] : []));
  return all.length === 1 ? all[0]! : null;
}

export type Source = {
  step: Step;
  /** As the server calls the result. Nothing if the step gives only one. */
  result: string | null;
};

/** The step and the result that a name means. */
export function sourceOf(from: string, steps: Step[]): Source | null {
  const [name, result] = split(from);
  const step = steps.find((step) => step.name === name);
  return step ? { step, result } : null;
}

/** The step in a name such as `forecast.cups`. */
export const stepOf = (from: string): string => split(from)[0];

function split(from: string): [string, string | null] {
  const dot = from.indexOf(".");
  return dot < 0 ? [from, null] : [from.slice(0, dot), from.slice(dot + 1)];
}

/** Whether there is a result to show now. */
export function isThere({ step, result }: Source): boolean {
  if (step.kind === "data") return true;
  const own = step.results.filter(({ name }) => result === null || name === result);
  return own.some(({ is_there, is_old }) => is_there || is_old);
}

/** All that a card shows, by name. */
export const usedBy = ({ value, picture, table, draw, show, style }: Shows): string[] => [
  ...new Set([value, picture, table, ...draw.map(({ from }) => from), ...(show ? resultsOf(show) : []), typeof style === "string" ? style : null].filter((name) => name !== null && name !== "") as string[]),
];

/** The results that a part reads. One that compares two of them has no `from`. A test of the engine
 * checks that every part keeps to these names. */
export const resultsOf = ({ settings }: Show): string[] =>
  [...("from" in settings || "images" in settings ? [settings.from, settings.with] : [settings.before, settings.after]), settings.images].filter((name) => typeof name === "string" && name !== "") as string[];

/** Changes whenever the result of the step can be another one. A run that goes on changes
 * nothing yet. */
export const versionOf = ({ name, kind, old, rows, results, standing }: Step, { looks }: Pick<State, "looks">) =>
  JSON.stringify([name, kind === "data" ? looks : [standing.ran_at ?? standing.is, old, rows, results]]);

/** The large value: a result that is one, or a table with only one. */
export function valueOf({ step, result }: Source): { value: string | null } | { why: string } | "soon" {
  const name = result ?? step.results[0]?.name;
  const look = step.looks.find((look) => look.result === name);
  if (look) return { value: valueWords(look) };
  const isTable = step.results.some((own) => own.name === name && own.shows === "rows");
  const isSeen = step.rows !== null;
  return isTable && isSeen ? { why: "is a table. A large value needs one row with one column" } : "soon";
}

export type Fits = "value" | "table" | "picture" | "images";

/** What a file with the chart of a card is called, if the card has one. */
export const savesAs = ({ title, draw, show }: Shows): string | undefined => (draw.length > 0 || show !== null ? title ?? show?.part ?? "chart" : undefined);

/** What can be chosen for one place on a card, as it is written in the file. */
export const sourcesFor = (fits: Fits, steps: Step[]): string[] =>
  // SQL that runs inside another step has no result of its own.
  resultsFor(fits, steps.filter(({ standing }) => standing.is !== "inside"));

/** The same, also of steps without a result of their own. */
export function resultsFor(fits: Fits, steps: Step[]): string[] {
  return steps
    .flatMap(({ name, results }) =>
      results
        .filter(({ shows, type }) => {
          const isValue = type === "value" || type === "choice";
          if (fits === "value") return isValue || shows === "rows";
          // Not a drawing in SVG, which can hold a program.
          if (fits === "images") return type === "folder" || (shows === "picture" && type !== "svg");
          return shows === (fits === "table" ? "rows" : "picture");
        })
        .map((result) => (results.length === 1 ? name : `${name}.${result.name}`)),
    );
}

export type Column = { name: string; type: string };

export const isTime = ({ type }: Column) => /^(DATE|TIMESTAMP)/.test(type);
export const isNumber = ({ type }: Column) => kindOf(type).isNumber;

/** The columns to begin with: time from left to right, and the first number that is not it. */
export function firstColumns(columns: Column[]): { across: string | null; number: string | null } {
  const across = columns.find(isTime) ?? columns.find((one) => !isNumber(one)) ?? columns[0];
  const number = columns.find((one) => one !== across && isNumber(one)) ?? columns.find(isNumber);
  return { across: across?.name ?? null, number: number?.name ?? null };
}

/** Gives a layer the columns that it does not have yet. What somebody wrote stays, also if it is
 * not there now, unless they chose another table. */
export function fillColumns(layer: Layer, known: Column[], isOther: boolean): Layer {
  const { number } = firstColumns(known);
  // As in SQL, capital letters do not matter.
  const isKnown = (name: string) => known.some((one) => one.name.toLowerCase() === name.toLowerCase());
  const all = Array.from({ length: layer.way === "band" ? 2 : 1 }, (_, i) => layer.columns[i] ?? "");
  return { ...layer, columns: all.map((name) => (name !== "" && (!isOther || isKnown(name)) ? name : number ?? "")) };
}

/** Whether a layer says enough to be drawn. */
export const isWhole = ({ way, columns, from }: Layer) =>
  from !== "" && columns.length === (way === "band" ? 2 : 1) && columns.every((column) => column !== "");

/** Without what nobody finished, so that the file has only what says something. */
export function finished(shows: Shows): Shows {
  const text = (text: string | null) => (text === null || text.trim() === "" ? null : text);
  const draw = shows.draw.filter(isWhole);
  return {
    title: text(shows.title),
    value: text(shows.value),
    note: text(shows.note),
    across: draw.length === 0 ? null : text(shows.across),
    draw: draw.map((layer) => ({ ...layer, name: text(layer.name) })),
    show: draw.length === 0 ? shows.show : null,
    picture: text(shows.picture),
    table: text(shows.table),
    rows: text(shows.table) === null ? null : shows.rows,
    text: text(shows.text),
    // It is about a chart.
    style: draw.length === 0 && shows.show === null ? null : shows.style,
  };
}

export const saysNothing = ({ value, draw, show, picture, table, text }: Shows) =>
  value === null && draw.length === 0 && show === null && picture === null && table === null && text === null;
