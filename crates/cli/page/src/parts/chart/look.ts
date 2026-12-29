// Puts the look that a person or a step wants on a chart (D54). What each setting means stands in
// the engine (`crates/engine/src/parts/look.rs`), which also checks them. This only changes the
// figure, so every part gets a look from the same place.

import type { Amounts, Axis, Cell, Chart, Figure, Finish, Mark, Paint, Point, Said, Series, Sign } from "./figure.ts";
import { styledMarks } from "./marked.ts";
import { styledSheet } from "./sheet.ts";
import { countWords } from "./words.ts";

type Place = number | string;

export type Look = {
  colours?: Record<string, Paint>;
  names?: Record<string, string>;
  order?: string[];
  up?: { from?: number; to?: number; name?: string; ticks?: number[]; scale?: "even" | "log"; format?: string };
  across?: { from?: Place; to?: Place; name?: string; ticks?: Place[]; scale?: "even" | "log"; format?: string };
  lines?: { at?: number; across?: Place; name?: string; colour?: Paint }[];
  areas?: { from?: number; to?: number; across?: Place[]; name?: string; colour?: Paint }[];
  notes?: { across: Place; up: number; text: string }[];
  amounts?: Amounts & { from?: number; to?: number };
  dashes?: string[];
  marks?: Record<string, Sign>;
} & Pick<Finish, "format" | "values" | "legend" | "grid" | "height" | "thick" | "opacity">;

/** The figure with this look. `isShared` is one for several charts, which can have names that are
 * not in this one. */
export function styled(figure: Figure, look: Look, isShared: boolean): Figure {
  if (figure.is === "nothing") return figure;
  if (figure.is === "number") return { ...figure, ...(look.format && { format: look.format }) };
  const missed = new Set<string>();
  if (figure.is === "table") {
    const { sheet, isLess } = styledSheet(figure, look, missed);
    const known = [...figure.heads, ...figure.rows].map(({ name }) => name).filter((name) => name !== "");
    const unknown = isShared || missed.size === 0 ? [] : [`nothing here is called ${listed([...missed], "or")}${fewOf([...new Set(known)])}`];
    return { ...figure, ...sheet, now: isLess ? [] : figure.now, left_out: [...figure.left_out, ...(isLess ? ["only some are shown"] : []), ...unknown] };
  }
  if (figure.is === "text" || figure.is === "images") {
    const { figure: styled, known } = styledMarks(figure, look, missed);
    const unknown = isShared || missed.size === 0 ? [] : [`nothing here is called ${listed([...missed], "or")}${fewOf(known)}`];
    return { ...styled, left_out: [...figure.left_out, ...unknown] };
  }
  const { chart, isLess } = picked(figure, look, missed);
  const done = drawnOn(named({ ...coloured(chart, look, missed), now: figure.now }, look.names ?? {}, missed), look, missed);
  const { height, grid, legend, values, thick, opacity, format } = look;
  const finish = { ...done.chart.finish, height, grid, legend, values, thick, opacity, format };
  const unknown = isShared || missed.size === 0 ? [] : [`nothing here is called ${listed([...missed], "or")}${knownOf(figure)}`];
  return {
    ...figure, ...done.chart, finish,
    // What was found out about all of it is not true for a part.
    now: isLess ? [] : done.chart.now,
    left_out: [...figure.left_out, ...(isLess ? ["only some are shown"] : []), ...done.left_out, ...unknown],
  };
}

const listed = (names: string[], last: "and" | "or") => {
  const all = names.map((name) => `“${name}”`);
  return all.length > 1 ? `${all.slice(0, -1).join(", ")} ${last} ${all.at(-1)}` : all.join("");
};

/** So many names still help whoever wrote another one. */
const FEW = 6;

/** What the groups are called, because that can be different from what stands in the file. */
function knownOf({ across, up, series }: Chart): string {
  const words = [...wordsOf(across), ...wordsOf(up)];
  const all = [...new Set([...words, ...(series.length > 1 || words.length === 0 ? series.map(({ name }) => name) : [])])];
  return fewOf(all);
}

const fewOf = (all: string[]) => (all.length > 0 && all.length <= FEW ? `, only ${listed(all, "and")}` : "");

const wordsOf = (axis: Axis) => (axis.is === "words" ? axis.words : []);

/** Only the series and words that `order` has, in that order. */
function picked(figure: Chart, { order = [], across: ends = {} }: Look, missed: Set<string>): { chart: Chart; isLess: boolean } {
  const ways = [wordsOf(figure.across), wordsOf(figure.up), figure.series.map(({ name }) => name)];
  for (const name of order) if (!ways.some((words) => words.includes(name))) missed.add(name);
  /** The old places in their new order. All of them, if none is meant. */
  const [first, up, series] = ways.map((words) => {
    const places = [...new Set(order)].map((name) => words.indexOf(name)).filter((at) => at >= 0);
    return places.length > 0 ? places : words.map((_, i) => i);
  }) as [number[], number[], number[]];
  const across = figure.across.is === "words" ? between(first, figure.across.words, ends, missed) : first;
  const isSame = ways.every((words, i) => [across, up, series][i]!.length === words.length && [across, up, series][i]!.every((at, j) => at === j));
  if (isSame) return { chart: figure, isLess: false };
  const cut = (axis: Axis, places: number[]): Axis => (axis.is === "words" ? { ...axis, words: places.map((at) => axis.words[at]!) } : axis);
  const marks = figure.marks.flatMap((mark): Mark[] => {
    const own = "series" in mark ? { ...mark, series: series.indexOf(mark.series) } : mark;
    if ("series" in own && own.series < 0) return [];
    if (mark.is === "slices") {
      return [{ ...mark, slices: mark.slices.map((one) => ({ ...one, series: series.indexOf(one.series) })).filter((one) => one.series >= 0).sort((a, b) => a.series - b.series) }];
    }
    const byGroup = mark.is === "links" ? { ...mark, knots: mark.knots.map((one) => ({ ...one, series: series.indexOf(one.series) })).filter((one) => one.series >= 0) }
      : mark.is === "tree" ? { ...mark, nodes: mark.nodes.map((one) => ({ ...one, series: one.series === null || !series.includes(one.series) ? null : series.indexOf(one.series) })) } : own;
    return movedMark(byGroup, figure.across.is === "words" ? across : null, figure.up.is === "words" ? up : null);
  });
  // Bars stand in the order of their marks. What has no series stays behind them.
  const placeOf = (mark: Mark) => ("series" in mark ? mark.series : series.length);
  return {
    chart: {
      ...figure, across: cut(figure.across, across), up: cut(figure.up, up),
      series: series.map((at) => figure.series[at]!), marks: marks.sort((one, other) => placeOf(one) - placeOf(other)),
    },
    isLess: ways.some((words, i) => [across, up, series][i]!.length < words.length),
  };
}

/** The words from one to another, wherever they stand now. */
function between(places: number[], words: string[], { from, to }: NonNullable<Look["across"]>, missed: Set<string>): number[] {
  const placeOf = (word: Place | undefined, other: number) => {
    if (word === undefined) return other;
    const at = places.findIndex((place) => words[place] === String(word));
    if (at < 0) missed.add(String(word));
    return at < 0 ? other : at;
  };
  const own = places.slice(placeOf(from, 0), placeOf(to, places.length - 1) + 1);
  return own.length > 0 ? own : places;
}

/** The same mark where the words of an axis are now. */
export function movedMark(mark: Mark, across: number[] | null, up: number[] | null): Mark[] {
  const to = (places: number[] | null, at: number) => {
    if (places === null) return at;
    // A point can stand a little beside its word.
    const next = places.indexOf(Math.round(at));
    return next < 0 ? next : next + at - Math.round(at);
  };
  const byPlace = <T extends unknown[]>(points: T[]): T[] =>
    points.map((point) => [to(across, point[0] as number), ...point.slice(1)] as T).filter(([at]) => (at as number) > -0.5);
  if (across === null && up === null) return [mark];
  switch (mark.is) {
    case "area": return [{ ...mark, points: inOrder(byPlace(mark.points)) }];
    case "line":
    case "bars":
    case "dots": {
      // What belongs to each point goes with it.
      const kept = mark.points.map(([at], i) => ({ i, at: to(across, at) })).filter(({ at }) => at > -0.5).sort((a, b) => a.at - b.at);
      const pick = <T,>(all: T[] | undefined) => all && kept.map(({ i }) => all[i]!);
      const points = kept.map(({ i, at }): [number, number | null] => [at, mark.points[i]![1]]);
      if (mark.is === "dots") return [{ ...mark, points, homes: pick(mark.homes ?? mark.points)!, ...(mark.names && { names: pick(mark.names)! }), ...(mark.said && { said: pick(mark.said)! }) }];
      const rows = mark.rows && { rows: pick(mark.rows)! };
      return [mark.is === "bars" ? { ...mark, points, ...rows } : { ...mark, points, ...rows, ...(mark.said && { said: pick(mark.said)! }) }];
    }
    case "boxes": return [{ ...mark, boxes: mark.boxes.map((one) => ({ ...one, at: to(across, one.at) })).filter(({ at }) => at >= 0).sort((a, b) => a.at - b.at) }];
    case "lengths":
    case "drops":
    case "stages": return [{ ...mark, lengths: mark.lengths.map((one) => ({ ...one, up: to(up, one.up) })).filter(({ up }) => up >= 0).sort((a, b) => a.up - b.up) }];
    case "moves": return [{ ...mark, moves: mark.moves.map((one) => ({ ...one, up: to(up, one.up) })).filter(({ up }) => up >= 0) }];
    case "estimates": return [{ ...mark, estimates: mark.estimates.map((one) => ({ ...one, up: to(up, one.up) })).filter(({ up }) => up >= 0).sort((a, b) => a.up - b.up) }];
    case "streams": return [{
      ...mark, places: mark.places.map((one) => ({ ...one, up: to(up, one.up) })).filter(({ up }) => up >= 0),
      streams: mark.streams.map((one) => ({ ...one, from: to(up, one.from), to: to(up, one.to) })).filter(({ from, to }) => from >= 0 && to >= 0),
    }];
    case "links": return [{
      ...mark, knots: mark.knots.map((one) => ({ ...one, up: to(up, one.up) })).filter(({ up }) => up >= 0),
      links: mark.links.map((one) => ({ ...one, from: to(up, one.from), to: to(up, one.to) })).filter(({ from, to }) => from >= 0 && to >= 0),
    }];
    case "tiles": return [{ ...mark, tiles: mark.tiles.map((one) => ({ ...one, up: to(up, one.up) })).filter(({ up }) => up >= 0) }];
    case "falls": return [{ ...mark, falls: mark.falls.map((one) => ({ ...one, at: to(across, one.at) })).filter(({ at }) => at >= 0).sort((a, b) => a.at - b.at) }];
    case "bands": return [{ ...mark, bands: across === null ? mark.bands : mark.bands.map((one) => ({ ...one, empty: across.map((at) => one.empty[at]!) })) }];
    case "reaches": return [{ ...mark, reaches: mark.reaches.map((one) => ({ ...one, up: to(up, one.up) })).filter(({ up }) => up >= 0) }];
    case "threads": {
      const pick = <T,>(all: T[]) => (across === null ? all : across.map((at) => all[at]!));
      return [{ ...mark, ends: pick(mark.ends), middles: pick(mark.middles), numbers: pick(mark.numbers), lines: mark.lines.map(pick) }];
    }
    case "bubbles": return [{ ...mark, bubbles: mark.bubbles.map((one) => ({ ...one, at: to(across, one.at) })).filter(({ at }) => at >= 0) }];
    case "spans": return [{ ...mark, spans: mark.spans.map((one) => ({ ...one, up: to(up, one.up) })).filter(({ up }) => up >= 0) }];
    case "ridges": return [{ ...mark, ridges: mark.ridges.map((one) => ({ ...one, up: to(up, one.up) })).filter(({ up }) => up >= 0).sort((a, b) => a.up - b.up) }];
    case "swarms": return [{ ...mark, swarms: mark.swarms.map((one) => ({ ...one, up: to(up, one.up) })).filter(({ up }) => up >= 0).sort((a, b) => a.up - b.up) }];
    case "ranks": return [{
      ...mark,
      ranks: mark.ranks.map((one) => ({ ...one, up: to(up, one.up) })).filter(({ up }) => up >= 0).map((one) => {
        const kept = one.points.map(([at, place], i) => ({ i, point: [to(across, at), place] as [number, number] })).filter(({ point: [at] }) => at >= 0).sort((a, b) => a.point[0] - b.point[0]);
        return { ...one, points: kept.map(({ point }) => point), said: kept.map(({ i }) => one.said[i]!) };
      }),
    }];
    case "cells": return [{ ...mark, cells: mark.cells.map((one) => ({ ...one, across: to(across, one.across), up: to(up, one.up) })).filter(({ across, up }) => across >= 0 && up >= 0) }];
    case "rule": {
      const at = mark.is_upright ? to(across, mark.at) : mark.at;
      return mark.is_upright && at < 0 ? [] : [{ ...mark, at }];
    }
    default: return [mark];
  }
}

const inOrder = <T extends [number, ...unknown[]]>(points: T[]) => points.sort(([one], [other]) => one - other);

/** Colours, dashes and marks, each by the name of a series. A colour can also be for one word. */
function coloured<C extends Chart>(chart: C, { colours = {}, dashes = [], marks = {} }: Look, missed: Set<string>): C {
  const series: Series[] = chart.series.map((one) => ({ ...one }));
  const words = chart.up.is === "words" ? chart.up.words : wordsOf(chart.across);
  const tints = new Map<number, Paint>();
  // Lines through places are named by the words, and the series only say who climbed or fell.
  const isPlain = series.length === 1 || chart.marks.some(({ is }) => is === "ranks");
  const seriesOf = (name: string) => series.find((one) => one.name === name);
  for (const [name, colour] of Object.entries(colours)) {
    const own = seriesOf(name);
    if (own) own.colour = colour;
    // With several series, the colour already says which one it is.
    else if (isPlain && words.includes(name)) tints.set(words.indexOf(name), colour);
    else missed.add(name);
  }
  for (const name of dashes) {
    const own = seriesOf(name);
    if (own) own.is_dashed = true;
    else missed.add(name);
  }
  for (const [name, sign] of Object.entries(marks)) {
    const own = seriesOf(name);
    if (own) own.sign = sign;
    else missed.add(name);
  }
  return { ...chart, series, finish: { ...chart.finish, tints } };
}

function named<C extends Chart & { now: Said[] }>(chart: C, names: Record<string, string>, missed: Set<string>): C {
  if (Object.keys(names).length === 0) return chart;
  const used = new Set<string>();
  const has = (name: string) => Object.hasOwn(names, name);
  /** A word of the data only has another name if somebody gave one to all of it. */
  const wordOf = (name: string): string => {
    if (!has(name)) return name;
    used.add(name);
    return names[name]!;
  };
  // Several groups are named by the data. A range beside them is not one of them.
  const groups = new Set(chart.marks.flatMap((mark) => ("series" in mark && mark.is !== "area" ? [mark.series] : [])));
  const said = new Set([
    ...wordsOf(chart.across), ...wordsOf(chart.up),
    ...(groups.size > 1 ? chart.series.filter((_, i) => groups.has(i)).map(({ name }) => name) : []),
  ]);
  const nameOf = (name: string): string => {
    if (has(name) || said.has(name)) return wordOf(name);
    // What is taken of a column, and a range from one column to another.
    const [, taken, column] = /^(average|median|smallest|largest) (.+)$/s.exec(name) ?? [];
    if (column !== undefined && has(column)) return `${taken} ${nameOf(column)}`;
    const ends = name.split(" to ");
    return ends.length === 2 && ends.every(has) ? ends.map(nameOf).join(" to ") : name;
  };
  const axis = (one: Axis): Axis => ({
    ...one, name: one.name === null ? null : nameOf(one.name), ...(one.is === "words" && { words: one.words.map(wordOf) }),
  });
  const [across, up] = [axis(chart.across), axis(chart.up)];
  const cell = (one: Cell): Cell => ({ ...one, name: cellName(one, [wordsOf(chart.up)[one.up]!, wordsOf(chart.across)[one.across]!], nameOf) });
  const next = {
    ...chart, across, up,
    now: chart.now.map(({ name, value }) => ({ name: nameOf(name), value: typeof value === "string" ? wordOf(value) : value })),
    series: chart.series.map((one) => ({ ...one, name: nameOf(one.name) })),
    marks: chart.marks.map((mark): Mark => {
      const ramp = "ramp" in mark && mark.ramp && { ramp: { ...mark.ramp, name: nameOf(mark.ramp.name) } };
      if (mark.is === "cells") return { ...mark, cells: mark.cells.map(cell), ...ramp };
      if (mark.is === "hexagons") return { ...mark, name: nameOf(mark.name), ...ramp };
      if (mark.is === "days" || mark.is === "hills") return { ...mark, ...ramp };
      if (mark.is === "swarms") return { ...mark, adds: nameOf(mark.adds), value: nameOf(mark.value) };
      if (mark.is === "slices") return { ...mark, name: nameOf(mark.name) };
      return mark.is === "bubbles" ? { ...mark, size: nameOf(mark.size) } : mark;
    }),
  };
  for (const name of Object.keys(names)) if (!used.has(name)) missed.add(name);
  return next;
}

/** A cell is called by its row first and mostly by its column last. */
function cellName({ name }: Cell, [row, column]: [string, string], nameOf: (name: string) => string): string {
  if (!name.startsWith(row)) return name;
  const rest = name.slice(row.length);
  return nameOf(row) + (rest.endsWith(` ${column}`) ? rest.slice(0, -column.length) + nameOf(column) : rest);
}

/** The axes as somebody wants them, and what they draw into the chart. */
function drawnOn<C extends Chart>(chart: C, look: Look, missed: Set<string>): { chart: C; left_out: string[] } {
  const placeOn = (place: Place): number | null => {
    const at = placeOf(chart.across, place);
    if (at === null) missed.add(String(place));
    return at;
  };
  const across = acrossOf(chart.across, look.across, placeOn);
  const up = upOf(chart.up, look.up);
  const drawn: Mark[] = [
    ...(look.areas ?? []).flatMap(({ from, to, across, name = "", colour = "grey" }): Mark[] => {
      const [one, other] = across === undefined ? [from ?? null, to ?? null] : across.map(placeOn);
      if (across !== undefined && (one === null || other === null)) return [];
      return [{ is: "zone", is_upright: across !== undefined, from: one!, to: other!, name, colour }];
    }),
    ...(look.lines ?? []).flatMap(({ at, across, name = "", colour }): Mark[] => {
      const place = across === undefined ? at! : placeOn(across);
      return place === null ? [] : [{ is: "rule", is_upright: across !== undefined, at: place, name, is_own: true, ...(colour && { colour }) }];
    }),
    ...(look.notes ?? []).flatMap(({ across, up, text }): Mark[] => {
      const at = placeOn(across);
      return at === null ? [] : [{ is: "note", at, up, text }];
    }),
  ];
  const { marks, gone } = up.is_log || across.is_log ? aboveZero(chart.marks, across.is_log === true, up.is_log === true) : { marks: chart.marks, gone: [] };
  return {
    chart: { ...chart, across, up, marks: [...marks.map((mark) => ("ramp" in mark ? amounts(mark, look.amounts) : mark)), ...drawn], finish: { ...chart.finish, amounts: look.amounts } },
    // There is no place for them on such a scale.
    left_out: gone.map((words) => `${words} not above 0 left out`),
  };
}

/** The strongest and the weakest colour stand for these amounts now. */
function amounts(mark: Mark & { is: "cells" | "hexagons" | "days" | "hills" }, look: Look["amounts"]): Mark {
  if (!mark.ramp || !look) return mark;
  const { ramp } = mark;
  const next = { ...ramp, from: look.from ?? ramp.from, to: look.to ?? ramp.to };
  if (mark.is !== "cells") return { ...mark, ramp: next };
  return { ...mark, ramp: next, cells: mark.cells.map((cell) => ({ ...cell, amount: ramp.from + cell.strength * (ramp.to - ramp.from) })) };
}

function acrossOf(axis: Axis, own: Look["across"] = {}, placeOn: (place: Place) => number | null): Axis {
  const { from, to, name, ticks, scale, format } = own;
  const more = {
    ...(name !== undefined && { name, is_named: true }), ...(format !== undefined && { format }),
    ...(ticks && { ticks: ticks.map(placeOn).filter((at) => at !== null) }),
  };
  if (axis.is === "words") return { ...axis, ...more };
  return {
    ...axis, ...more, ...(scale === "log" && axis.is === "number" && { is_log: true }),
    ...(from !== undefined && { from: placeOn(from) }), ...(to !== undefined && { to: placeOn(to) }),
  };
}

function upOf(axis: Axis, own: Look["up"] = {}): Axis {
  const { from, to, name, ticks, scale, format } = own;
  if (axis.is !== "number") return axis;
  return {
    ...axis, ...(name !== undefined && { name, is_named: true }), ...(ticks && { ticks }), ...(format !== undefined && { format }),
    ...(scale === "log" && { is_log: true }), ...(from !== undefined && { from }), ...(to !== undefined && { to }),
  };
}

/** The number that the marks have for a place as somebody writes it. */
function placeOf(axis: Axis, place: Place): number | null {
  if (axis.is === "words") {
    const at = axis.words.indexOf(String(place));
    return at < 0 ? null : at;
  }
  if (axis.is === "number") return typeof place === "number" ? place : null;
  if (typeof place === "number") return null;
  const [, day, clock, zone = "Z"] = /^(\d{4}-\d\d(?:-\d\d)?)(?:[T ](\d\d:\d\d(?::\d\d(?:\.\d+)?)?)(Z|[+-]\d\d:\d\d)?)?$/.exec(place.trim()) ?? [];
  // Without a zone, it is taken as it is written, like the times of the project.
  const time = day === undefined ? Number.NaN : Date.parse(clock === undefined ? day : `${day}T${clock}${zone}`);
  return Number.isNaN(time) ? null : time;
}

/** A scale where each step is ten times as large never comes to zero. */
function aboveZero(all: Mark[], isAcross: boolean, isUp: boolean): { marks: Mark[]; gone: string[] } {
  let [gone, ranges] = [0, 0];
  const isFine = (at: number, value: number | null) => {
    const isOut = (isAcross && at <= 0) || (isUp && value !== null && value <= 0);
    if (isOut) gone += 1;
    return !isOut;
  };
  const marks = all.map((mark): Mark => {
    if (mark.is === "dots") {
      const kept = mark.points.map(([at, value]) => isFine(at, value));
      const stay = <T,>(all: T[]) => all.filter((_, i) => kept[i]);
      return { ...mark, points: stay(mark.points), ...(mark.names && { names: stay(mark.names) }), ...(mark.said && { said: stay(mark.said) }), ...(mark.homes && { homes: stay(mark.homes) }) };
    }
    if (mark.is === "bubbles") return { ...mark, bubbles: mark.bubbles.filter(({ at, value }) => isFine(at, value)) };
    if (mark.is === "arrows") return { ...mark, arrows: mark.arrows.filter(({ at, value }) => isFine(at, value)) };
    if (mark.is === "hexagons") return { ...mark, hexagons: mark.hexagons.filter(({ at, value }) => isFine(at, value)) };
    if (mark.is === "bins") {
      // One that begins at 0 or below is drawn from where the scale begins.
      const bins = mark.bins.filter(({ to }) => !isAcross || to > 0);
      ranges += mark.bins.length - bins.length;
      return { ...mark, bins };
    }
    // A value without a height is a gap, and one without a place is nowhere.
    if (mark.is === "area") return { ...mark, points: mark.points.filter(([at]) => (mark.is_guide ? !isAcross || at > 0 : isFine(at, null))) };
    if (mark.is === "line" || mark.is === "bars") {
      const stay = <T,>(all: T[]) => (isAcross ? all.filter((_, i) => mark.points[i]![0] > 0) : all);
      const points = stay(mark.points.map(([at, value]): Point => [at, isFine(at, value) ? value : null]));
      const rows = mark.rows && { rows: stay(mark.rows) };
      return mark.is === "bars" ? { ...mark, points, ...rows } : { ...mark, points, ...rows, ...(mark.said && { said: stay(mark.said) }) };
    }
    return mark;
  });
  return { marks, gone: [...(gone > 0 ? [countWords(gone, "value")] : []), ...(ranges > 0 ? [countWords(ranges, "bar")] : [])] };
}
