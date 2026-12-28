// A chart between two scales: one from left to right, and one with numbers that goes up.

import { hueOf } from "./colours.ts";
import type { Axis, Chart, Mark, MarkOf, Point, Spread } from "./figure.ts";
import { areaPath, between, block, cut, dotsPath, least, linePath, most, scaleOf, short, type Scale } from "./paths.ts";
import { LETTER, NOTHING, REACH, type Box, type Hit, type Label, type Plot, type Shape, type Spot, type Told } from "./plot.ts";
import { countWords, numberWords, placeWords, rowsOf, ticksIn, ticksOf, tickWords, timeWords, valueWords, yearOf } from "./words.ts";

/** For the numbers on the right, and the words below. */
const RIGHT = 38;
const BELOW = 22;
const TOP = 10;
/** The same with the name of a line above everything. */
const TOP_NAMED = 24;
const WIDEST_BAR = 24;
const WIDEST_BOX = 20;
/** Outside of every chart. */
const FAR = 1e6;
/** Of more points, single ones cannot be told apart, and a canvas is quicker. */
const MOST_DOTS = 1000;

type Layer = MarkOf<"line" | "bars" | "dots" | "area">;
/** One bar of a series, and the ends of it as numbers. */
type Bar = { at: number; from: number; to: number };

export function scaledOf(chart: Chart, width: number, height: number): Plot | string {
  const { across, up, series, marks } = chart;
  const layers = marks.filter((mark): mark is Layer => "points" in mark);
  const bins = marks.flatMap((mark) => (mark.is === "bins" ? mark.bins : []));
  const boxes = marks.flatMap((mark) => (mark.is === "boxes" ? mark.boxes : []));
  const rules = marks.filter((mark) => mark.is === "rule");
  const bars = layers.filter((mark) => mark.is === "bars");
  const stand = bars.length > 0 ? (chart.bars ?? "beside") : "beside";
  const standing = standingOf(bars, stand);
  const values = [
    ...layers.flatMap((mark) => (mark.is === "bars" ? [] : (mark.points as (number | null)[][]).flatMap(([, ...all]) => all))).filter((one) => one !== null),
    ...standing.flat().flatMap(({ from, to }) => [from, to]),
    ...bins.map(({ value }) => value),
    ...boxes.flatMap(({ low, high, far }) => [low, high, ...far]),
  ];
  if (values.length === 0) return NOTHING;
  // A bar says how much by how long it is, so it begins at nothing.
  if (bins.length > 0 || bars.length > 0) values.push(0);
  const [lowest, highest] = [least(values), most(values)];
  // So near to nothing that one expects to see it.
  if (boxes.length > 0 && lowest > 0 && lowest < highest / 3) values.push(0);
  values.push(...rules.flatMap(({ is_upright, at }) => (is_upright ? [] : [at])));
  const isShare = stand === "shares";
  const ends = isShare ? { from: 0, to: 100 } : up.is === "number" ? up : { from: null, to: null };
  const ticks = ticksOf(ends.from ?? least(values), ends.to ?? most(values));
  const words = tickWords(ticks).map((word) => (isShare ? `${word}%` : word));
  const right = width - Math.max(RIGHT, ...words.map((word) => word.length * LETTER + 8));
  const top = rules.some(({ is_upright, name }) => is_upright && name !== "") ? TOP_NAMED : TOP;
  const bottom = height - BELOW;
  const yOf = scaleOf(ticks[0]!, ticks.at(-1)!, bottom, top);

  const ats = [...new Set([
    ...layers.flatMap(({ points }) => (points as number[][]).map(([at]) => at!)),
    ...boxes.map(({ at }) => at),
  ])].sort((a, b) => a - b);
  const columns = stand === "beside" ? bars.length : 1;
  const { xOf, slot, from, to } = acrossOf(across, ats, right, bars, columns, bins);
  // A whole number is in the middle of its own bar, and not where that begins.
  const middleOf = (at: number) => xOf(at + (across.is === "number" && across.is_whole ? 0.5 : 0));
  const thick = Math.max(1, Math.min(WIDEST_BAR, (slot * 0.62) / Math.max(1, columns)));
  const colourOf = (index: number) => hueOf[series[index]!.colour];

  const barBox = ({ at, from, to }: Bar, own: number): Box => {
    const box = between(
      xOf(at) + (columns > 1 ? own - columns / 2 : -0.5) * thick,
      columns > 1 ? Math.max(1, thick - 1) : thick,
      yOf(from), yOf(to),
    );
    // A thin line between two that stand on each other.
    return stand !== "beside" && box.high > 2 ? { ...box, high: box.high - 1 } : box;
  };
  const spotsOf = (points: Point[]): Spot[] => points.flatMap(([at, value]) => (value === null ? [] : [{ x: xOf(at), y: yOf(value) }]));
  const isCloud = layers.reduce((all, { is, points }) => all + (is === "dots" ? points.length : 0), 0) > MOST_DOTS;

  // Behind everything the wide ones, and on top what is thin.
  const order: Mark["is"][] = ["area", "bins", "bars", "boxes", "dots", "line", "rule"];
  const shapes = order.flatMap((is) => marks.filter((mark) => mark.is === is)).flatMap((mark): Shape[] => {
    if (mark.is === "rule") return [{ is: mark.is_event ? "event" : "rule", path: rulePath(mark, middleOf, yOf, right, bottom) }];
    if (mark.is === "cells" || mark.is === "lengths") return [];
    const colour = colourOf(mark.series);
    switch (mark.is) {
      case "bins": return [{ is: "bars", colour, path: mark.bins.map((bin) => block(binBox(bin, xOf, yOf), 1.5)).join("") }];
      case "area": return [{ is: "area", colour, path: areaPath(mark.points, xOf, yOf) }];
      case "line": return [{ is: mark.is_dashed ? "dashes" : "line", colour, path: linePath(mark.points, xOf, yOf) }];
      case "dots": return [isCloud ? { is: "cloud", colour, spots: spotsOf(mark.points) } : { is: "dots", colour, path: dotsPath(spotsOf(mark.points)) }];
      case "boxes": return boxShapes(mark.boxes, colour, xOf, yOf, boxWide(slot));
      case "bars": {
        const own = bars.indexOf(mark);
        return [{ is: "bars", colour, path: standing[own]!.map((bar) => block(barBox(bar, own), 2)).join("") }];
      }
    }
  });

  const answers = chart.answers ?? (layers.length > 0 && layers.every(({ is }) => is === "dots") ? "nearest" : "place");
  const placeOf = wordsAt(across, ats);
  const headOf = (words: string) => (across.is === "number" && across.name ? `${across.name} ${words}` : words);
  // What only helps to read the others has nothing to say itself.
  const saying = layers.filter((mark) => !(mark.is === "line" && mark.is_guide));
  /** What each series has at each place, with the number of the point. */
  const known = () => saying.map(({ points }) =>
    Map.groupBy((points as [number, ...(number | null)[]][]).map((point, i) => ({ point, i })), ({ point: [at] }) => at));
  const nearestTo = (x: number) => ats.reduce((best, at) => (Math.abs(xOf(at) - x) < Math.abs(xOf(best) - x) ? at : best), ats[0]!);
  const happened = Map.groupBy(rules.filter(({ is_event, name }) => is_event && name !== ""), ({ at }) => nearestTo(xOf(at)));
  const tell = (at: number, all: ReturnType<typeof known>): Told => {
    const together = bars.reduce((sum, { points }) => sum + (points.find(([place]) => place === at)?.[1] ?? 0), 0);
    const rows = saying.flatMap((mark, i): Told["rows"] => {
      const own = all[i]!.get(at);
      if (!own) return [];
      const { name } = series[mark.series]!;
      const colour = colourOf(mark.series);
      const value = own[0]!.point[1] ?? null;
      if (isShare && mark.is === "bars" && value !== null) {
        return [{ name, colour, words: valueWords({ count: value, all: together, of: "all" }) }];
      }
      const words = manyWords(own.map(({ point: [, ...all] }) => all), mark.is === "area");
      const count = "rows" in mark ? mark.rows?.[own[0]!.i] : undefined;
      if (count === undefined) return [{ name, colour, words }];
      if (saying.length > 1) return [{ name, colour, words: `${words} (${countWords(count, "row")})` }];
      return [{ name, colour, words }, { name: "Rows", words: numberWords(count) }];
    });
    if (stand === "stacked" && bars.length > 1) rows.push({ name: "Together", words: numberWords(together) });
    for (const { name } of happened.get(at) ?? []) rows.push({ name: "Event", words: name });
    return { head: headOf(placeOf(at, true)), rows };
  };

  const hits = (): Hit[] => {
    if (bins.length > 0) {
      return bins.map((bin) => {
        const box = binBox(bin, xOf, yOf);
        return {
          area: { x: xOf(bin.from), y: top, wide: xOf(bin.to) - xOf(bin.from), high: bottom - top },
          at: { x: box.x + box.wide / 2, y: box.y },
          chosen: { is: "box", box },
          tell: () => ({ head: headOf(rangeWords(bin, across)), rows: bin.said.flatMap(rowsOf) }),
        };
      });
    }
    const strip = (i: number): Box => {
      const x = xOf(ats[i]!);
      const left = i === 0 ? -FAR : (xOf(ats[i - 1]!) + x) / 2;
      const end = i === ats.length - 1 ? FAR : (xOf(ats[i + 1]!) + x) / 2;
      return { x: left, y: -FAR, wide: end - left, high: 2 * FAR };
    };
    if (boxes.length > 0) {
      return boxes.map((one): Hit => {
        const wide = boxWide(slot);
        const box = between(xOf(one.at) - wide / 2, wide, yOf(one.from), yOf(one.to));
        return {
          area: strip(ats.indexOf(one.at)),
          at: { x: box.x + wide / 2, y: box.y },
          chosen: { is: "box", box },
          tell: () => ({ head: headOf(placeOf(one.at, true)), rows: one.said.flatMap(rowsOf) }),
        };
      });
    }
    if (answers === "nearest") return singles(saying, { headOf, placeOf, xOf, yOf, across, nameOf: (index) => series[index]!.name, colourOf });
    const all = known();
    return ats.map((at, i): Hit => {
      const x = xOf(at);
      const spots = saying.flatMap(({ is, series: index }, j) => {
        const own = is === "bars" ? [] : (all[j]!.get(at) ?? []).flatMap(({ point: [, ...values] }) => values);
        return own.flatMap((value) => (value === null ? [] : [{ x, y: yOf(value), colour: colourOf(index) }]));
      });
      const highest = least([bottom, ...spots.map(({ y }) => y), ...(bars.length > 0 ? [(top + bottom) / 2] : [])]);
      return { area: strip(i), at: { x, y: highest }, chosen: { is: "place", spots }, tell: () => tell(at, all) };
    });
  };

  const labels: Label[] = [
    ...ticks.map((tick, i): Label => ({ x: width, y: yOf(tick) + 4.5, words: words[i]!, anchor: "end" })),
    ...(up.name ? [{ x: width, y: top + 26, words: up.name, anchor: "end" } as Label] : []),
    ...belowOf(across, ats, { from, to, slot, right, y: height - 4 }, middleOf, placeOf),
    ...ruleLabels(rules, across, middleOf, yOf, right),
  ];
  return {
    width, height, right, top, bottom, shapes, labels, hits,
    reach: saying.some(({ is }) => is === "line") ? REACH.line : REACH.dot,
    lines: ticks.map(yOf),
    newest: () => {
      if (ats.length === 0) return [];
      const last = ats.at(-1)!;
      const box = boxes.at(-1);
      if (box) return [{ name: "", value: placeOf(last, false) }, ...box.said.slice(0, 2)];
      if (answers === "nearest") return [{ name: "", value: countWords(saying.reduce((all, { points }) => all + points.length, 0), "point") }];
      const { rows } = tell(last, known());
      return [{ name: "", value: placeOf(last, false) }, ...rows.map(({ name, words }) => ({ name, value: words }))];
    },
  };
}

/** Where each bar begins and ends, also if they stand on each other. What is below zero goes down. */
function standingOf(bars: MarkOf<"bars">[], stand: NonNullable<Chart["bars"]>): Bar[][] {
  const heights = new Map<string, number>();
  const all = new Map<number, number>();
  for (const { points } of bars) for (const [at, value] of points) all.set(at, (all.get(at) ?? 0) + (value ?? 0));
  return bars.map(({ points }) => points.flatMap(([at, value]) => {
    if (value === null) return [];
    if (stand === "beside") return [{ at, from: 0, to: value }];
    const own = stand === "stacked" ? value : all.get(at) === 0 ? 0 : (value / all.get(at)!) * 100;
    const side = `${at} ${own < 0}`;
    const from = heights.get(side) ?? 0;
    heights.set(side, from + own);
    return [{ at, from, to: from + own }];
  }));
}

type Naming = {
  headOf: (words: string) => string;
  placeOf: (at: number, isFull: boolean) => string;
  nameOf: (series: number) => string;
  colourOf: (series: number) => string;
  xOf: Scale;
  yOf: Scale;
  across: Axis;
};

/** Every point on its own, from left to right. */
function singles(layers: Layer[], { headOf, placeOf, nameOf, colourOf, xOf, yOf, across }: Naming): Hit[] {
  const hits = layers.flatMap((mark): Hit[] => {
    const [name, colour] = [nameOf(mark.series), colourOf(mark.series)];
    const chosen = { is: "dot", colour } as const;
    const said = mark.is === "line" ? mark.said : undefined;
    const names = mark.is === "dots" ? mark.names : undefined;
    return (mark.points as Point[]).flatMap(([at, value], i): Hit[] => {
      if (value === null) return [];
      const tell = (): Told => {
        if (said?.[i]) return { head: name, rows: said[i].flatMap(rowsOf) };
        const own = { name, words: numberWords(value) };
        if (!names?.[i]) return { head: headOf(placeOf(at, true)), rows: [own] };
        return { head: names[i], rows: [{ name: across.name ?? "", words: placeOf(at, true) }, own] };
      };
      return [{ area: null, at: { x: xOf(at), y: yOf(value) }, chosen, tell }];
    });
  });
  return hits.sort((a, b) => a.at.x - b.at.x);
}

const boxWide = (slot: number) => Math.min(WIDEST_BOX, slot * 0.6);

function boxShapes(boxes: Spread[], colour: string, xOf: Scale, yOf: Scale, wide: number): Shape[] {
  const each = (path: (one: Spread, x: number) => string) => boxes.map((one) => path(one, xOf(one.at))).join("");
  const far = boxes.flatMap(({ at, far }) => far.map((value) => ({ x: xOf(at), y: yOf(value) })));
  return [
    {
      is: "whiskers", colour,
      path: each(({ low, from, to, high }, x) =>
        `M${short(x)},${short(yOf(low))}V${short(yOf(from))}M${short(x)},${short(yOf(to))}V${short(yOf(high))}`),
    },
    { is: "boxes", colour, path: each(({ from, to }, x) => block(between(x - wide / 2, wide, yOf(from), yOf(to)), 2)) },
    { is: "middles", colour, path: each(({ middle }, x) => `M${short(x - wide / 2)},${short(yOf(middle))}h${short(wide)}`) },
    ...(far.length > 0 ? [{ is: "far", colour, path: dotsPath(far) } as const] : []),
  ];
}

function acrossOf(axis: Axis, ats: number[], right: number, bars: MarkOf<"bars">[], columns: number, bins: { from: number; to: number }[]) {
  if (axis.is === "words") {
    const slot = right / Math.max(1, axis.words.length);
    return { slot, from: 0, to: axis.words.length - 1, xOf: (at: number) => (at + 0.5) * slot };
  }
  const all = [...ats, ...bins.flatMap(({ from, to }) => [from, to])];
  const ends = axis.is === "number" ? axis : { from: null, to: null };
  const [from, to] = [ends.from ?? least(all), ends.to ?? most(all)];
  if (bins.length > 0) return { slot: right, from, to, xOf: scaleOf(from, to, 0, right) };
  if (from === to) return { slot: right, from, to, xOf: () => right / 2 };
  // Only between bars, because a line next to them can have many more places.
  const own = [...new Set(bars.flatMap(({ points }) => points.map(([at]) => at / 2)))].sort((a, b) => a - b);
  let gap = to / 2 - from / 2;
  for (let i = 1; i < own.length; i += 1) gap = Math.min(gap, own[i]! - own[i - 1]!);
  // Room for half of the bars on each side, and for the end of a line.
  const share = gap / (to / 2 - from / 2);
  const side = bars.length > 0 ? Math.min((right * share) / (1 + share) / 2, (WIDEST_BAR * columns) / 2) : 3;
  return { slot: (right - 2 * side) * share, from, to, xOf: scaleOf(from, to, side, right - side) };
}

/** What a place from left to right is called. Without the year if `isFull` is not so and all have
 * the same one. */
export function wordsAt(axis: Axis, ats: number[]): (at: number, isFull: boolean) => string {
  if (axis.is === "words") return (at) => axis.words[at] ?? "";
  if (axis.is === "number") return placeWords;
  const hasYears = ats.length > 0 && yearOf(ats[0]!) !== yearOf(ats.at(-1)!);
  return (at, isFull) => timeWords(at, axis.is_day, isFull || hasYears);
}

function rangeWords({ from, to }: { from: number; to: number }, axis: Axis): string {
  if (axis.is !== "number" || !axis.is_whole) return `${placeWords(from)} to ${placeWords(to)}`;
  return to - from <= 1 ? placeWords(from) : `${placeWords(from)} to ${placeWords(to - 1)}`;
}

/** What one series has at one place. */
function manyWords(all: (number | null)[][], isRange: boolean): string {
  const words = (one: number | null) => (one === null ? "empty" : numberWords(one));
  if (all.length <= 3) return all.map((one) => one.map(words).join(isRange ? " to " : "")).join(", ");
  const numbers = all.flat().filter((one) => one !== null);
  if (numbers.length === 0) return "empty";
  return `${numberWords(all.length)} values from ${words(least(numbers))} to ${words(most(numbers))}`;
}

type Room = { from: number; to: number; slot: number; right: number; y: number };

/** Round numbers, each of a few words, or only the first and the last. */
function belowOf(axis: Axis, ats: number[], { from, to, slot, right, y }: Room, middleOf: Scale, placeOf: (at: number, isFull: boolean) => string): Label[] {
  const half = (words: string) => (words.length * LETTER) / 2;
  const inside = (x: number, words: string): Label => {
    if (x - half(words) < 0) return { x: 0, y, words, anchor: "start" };
    return x + half(words) > right ? { x: right, y, words, anchor: "end" } : { x, y, words, anchor: "middle" };
  };
  if (axis.is === "number") {
    const longest = Math.max(placeWords(from).length, placeWords(to).length, 3) * LETTER + 16;
    const ticks = ticksIn(from, to, Math.min(axis.is_whole ? 10 : 6, Math.floor(right / longest)), axis.is_whole);
    // A whole number stands below the middle of its own bar.
    const own = axis.is_whole ? ticks.filter((tick) => tick < to) : ticks;
    if (own.length > 1) return own.map((tick) => inside(middleOf(tick), placeWords(tick)));
  }
  if (axis.is === "words" && axis.words.every((word) => word.length * LETTER < slot - 4)) {
    return axis.words.map((words, i) => ({ x: middleOf(i), y, words, anchor: "middle" }));
  }
  const [first, last] = [axis.is === "words" ? 0 : ats[0] ?? from, axis.is === "words" ? to : ats.at(-1) ?? to];
  if (first === last) return [inside(middleOf(first), placeOf(first, false))];
  const fits = Math.floor(right / 2 / LETTER) - 1;
  return [
    { x: 0, y, words: cut(placeOf(first, false), fits), anchor: "start" },
    { x: right, y, words: cut(placeOf(last, false), fits), anchor: "end" },
  ];
}

type Rule = MarkOf<"rule">;

const rulePath = ({ is_upright, at }: Rule, xOf: Scale, yOf: Scale, right: number, bottom: number) =>
  is_upright ? `M${short(xOf(at))},${TOP + 6}V${short(bottom)}` : `M0,${short(yOf(at))}H${short(right)}`;

/** The names beside the lines, as far as they do not cover each other. The pointer says the others. */
function ruleLabels(rules: Rule[], across: Axis, xOf: Scale, yOf: Scale, right: number): Label[] {
  const taken: [number, number][] = [];
  return rules.flatMap(({ is_upright, at, name }): Label[] => {
    if (name === "") return [];
    if (!is_upright) return [{ x: right, y: yOf(at) - 5, words: name, anchor: "end", isClear: true }];
    const words = across.is === "number" ? `${name} ${numberWords(at)}` : name;
    const wide = words.length * LETTER;
    const x = xOf(at);
    const sides = [{ from: x + 6, anchor: "start" }, { from: x - 6 - wide, anchor: "end" }] as const;
    const fits = sides.find(({ from }) => from >= 0 && from + wide <= right && taken.every(([a, b]) => from > b + 6 || from + wide < a - 6));
    if (!fits) return [];
    taken.push([fits.from, fits.from + wide]);
    return [{ x: fits.anchor === "start" ? x + 6 : x - 6, y: 20, words, anchor: fits.anchor, isClear: true }];
  });
}

/** A little room on both sides, so that one can tell the bars apart. */
function binBox({ from, to, value }: { from: number; to: number; value: number }, xOf: Scale, yOf: Scale): Box {
  const [left, right] = [xOf(from), xOf(to)];
  const room = right - left > 5 ? 1 : 0.25;
  return between(left + room, right - left - 2 * room, yOf(0), yOf(value));
}
