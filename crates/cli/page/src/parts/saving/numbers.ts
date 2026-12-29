// The numbers of a chart as a table, for a file that any other program can open.

import type { Axis, Chart, Figure, Images, Large, Mark, MarkedText, Said, Sheet, Val } from "../chart/figure.ts";
import { saysOf } from "../chart/tree.ts";

type Value = string | number | null;
/** One value of a row. `of` tells a column that the project named from one of ours that is called
 * the same. */
type Cell = { of: "" | "across" | "up" | "said" | "place" | number; name: string; value: Value };
type Row = Cell[];

const ours = (cells: Record<string, Value>): Row => Object.entries(cells).map(([name, value]) => ({ of: "", name, value }));
const sayings = (said: Said[], of: Cell["of"] = "said"): Row => said.map(({ name, value }) => ({ of, name, value: plain(value) }));

/** CSV, or nothing if there are no numbers. The columns are called like what they are in the chart. */
export function numbersOf(figure: Figure): string | null {
  if (figure.is === "nothing") return null;
  if (figure.is === "table") return written(ofTable(figure));
  if (figure.is === "text" || figure.is === "images") return ofRows(ofMarks(figure));
  return ofRows(figure.is === "number" ? ofNumber(figure) : figure.marks.flatMap((mark) => ofMark(mark, figure)));
}

function ofRows(rows: Row[]): string | null {
  if (rows.length === 0) return null;
  const columnOf = ({ of, name }: Cell) => `${of} ${name}`;
  const isEmpty = ({ value }: Cell) => (value ?? "") === "";
  const columns = new Map(rows.flat().map((cell) => [columnOf(cell), cell.name]));
  const filled = new Set(rows.flat().filter((cell) => !isEmpty(cell)).map(columnOf));
  const seen = [...columns].filter(([column]) => filled.has(column));
  return written([apart(seen.map(([, name]) => name)), ...rows.map((row) => {
    const own = new Map(row.map((cell) => [columnOf(cell), cell.value]));
    return seen.map(([column]) => own.get(column) ?? "");
  })]);
}

/** The same names, but a second one that is called like one before becomes such as `group 2`. */
function apart(names: string[]): string[] {
  const taken = new Set(names);
  const used = new Set<string>();
  return names.map((name) => {
    let next = name;
    if (used.has(name)) for (let i = 2; taken.has(next); i += 1) next = `${name} ${i}`;
    taken.add(next);
    used.add(next);
    return next;
  });
}

const written = (lines: (string | number)[][]) => lines.map((line) => line.map(quoted).join(",")).join("\n") + "\n";

/** What stands in it. A bar or a small histogram only shows a number that is there too. */
function ofTable({ heads, rows }: Sheet): (string | number)[][] {
  const isSeen = (at: number) => rows.some(({ cells }) => ["value", "empty", "amount"].includes(cells[at]!.is));
  const seen = heads.slice(1).map((_, at) => at).filter(isSeen);
  return [
    apart([heads[0]!.name || "name", ...seen.map((at) => heads[at + 1]!.name || "value")]),
    ...rows.map(({ name, cells }) => [name, ...seen.map((at) => {
      const cell = cells[at]!;
      return cell.is === "value" || cell.is === "amount" ? plain(cell.value) : "";
    })]),
  ];
}

const quoted = (one: string | number) => {
  const words = String(one);
  return /[",\n\r]/.test(words) ? `"${words.replaceAll('"', '""')}"` : words;
};

/** A row for each mark, or for each image that has none. */
function ofMarks(figure: MarkedText | Images): Row[] {
  const kind = (series: number): Row => (figure.kind === "" ? [] : ours({ [figure.kind]: figure.series[series]!.name }));
  if ("pieces" in figure) return figure.pieces.flatMap(({ text, mark }) => (mark ? [[...ours({ words: text }), ...kind(mark.series), ...sayings(mark.said)]] : []));
  return figure.images.flatMap(({ file, name, said, places, lines = [] }): Row[] => {
    const own = [...ours({ file, name }), ...sayings(said)];
    if (lines.length > 0) return lines.map(({ series, said, value, ...ends }) => [...own, ...kind(series), ...ours(ends), ...ours({ length: value, unit: figure.measure?.unit ?? null }), ...sayings(said)]);
    return places.length === 0 ? [own] : places.map(({ series, said, ...edges }) => [...own, ...kind(series), ...ours(edges), ...sayings(said, "place")]);
  });
}

function ofNumber({ value, line, goal, change }: Large): Row[] {
  const rows = [ours({ what: "value", value: plain(value) })];
  if (goal !== null) rows.push(ours({ what: "goal", value: goal }));
  if (change) rows.push(ours({ what: "change", value: plain(change.by) }));
  const { points = [], across } = line ?? {};
  if (!across) return rows;
  return [...rows, ...points.map(([at, value]): Row => [...ours({ what: "line" }), { of: "across", name: across.name ?? "at", value: placeOn(across, at) }, ...ours({ value })])];
}

function ofMark(mark: Mark, { across, up, series }: Chart): Row[] {
  // One group needs no column that says the same in every row.
  const group = (index: number): Row => (series.length > 1 ? ours({ group: series[index]!.name }) : []);
  const [first, second] = [across.name ?? (across.is === "time" ? (across.is_day ? "day" : "time") : "name"), up.name ?? "value"];
  const at = (place: number): Row => [{ of: "across", name: first, value: placeOn(across, place) }];
  const height = (value: Value, name = "value"): Row => [{ of: "up", name, value }];
  const value = (own: Value) => height(own, first === second ? "value" : second);
  switch (mark.is) {
    case "line":
    case "bars":
      if (mark.is === "line" && mark.is_guide) return [];
      return mark.points.map(([place, own], i) => [...at(place), ...group(mark.series), ...value(own), ...ours({ rows: mark.rows?.[i] ?? null })]);
    case "dots":
      if (mark.said) return mark.said.map((said) => sayings(said));
      return mark.points.map(([place, own], i) => [...ours({ name: mark.names?.[i] ?? null }), ...at(place), ...group(mark.series), ...value(own)]);
    case "area": return mark.points.map(([place, lower, upper]) => [...at(place), ...group(mark.series), ...ours({ lower, upper })]);
    case "bins": return mark.bins.map(({ from, to, value }) => [...ours({ from: placeOn(across, from), to: placeOn(across, to) }), ...group(mark.series), ...height(value)]);
    case "boxes":
      if (mark.style === "middle") return [];
      // Its four numbers have names of their own.
      if (mark.style === "candle") return mark.boxes.map(({ at: place, said }) => [...at(place), ...sayings(said)]);
      if (mark.style === "range") return mark.boxes.map(({ at: place, low, middle, high }) => [...at(place), ...ours({ average: middle, low, high })]);
      return mark.boxes.map(({ at: place, low, from, middle, to, high }) => [...at(place), ...group(mark.series), ...ours({ low, from, middle, to, high })]);
    case "lengths":
    case "drops":
    case "stages": return mark.lengths.map(({ up: row, value }) => [...ours({ name: placeOn(up, row) }), ...group(mark.series), ...ours({ value })]);
    case "cells": return mark.cells.map((cell) => [
      { of: "up", name: up.name ?? "row", value: placeOn(up, cell.up) }, ...at(cell.across), ...ours({ value: cell.words[0] === undefined ? null : plain(cell.words[0]) }),
    ]);
    case "rule": return mark.name === "" ? [] : [ours({ line: mark.name, at: placeOn(mark.is_upright ? across : up, mark.at) })];
    case "bubbles": return mark.bubbles.map(({ at: place, value: own, size, name }) => [
      ...ours({ name }), ...at(place), ...group(mark.series), ...value(own), { of: "said", name: mark.size, value: size },
    ]);
    case "hexagons": return mark.hexagons.map(({ at: place, value: own, rows }) => [...at(place), ...value(own), ...ours({ rows })]);
    case "arrows": return mark.arrows.map(({ at: place, said }) => [...at(place), ...sayings(said)]);
    case "threads": return mark.lines.map((values) => [...group(mark.series), ...values.map((value, i) => ({ of: i, name: String(placeOn(across, i)), value }))]);
    case "joins": return mark.joins.map(({ name, at, said }) => [...ours({ name, apart: at }), ...sayings(said.slice(1))]);
    case "links": return mark.links.map(({ from, to, value: own }) => ours({ one: placeOn(up, from), other: placeOn(up, to), value: own }));
    case "tree": return mark.nodes.map((node) => [
      ...ours({ text: node.text, ...(series.length > 0 && { says: saysOf(node, series) }) }), ...(mark.of ? [{ of: "said" as const, name: mark.of, value: node.amount }] : []), ...ours({ ...(node.score !== null && { score: node.score }) }),
    ]);
    case "pairs": return mark.rows.map((row) => mark.columns.map(({ name }, i) => ({ of: i, name, value: row[i] ?? null })));
    case "reaches": return mark.reaches.map(({ up: row, from, to }) => ours({ name: placeOn(up, row), from, to }));
    case "days": return mark.days.map(({ at: day, value }) => [...ours({ day: timeOf(day, true) }), ...height(value, mark.ramp.name)]);
    case "spans": return mark.spans.map(({ up: row, from, to }) => [...ours({ name: placeOn(up, row) }), ...group(mark.series), ...ours({ from: placeOn(across, from), to: placeOn(across, to) })]);
    case "ridges": return mark.ridges.flatMap(({ up: row, points }) => points.map(([place, height]) => [...ours({ name: placeOn(up, row) }), ...at(place), ...ours({ height })]));
    case "ranks": return mark.ranks.flatMap(({ up: row, points, said }) => points.map(([place], i) => [...ours({ name: placeOn(up, row) }), ...at(place), ...sayings(said[i]!)]));
    case "fit": return mark.values.map((value) => [...group(mark.series), ...ours({ value })]);
    case "swarms": return mark.swarms.flatMap(({ up: row, points }) => points.map(({ adds, value }) => [...ours({ name: placeOn(up, row) }), { of: 0, name: mark.adds, value: adds }, { of: 1, name: mark.value, value }]));
    case "field": return mark.quieter.map((quieter, i) => [
      ...at(mark.from + (Math.floor(i / mark.rows) + 0.5) * mark.wide), ...ours({ [mark.unit]: mark.low + ((i % mark.rows) + 0.5) * mark.high, decibels: -quieter }),
    ]);
    case "hills": return mark.values.flatMap((own, i) => (own === null ? [] : [[
      ...at(mark.across[i % mark.across.length]!), { of: "up", name: up.name ?? "up", value: mark.up[Math.floor(i / mark.across.length)]! }, { of: "said", name: mark.ramp.name, value: own },
    ]]));
    case "corner": return [ours({ line: mark.name, at: placeOn(across, mark.at) })];
    case "moves": return mark.moves.map(({ up: row, before, after }) => [
      ...ours({ name: placeOn(up, row) }), { of: 0, name: series[0]?.name ?? "before", value: before }, { of: 1, name: series[1]?.name ?? "after", value: after },
    ]);
    case "estimates": return mark.estimates.map(({ up: row, value: own, from, to }) => [...ours({ name: placeOn(up, row) }), { of: "across", name: first, value: own }, ...ours({ low: from, high: to })]);
    case "streams": return mark.streams.map(({ from, to, value: own }) => ours({ from: placeOn(up, from), to: placeOn(up, to), value: own }));
    case "falls": return mark.falls.map(({ at: place, from, to, series: index }) => [...at(place), ...group(index), ...ours({ from, to })]);
    case "slices": return mark.slices.map(({ series: index, value }) => [...ours({ name: series[index]!.name }), ...height(value, mark.name)]);
    case "tiles": return mark.tiles.map(({ up: row, value }) => ours({ name: placeOn(up, row), value }));
    case "bands": return mark.bands.map(({ first, rows, empty }) => [...ours({ first_row: first, rows }), ...empty.map((many, i) => ({ of: i, name: `empty in ${placeOn(across, i)}`, value: many }))]);
    case "today":
    case "zone":
    case "note": return [];
  }
}

function placeOn(axis: Axis, at: number): string | number {
  if (axis.is === "words") return axis.words[at] ?? "";
  return axis.is === "time" ? timeOf(at, axis.is_day) : at;
}

/** As every other program reads it. */
const timeOf = (time: number, isDay: boolean) => new Date(time).toISOString().slice(0, isDay ? 10 : 19);

function plain(value: Val): string | number {
  if (typeof value !== "object") return value;
  if ("rows" in value) return value.rows;
  if ("count" in value) return value.count;
  if ("percent" in value) return value.percent;
  if ("time" in value) return timeOf(value.time, value.is_day);
  return `${value.from} to ${value.to}`;
}
