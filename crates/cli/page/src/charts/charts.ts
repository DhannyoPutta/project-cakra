// The charts that stand on the canvas beside their steps (`crates/engine/src/views/charts.rs`).
// Each is a small file with one card, as in a view. Knows nothing of the page.

import type { Card, Wire } from "../canvas/cards.ts";
import { SQUARE } from "../canvas/grid.ts";
import type { Step } from "../state.ts";
import { begin, fillSettings, isWholeShow, wordsFor, type PartKind, type Setting } from "../views/making.ts";
import { isNumber, isTime, resultsFor, sourceOf, usedBy, type Card as Shown, type Column, type Show, type Shows, type View, type Wrong } from "../views/views.ts";

/** One thing that somebody did with a chart. `version` is the one that they saw. */
export type Change =
  | { do: "add"; shows: Shows }
  | { do: "set"; chart: string; version: string; shows: Shows }
  | { do: "delete"; chart: string; version: string };

export const WIDTH = 15 * SQUARE;
/** As high as most charts are. So nothing moves when the first one is drawn. */
const USUAL = 10 * SQUARE;

/** What the card of a chart is called among all cards. No step can have a `-` in its name. */
export const idOf = (chart: string): string => `chart-${chart}`;

/** The one card in its file, or why there is none. */
export const cardIn = ({ mistake, cards }: View): Shown | Wrong => mistake ?? cards[0]?.mistake ?? cards[0] ?? { line: null, message: "this file is empty" };

export const isWrong = (card: Shown | Wrong): card is Wrong => "message" in card;

/** What stands on top if the file has no title: what kind of chart it is. */
export function titleOf(chart: View, parts: readonly Pick<PartKind, "name" | "title">[]): string {
  const card = chart.cards[0];
  if (card?.title) return card.title;
  const name = card?.show?.part ?? chart.name;
  return parts.find((part) => part.name === name)?.title ?? (name[0]!.toUpperCase() + name.slice(1)).replaceAll("_", " ");
}

/** The first step whose result the chart draws. */
export function stepOfChart(chart: View, steps: Step[]): string | null {
  const card = cardIn(chart);
  if (isWrong(card)) return null;
  return usedBy(card).map((name) => sourceOf(name, steps)?.step.name).find((name) => name !== undefined) ?? null;
}

/** The charts as cards of the canvas. `heights` is how high the page drew each. */
export const cardsOf = (charts: View[], parts: Parameters<typeof titleOf>[1], heights: ReadonlyMap<string, number>): Card[] =>
  charts.map((chart) => ({
    name: idOf(chart.name), kind: titleOf(chart, parts), grade: null, growth: null, work: null, inputs: [], results: [], knobs: [], look: null,
    foot: { mark: "", tone: null, text: "" }, chart: { width: WIDTH, height: heights.get(idOf(chart.name)) ?? USUAL },
  }));

/** Whole squares, so that charts stand on the grid as steps do. */
export const heightFor = (pixels: number): number => Math.ceil(pixels / SQUARE) * SQUARE;

/** A wire from each result that a chart draws. */
export const wiresOf = (charts: View[], steps: Step[]): Wire[] =>
  charts.flatMap((chart) => {
    const card = cardIn(chart);
    if (isWrong(card)) return [];
    const wires = usedBy(card).flatMap((name): Wire[] => {
      const source = sourceOf(name, steps);
      if (!source) return [];
      const result = source.result ?? source.step.results[0]?.name ?? null;
      return [{ from: source.step.name, result, to: idOf(chart.name), input: null, label: null }];
    });
    // `daily` and `daily.output` can be the same.
    return wires.filter((wire, i) => wires.findIndex(({ from, result }) => from === wire.from && result === wire.result) === i);
  });

/** What can be drawn: a table, or images. */
export type Source = { name: string; is: "table" | "images" };

/** Every result that a chart can show. Also of SQL that runs inside other steps, because it keeps
 * its result as soon as a chart draws it. */
export const drawable = (steps: Step[]): Source[] =>
  (["table", "images"] as const).flatMap((is) => resultsFor(is, steps).map((name) => ({ name, is })));

/** A part for a result, with columns that fit. `lacks` is why it cannot be drawn, and `asks` what
 * somebody has to say first. */
export type Fit = { part: PartKind; show: Show; lacks: string | null; asks: string | null };

/** Those that somebody most likely wants for a quick look. */
const FIRST = ["histogram", "line_chart", "box_plot", "bar_chart", "scatter_plot", "key_facts"];

const isColumn = ({ is_needed, takes }: Setting) => is_needed && (takes.is === "column" || takes.is === "numbers");

/** Two parts need columns that they do not list as needed: either of two, or both if there is more
 * than one row. */
function fillMore(show: Show, columns: Column[], rows: number | null): Show {
  const group = columns.find((one) => !isNumber(one) && !isTime(one));
  const first = group ?? columns.find(isTime) ?? columns[0];
  if (!first) return show;
  const of = columns.find((one) => one !== first && isNumber(one));
  if (show.part === "bar_chart") {
    return { ...show, settings: { ...show.settings, [first === group ? "by" : "across"]: first.name, ...(of && { of: of.name }) } };
  }
  const value = of ?? columns.find((one) => one !== first);
  if (show.part !== "key_facts" || rows === 1 || !value) return show;
  return { ...show, settings: { ...show.settings, name: first.name, of: value.name } };
}

/** All parts for this result: first those that show at once, and last those that cannot. `rows` is
 * how many it has, if somebody knows. */
export function fitting(parts: PartKind[], source: Source, images: string, columns: Column[], rows: number | null = null): Fit[] {
  const fits = parts.map((part): Fit => {
    const own = source.is === "table" ? { table: source.name, images } : { table: "", images: source.name };
    const show = fillMore(fillSettings(begin(part, own, null, undefined), part, columns, false), columns, rows);
    const isEmpty = ({ name }: Setting) => show.settings[name] === "";
    const empty = part.settings.filter(isEmpty);
    // It could only compare the result with itself.
    const other = part.settings.filter(({ takes, is_needed }) => takes.is === "table" && is_needed)[1];
    const lacks = empty.length === 0 ? null : lackOf(part, empty, columns);
    return { part, show, lacks, asks: lacks === null ? (other ?? empty[0] ? wordsFor(other ?? empty[0]!) : null) : null };
  });
  const first = columns.some(isTime) ? ["line_chart", ...FIRST] : FIRST;
  const rank = ({ part, lacks }: Fit) => {
    const at = first.indexOf(part.name);
    return (lacks === null ? 0 : 1000) + (at < 0 ? first.length : at);
  };
  return fits.sort((one, other) => rank(one) - rank(other));
}

function lackOf(part: PartKind, empty: Setting[], columns: Column[]): string | null {
  if (empty.some(({ takes }) => takes.is === "table")) return "Needs a table";
  if (empty.some(({ takes }) => takes.is === "images")) return "Needs images";
  if (!empty.some(isColumn)) return null;
  const all = part.settings.filter(isColumn);
  const numbers = all.filter(({ takes }) => takes.is === "numbers").length;
  const isShort = empty.some(({ takes }) => takes.is === "numbers") || all.length <= columns.length;
  if (!isShort) return `Needs ${all.length} columns`;
  return numbers === 1 ? "Needs a column of numbers" : `Needs ${numbers} columns of numbers`;
}

/** Those with all of these words. The ones with the words in their name come first. */
export function found(fits: Fit[], words: string): Fit[] {
  const all = words.toLowerCase().split(/\s+/).filter(Boolean);
  if (all.length === 0) return fits;
  const has = (...texts: string[]) => all.every((word) => texts.join(" ").toLowerCase().includes(word));
  const isNamed = ({ part: { title, name } }: Fit) => has(title, name);
  const own = fits.filter(({ part }) => has(part.title, part.name, part.group, part.about));
  return [...own.filter(isNamed), ...own.filter((fit) => !isNamed(fit))];
}

/** Whether it can be drawn at once with what is known. */
export const isReady = ({ show, lacks, asks }: Fit): boolean => lacks === null && asks === null && isWholeShow(show);
