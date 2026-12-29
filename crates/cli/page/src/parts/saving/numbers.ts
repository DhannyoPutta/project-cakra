// The numbers of a chart as a table, for a file that any other program can open.

import type { Axis, Chart, Figure, Images, Large, Mark, MarkedText, Said, Sheet, Val } from "../chart/figure.ts";

type Row = Record<string, string | number | null>;

/** CSV, or nothing if there are no numbers. The columns are called like what they are in the chart. */
export function numbersOf(figure: Figure): string | null {
  if (figure.is === "nothing") return null;
  if (figure.is === "table") return written(ofTable(figure));
  if (figure.is === "text" || figure.is === "images") return ofRows(ofMarks(figure));
  return ofRows(figure.is === "number" ? ofNumber(figure) : figure.marks.flatMap((mark) => ofMark(mark, figure)));
}

function ofRows(rows: Row[]): string | null {
  if (rows.length === 0) return null;
  const names = [...new Set(rows.flatMap(Object.keys))].filter((name) => rows.some((row) => (row[name] ?? "") !== ""));
  return written([names, ...rows.map((row) => names.map((name) => row[name] ?? ""))]);
}

const written = (lines: (string | number)[][]) => lines.map((line) => line.map(quoted).join(",")).join("\n") + "\n";

/** What stands in it. A bar or a small histogram only shows a number that is there too. */
function ofTable({ heads, rows }: Sheet): (string | number)[][] {
  const isSeen = (at: number) => rows.some(({ cells }) => ["value", "empty", "amount"].includes(cells[at]!.is));
  const seen = heads.slice(1).map((_, at) => at).filter(isSeen);
  return [
    [heads[0]!.name || "name", ...seen.map((at) => heads[at + 1]!.name || "value")],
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
  const sayings = (said: Said[]): Row => Object.fromEntries(said.map(({ name, value }) => [name, plain(value)]));
  const kind = (series: number): Row => (figure.kind === "" ? {} : { [figure.kind]: figure.series[series]!.name });
  if ("pieces" in figure) return figure.pieces.flatMap(({ text, mark }) => (mark ? [{ words: text, ...kind(mark.series), ...sayings(mark.said) }] : []));
  return figure.images.flatMap(({ file, name, said, places }): Row[] => {
    const own = { file, name, ...sayings(said) };
    return places.length === 0 ? [own] : places.map(({ series, said, ...edges }) => ({ ...own, ...kind(series), ...edges, ...sayings(said) }));
  });
}

function ofNumber({ value, line, goal, change }: Large): Row[] {
  const rows: Row[] = [{ what: "value", value: plain(value) }];
  if (goal !== null) rows.push({ what: "goal", value: goal });
  if (change) rows.push({ what: "change", value: plain(change.by) });
  const { points = [], across } = line ?? {};
  return across ? [...rows, ...points.map(([at, value]): Row => ({ what: "line", [across.name ?? "at"]: placeOn(across, at), value }))] : rows;
}

function ofMark(mark: Mark, { across, up, series }: Chart): Row[] {
  // One group needs no column that says the same in every row.
  const group = (index: number): Row => (series.length > 1 ? { group: series[index]!.name } : {});
  const [first, second] = [across.name ?? (across.is === "time" ? (across.is_day ? "day" : "time") : "name"), up.name ?? "value"];
  const value = first === second ? "value" : second;
  const at = (place: number): Row => ({ [first]: placeOn(across, place) });
  switch (mark.is) {
    case "line":
    case "bars":
      if (mark.is === "line" && mark.is_guide) return [];
      return mark.points.map(([place, own], i) => ({ ...at(place), ...group(mark.series), [value]: own, rows: mark.rows?.[i] ?? null }));
    case "dots": return mark.points.map(([place, own], i) => ({ name: mark.names?.[i] ?? null, ...at(place), ...group(mark.series), [value]: own }));
    case "area": return mark.points.map(([place, lower, upper]) => ({ ...at(place), ...group(mark.series), lower, upper }));
    case "bins": return mark.bins.map(({ from, to, value }) => ({ from: placeOn(across, from), to: placeOn(across, to), ...group(mark.series), value }));
    case "boxes":
      if (mark.style === "middle") return [];
      // Its four numbers have names of their own.
      if (mark.style === "candle") return mark.boxes.map(({ at: place, said }) => ({ ...at(place), ...Object.fromEntries(said.map(({ name, value }) => [name, plain(value)])) }));
      if (mark.style === "range") return mark.boxes.map(({ at: place, low, middle, high }) => ({ ...at(place), average: middle, low, high }));
      return mark.boxes.map(({ at: place, low, from, middle, to, high }) => ({ ...at(place), ...group(mark.series), low, from, middle, to, high }));
    case "lengths":
    case "drops":
    case "stages": return mark.lengths.map(({ up: row, value }) => ({ name: placeOn(up, row), ...group(mark.series), value }));
    case "cells": return mark.cells.map((cell) => ({ [up.name ?? "row"]: placeOn(up, cell.up), ...at(cell.across), value: cell.words[0] === undefined ? null : plain(cell.words[0]) }));
    case "rule": return mark.name === "" ? [] : [{ line: mark.name, at: placeOn(mark.is_upright ? across : up, mark.at) }];
    case "bubbles": return mark.bubbles.map(({ at: place, value: own, size, name }) => ({ name, ...at(place), ...group(mark.series), [value]: own, [mark.size]: size }));
    case "hexagons": return mark.hexagons.map(({ at: place, value: own, rows }) => ({ ...at(place), [value]: own, rows }));
    case "pairs": return mark.rows.map((row) => Object.fromEntries(mark.columns.map(({ name }, i) => [name, row[i] ?? null])));
    case "reaches": return mark.reaches.map(({ up: row, from, to }) => ({ name: placeOn(up, row), from, to }));
    case "days": return mark.days.map(({ at: day, value }) => ({ day: timeOf(day, true), [mark.ramp.name]: value }));
    case "spans": return mark.spans.map(({ up: row, from, to }) => ({ name: placeOn(up, row), ...group(mark.series), from: placeOn(across, from), to: placeOn(across, to) }));
    case "ridges": return mark.ridges.flatMap(({ up: row, points }) => points.map(([place, height]) => ({ name: placeOn(up, row), ...at(place), height })));
    case "corner": return [{ line: mark.name, at: placeOn(across, mark.at) }];
    case "moves": return mark.moves.map(({ up: row, before, after }) => ({ name: placeOn(up, row), [series[0]?.name ?? "before"]: before, [series[1]?.name ?? "after"]: after }));
    case "estimates": return mark.estimates.map(({ up: row, value: own, from, to }) => ({ name: placeOn(up, row), [first]: own, low: from, high: to }));
    case "streams": return mark.streams.map(({ from, to, value: own }) => ({ from: placeOn(up, from), to: placeOn(up, to), value: own }));
    case "falls": return mark.falls.map(({ at: place, from, to, series: index }) => ({ ...at(place), ...group(index), from, to }));
    case "slices": return mark.slices.map(({ series: index, value }) => ({ name: series[index]!.name, [mark.name]: value }));
    case "tiles": return mark.tiles.map(({ up: row, value }) => ({ name: placeOn(up, row), value }));
    case "bands": return mark.bands.map(({ first, rows, empty }) => ({ first_row: first, rows, ...Object.fromEntries(empty.map((many, i) => [`empty in ${placeOn(across, i)}`, many])) }));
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
