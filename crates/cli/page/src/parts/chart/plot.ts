// Where everything of a chart is, in pixels, and what the pointer can find there. Knows nothing of
// the page.

import { hueOf } from "./colours.ts";
import type { Axis, Chart, Mark, Said } from "./figure.ts";
import { gridOf } from "./grid.ts";
import { numberWords, placeWords, rowsOf, ticksIn, ticksOf, tickWords, timeWords, yearOf } from "./words.ts";

export type Spot = { x: number; y: number };
export type Box = Spot & { wide: number; high: number };

export type Shape =
  | { is: "line" | "dots" | "area" | "bars"; path: string; colour: string }
  | { is: "rule"; path: string }
  | { is: "cell"; box: Box; fill: string; ink: string; words: string[] };

export type Label = {
  x: number;
  y: number;
  words: string;
  anchor: "start" | "middle" | "end";
  /** As strong as the words of the page. The others are soft. */
  isClear?: boolean;
};

/** What the box beside the pointer says. */
export type Told = { head: string; rows: { name: string; words: string; colour?: string }[] };

/** Something that the pointer or the arrow keys can choose. */
export type Hit = {
  /** Where the pointer means it. Without one, it is a dot, and the nearest one counts. */
  area: Box | null;
  /** Where the box with the values stands beside it. */
  at: Spot;
  /** What is drawn again to show which one it is. */
  chosen: { is: "place"; spots: (Spot & { colour: string })[] } | { is: "box"; box: Box } | { is: "dot"; colour: string };
  tell: () => Told;
};

export type Plot = {
  width: number;
  height: number;
  /** Where the lines across end. */
  right: number;
  top: number;
  bottom: number;
  /** How high each line across is. */
  lines: number[];
  labels: Label[];
  shapes: Shape[];
  /** Worked out only when somebody comes near. */
  hits: () => Hit[];
  /** What the line below says if the figure does not. */
  newest: () => Said[];
};

/** For the numbers on the right, and the words below. */
const RIGHT = 38;
const BELOW = 22;
const TOP = 10;
/** The same with the name of a line above everything. */
const TOP_NAMED = 24;
/** About as wide as a letter. */
export const LETTER = 6.6;
const WIDEST_BAR = 24;
/** Outside of every chart. */
const FAR = 1e6;
export const NOTHING = "There is nothing to draw yet, because no row has a number.";

/** All of a chart, or why there is none. `hidden` are the series that somebody left out. */
export function plotOf(chart: Chart, width: number, height: number, hidden: ReadonlySet<number> = new Set()): Plot | string {
  const marks = chart.marks.filter((mark) => !("series" in mark) || !hidden.has(mark.series));
  const cells = marks.find((mark) => mark.is === "cells");
  if (cells) return gridOf(chart, cells.cells, width);
  return scaledOf({ ...chart, marks }, width, height);
}

type Layer = Extract<Mark, { points: unknown }>;
type Scale = (value: number) => number;

function scaledOf({ across, up, series, marks }: Chart, width: number, height: number): Plot | string {
  const layers = marks.filter((mark): mark is Layer => "points" in mark);
  const bins = marks.flatMap((mark) => (mark.is === "bins" ? mark.bins : []));
  const rules = marks.filter((mark) => mark.is === "rule");
  const values = [
    ...layers.flatMap(({ points }) => (points as (number | null)[][]).flatMap(([, ...all]) => all)).filter((one) => one !== null),
    ...bins.map(({ value }) => value),
  ];
  if (values.length === 0) return NOTHING;
  // A bar says how much by how long it is, so it begins at nothing.
  if (bins.length > 0 || layers.some(({ is }) => is === "bars")) values.push(0);
  values.push(...rules.flatMap(({ is_upright, at }) => (is_upright ? [] : [at])));
  const ends = up.is === "number" ? up : { from: null, to: null };
  const ticks = ticksOf(ends.from ?? least(values), ends.to ?? most(values));
  const words = tickWords(ticks);
  const right = width - Math.max(RIGHT, ...words.map((word) => word.length * LETTER + 8));
  const top = rules.some(({ is_upright, name }) => is_upright && name !== "") ? TOP_NAMED : TOP;
  const bottom = height - BELOW;
  const yOf = scaleOf(ticks[0]!, ticks.at(-1)!, bottom, top);

  const bars = layers.filter(({ is }) => is === "bars");
  const ats = [...new Set(layers.flatMap(({ points }) => (points as number[][]).map(([at]) => at!)))].sort((a, b) => a - b);
  const { xOf, slot, from, to } = acrossOf(across, ats, right, bars, bins);
  // A whole number is in the middle of its own bar, and not where that begins.
  const middleOf = (at: number) => xOf(at + (across.is === "number" && across.is_whole ? 0.5 : 0));
  const thick = Math.max(1, Math.min(WIDEST_BAR, (slot * 0.62) / Math.max(1, bars.length)));
  const colourOf = (index: number) => hueOf[series[index]!.colour];

  // Behind everything the wide ones, and on top what is thin.
  const order: Mark["is"][] = ["area", "bins", "bars", "line", "dots", "rule"];
  const shapes = order.flatMap((is) => marks.filter((mark) => mark.is === is)).map((mark): Shape => {
    if (mark.is === "rule") return { is: "rule", path: rulePath(mark, middleOf, yOf, right, bottom) };
    if (mark.is === "cells") throw new Error("cells have no scale");
    const colour = colourOf(mark.series);
    if (mark.is === "bins") {
      return { is: "bars", colour, path: mark.bins.map((bin) => block(binBox(bin, xOf, yOf), 1.5)).join("") };
    }
    if (mark.is === "area") return { is: "area", colour, path: areaPath(mark.points, xOf, yOf) };
    if (mark.is === "line") return { is: "line", colour, path: linePath(mark.points, xOf, yOf) };
    const there = mark.points.filter((point): point is [number, number] => point[1] !== null);
    if (mark.is === "dots") return { is: "dots", colour, path: there.map(([at, value]) => `M${spot(xOf(at), yOf(value))}h0`).join("") };
    const own = bars.indexOf(mark);
    const boxes = there.map(([at, value]) => {
      const x = xOf(at) + (own - bars.length / 2) * thick;
      return between(x, bars.length > 1 ? Math.max(1, thick - 1) : thick, yOf(0), yOf(value));
    });
    return { is: "bars", colour, path: boxes.map((box) => block(box, 2)).join("") };
  });

  const areDots = layers.every(({ is }) => is === "dots");
  const placeOf = wordsAt(across, ats);
  const headOf = (words: string) => (across.is === "number" && across.name ? `${across.name} ${words}` : words);
  /** What each series has at each place. */
  const known = layers.map(({ points }) => Map.groupBy(points as [number, ...(number | null)[]][], ([at]) => at));
  const tell = (at: number): Told => ({
    head: headOf(placeOf(at, true)),
    rows: layers.flatMap(({ is, series: index }, i) => {
      const own = known[i]!.get(at);
      if (!own) return [];
      return [{ name: series[index]!.name, colour: colourOf(index), words: manyWords(own.map(([, ...all]) => all), is === "area") }];
    }),
  });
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
    if (areDots) {
      const all = layers.flatMap(({ points, series: index }) =>
        (points as [number, number | null][]).flatMap(([at, value]): Hit[] => (value === null ? [] : [{
          area: null,
          at: { x: xOf(at), y: yOf(value) },
          chosen: { is: "dot", colour: colourOf(index) },
          tell: () => ({ head: headOf(placeOf(at, true)), rows: [{ name: series[index]!.name, words: numberWords(value) }] }),
        }])),
      );
      return all.sort((a, b) => a.at.x - b.at.x);
    }
    return ats.map((at, i): Hit => {
      const x = xOf(at);
      const spots = layers.flatMap(({ is, series: index }, j) => {
        const all = is === "bars" ? [] : (known[j]!.get(at) ?? []).flatMap(([, ...all]) => all);
        return all.flatMap((value) => (value === null ? [] : [{ x, y: yOf(value), colour: colourOf(index) }]));
      });
      const left = i === 0 ? -FAR : (xOf(ats[i - 1]!) + x) / 2;
      const end = i === ats.length - 1 ? FAR : (xOf(ats[i + 1]!) + x) / 2;
      const highest = least([bottom, ...spots.map(({ y }) => y), ...(bars.length > 0 ? [(top + bottom) / 2] : [])]);
      return {
        area: { x: left, y: -FAR, wide: end - left, high: 2 * FAR },
        at: { x, y: highest },
        chosen: { is: "place", spots },
        tell: () => tell(at),
      };
    });
  };

  const labels: Label[] = [
    ...ticks.map((tick, i): Label => ({ x: width, y: yOf(tick) + 4.5, words: words[i]!, anchor: "end" })),
    ...(up.name ? [{ x: width, y: top + 26, words: up.name, anchor: "end" } as Label] : []),
    ...belowOf(across, ats, { from, to, slot, right, y: height - 4 }, middleOf, placeOf),
    ...rules.flatMap((rule) => ruleLabel(rule, across, middleOf, yOf, right)),
  ];
  return {
    width, height, right, top, bottom, shapes, labels, hits,
    lines: ticks.map(yOf),
    newest: () => {
      if (ats.length === 0) return [];
      if (areDots) return [{ name: "", value: counted(layers.reduce((all, { points }) => all + points.length, 0)) }];
      const { rows } = tell(ats.at(-1)!);
      return [{ name: "", value: placeOf(ats.at(-1)!, false) }, ...rows.map(({ name, words }) => ({ name, value: words }))];
    },
  };
}

/** Halves, because the whole way can be more than a number can be. */
function scaleOf(low: number, high: number, from: number, to: number): Scale {
  if (low === high) return () => (from + to) / 2;
  return (value) => from + ((value / 2 - low / 2) / (high / 2 - low / 2)) * (to - from);
}

function acrossOf(axis: Axis, ats: number[], right: number, bars: Layer[], bins: { from: number; to: number }[]) {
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
  const own = [...new Set(bars.flatMap(({ points }) => (points as number[][]).map(([at]) => at! / 2)))].sort((a, b) => a - b);
  let gap = to / 2 - from / 2;
  for (let i = 1; i < own.length; i += 1) gap = Math.min(gap, own[i]! - own[i - 1]!);
  // Room for half of the bars on each side, and for the end of a line.
  const share = gap / (to / 2 - from / 2);
  const side = bars.length > 0 ? Math.min((right * share) / (1 + share) / 2, (WIDEST_BAR * bars.length) / 2) : 3;
  return { slot: (right - 2 * side) * share, from, to, xOf: scaleOf(from, to, side, right - side) };
}

/** What a place from left to right is called. Without the year if `isFull` is not so and all have
 * the same one. */
function wordsAt(axis: Axis, ats: number[]): (at: number, isFull: boolean) => string {
  if (axis.is === "words") return (at) => axis.words[at] ?? "";
  if (axis.is === "number") return placeWords;
  const hasYears = ats.length > 0 && yearOf(ats[0]!) !== yearOf(ats.at(-1)!);
  return (at, isFull) => timeWords(at, axis.is_day, isFull || hasYears);
}

function rangeWords({ from, to }: { from: number; to: number }, axis: Axis): string {
  if (axis.is !== "number" || !axis.is_whole) return `${placeWords(from)} to ${placeWords(to)}`;
  return to - from <= 1 ? placeWords(from) : `${placeWords(from)} to ${placeWords(to - 1)}`;
}

const counted = (points: number) => (points === 1 ? "1 point" : `${numberWords(points)} points`);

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

type Rule = Extract<Mark, { is: "rule" }>;

const rulePath = ({ is_upright, at }: Rule, xOf: Scale, yOf: Scale, right: number, bottom: number) =>
  is_upright ? `M${short(xOf(at))},${TOP + 6}V${short(bottom)}` : `M0,${short(yOf(at))}H${short(right)}`;

function ruleLabel({ is_upright, at, name }: Rule, across: Axis, xOf: Scale, yOf: Scale, right: number): Label[] {
  if (name === "") return [];
  if (!is_upright) return [{ x: right, y: yOf(at) - 5, words: name, anchor: "end", isClear: true }];
  const words = across.is === "number" ? `${name} ${numberWords(at)}` : name;
  const x = xOf(at);
  const isRight = x + 6 + words.length * LETTER < right;
  return [{ x: isRight ? x + 6 : x - 6, y: 20, words, anchor: isRight ? "start" : "end", isClear: true }];
}

/** A little room on both sides, so that one can tell the bars apart. */
function binBox({ from, to, value }: { from: number; to: number; value: number }, xOf: Scale, yOf: Scale): Box {
  const [left, right] = [xOf(from), xOf(to)];
  const room = right - left > 5 ? 1 : 0.25;
  return between(left + room, right - left - 2 * room, yOf(0), yOf(value));
}

const between = (x: number, wide: number, one: number, other: number): Box => ({
  x, wide, y: Math.min(one, other), high: Math.abs(one - other),
});

function linePath(points: [number, number | null][], xOf: Scale, yOf: Scale): string {
  // One alone is a dot, because the ends of the line are round.
  return runsOf(points, ([, value]) => value !== null)
    .map((run) => {
      const [first, ...rest] = run.map(([at, value]) => spot(xOf(at), yOf(value!)));
      return rest.length === 0 ? `M${first}h0` : `M${[first, ...rest].join("L")}`;
    })
    .join("");
}

const areaPath = (points: [number, number | null, number | null][], xOf: Scale, yOf: Scale) =>
  runsOf(points, ([, low, high]) => low !== null && high !== null)
    .map((run) => {
      const lower = run.map(([at, low]) => spot(xOf(at), yOf(low!)));
      const upper = run.toReversed().map(([at, , high]) => spot(xOf(at), yOf(high!)));
      return `M${[...lower, ...upper].join("L")}Z`;
    })
    .join("");

/** The parts of a list without gaps. */
function runsOf<T>(all: T[], isThere: (one: T) => boolean): T[][] {
  const runs: T[][] = [[]];
  for (const one of all) {
    if (isThere(one)) runs.at(-1)!.push(one);
    else if (runs.at(-1)!.length > 0) runs.push([]);
  }
  return runs.filter((run) => run.length > 0);
}

/** A bar with round corners, as far as there is room for them. */
export function block({ x, y, wide, high }: Box, round: number): string {
  const r = Math.max(0, Math.min(round, wide / 2, high / 2));
  const [w, h] = [wide - 2 * r, high - 2 * r].map(short);
  const turn = (dx: number, dy: number) => `a${short(r)},${short(r)} 0 0 1 ${short(dx)},${short(dy)}`;
  return `M${spot(x + r, y)}h${w}${turn(r, r)}v${h}${turn(-r, r)}h${-w!}${turn(-r, -r)}v${-h!}${turn(r, -r)}Z`;
}

export const cut = (words: string, most: number) => (words.length > most ? `${words.slice(0, Math.max(1, most - 1))}…` : words);
export const least = (all: number[]) => all.reduce((a, b) => Math.min(a, b));
export const most = (all: number[]) => all.reduce((a, b) => Math.max(a, b));
const short = (pixels: number) => Number(pixels.toFixed(1));
const spot = (x: number, y: number) => `${short(x)},${short(y)}`;
