// The numbers of a chart as a table, for a file that any other program can open.

import type { Axis, Chart, Figure, Large, Mark, Val } from "../chart/figure.ts";

type Row = Record<string, string | number | null>;

/** CSV, or nothing if there are no numbers. The columns are called like what they are in the chart. */
export function numbersOf(figure: Figure): string | null {
  if (figure.is === "nothing") return null;
  const rows = figure.is === "number" ? ofNumber(figure) : figure.marks.flatMap((mark) => ofMark(mark, figure));
  if (rows.length === 0) return null;
  const names = [...new Set(rows.flatMap(Object.keys))].filter((name) => rows.some((row) => (row[name] ?? "") !== ""));
  return [names, ...rows.map((row) => names.map((name) => row[name] ?? ""))].map((line) => line.map(quoted).join(",")).join("\n") + "\n";
}

const quoted = (one: string | number) => {
  const words = String(one);
  return /[",\n\r]/.test(words) ? `"${words.replaceAll('"', '""')}"` : words;
};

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
      return mark.boxes.map(({ at: place, low, from, middle, to, high }) => ({ ...at(place), ...group(mark.series), low, from, middle, to, high }));
    case "lengths": return mark.lengths.map(({ up: row, value }) => ({ name: placeOn(up, row), ...group(mark.series), value }));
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
