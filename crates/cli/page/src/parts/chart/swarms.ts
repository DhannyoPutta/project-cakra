// A row of points for each thing that a model looks at. Those that would lie on each other move up
// and down. Small and orange is a low value, and large and blue a high one.

import { acrossOf } from "./axes.ts";
import { cssOf, paintBetween } from "./colours.ts";
import type { Chart, MarkOf } from "./figure.ts";
import { numberFormat, type Written } from "./format.ts";
import { cutTo, widestOf } from "./letters.ts";
import { least, most, short, spot } from "./paths.ts";
import { NOTHING, REACH, type Hit, type Label, type Plot, type Shape, type Spot } from "./plot.ts";
import { numberWords, ticksIn, tickWords } from "./words.ts";

const TOP = 4;
/** From one row to the next. Many get less room. */
const rowOf = (rows: number) => (rows <= 6 ? 39 : 28);
const BELOW = 24;
/** Half as wide as a point for the lowest value, and as one for the highest. */
const [SMALL, LARGE] = [1.4, 2.8];
/** So near two points can be, where 1 is beside each other. */
const NEAR = 0.88;
const STEP = 0.8;
/** So many colours are enough for the eye. */
const COLOURS = 20;
/** The golden ratio. Going on by it each time takes them in an order without a pattern. */
const GOLDEN = 0.6180339887498949;

type Dot = Spot & { half: number };

export const halfOf = (strength: number | null) => SMALL + (LARGE - SMALL) * (strength ?? 0.5);
export const paintOf = (strength: number | null) => {
  const far = 2 * (strength ?? 0.5) - 1;
  return paintBetween("grey", far < 0 ? "orange" : "blue", Math.abs(far));
};

export function swarmsOf({ across, up, finish = {} }: Chart, { swarms, adds, value: called }: MarkOf<"swarms">, width: number): Plot | string {
  if (up.is !== "words" || swarms.every(({ points }) => points.length === 0)) return NOTHING;
  const own = finish.format ? numberFormat(finish.format) : null;
  const written: Written = own ?? numberWords;
  /** Whether it adds or takes away is what one looks for. */
  const signed = (words: string, value: number) => (value > 0 ? `+${words}` : words);
  const row = rowOf(up.words.length);
  const left = Math.min(width * 0.36, widestOf(up.words) + 12);
  const all = swarms.flatMap(({ points }) => points.map((one) => one.adds));
  const room = width - left;
  const { xOf: inside, from, to } = acrossOf(across, [0, least(all), most(all)], room, [], 1, [], LARGE + 1);
  const xOf = (at: number) => left + inside(at);
  const middleOf = (at: number) => TOP + (at + 0.5) * row;
  const placed = swarms.map(({ up, points }) => {
    const dots = beside(points.map(({ adds, strength }) => ({ x: xOf(adds), half: halfOf(strength) })), row / 2 - 2);
    return { up, points: points.map((one, i) => ({ ...one, x: dots[i]!.x, y: middleOf(up) + dots[i]!.y })).sort((a, b) => a.x - b.x) };
  });
  const bottom = TOP + up.words.length * row;
  const ticks = ticksIn(from, to, Math.max(2, Math.min(6, Math.floor(room / 48))), false);
  const words = own ? ticks.map(own) : tickWords(ticks);
  const upright = (at: number) => `M${short(xOf(at))},${TOP}V${bottom}`;
  const colours = Map.groupBy(placed.flatMap(({ points }) => points), ({ strength }) => Math.round((strength ?? 0.5) * COLOURS));
  return {
    width, height: bottom + BELOW, right: width, top: 0, bottom, lines: [], reach: REACH.dot,
    ...(finish.opacity !== undefined && { opacity: finish.opacity }),
    shapes: [
      ...(finish.grid === false ? [] : [{ is: "line", colour: "var(--colours-gridStrong)", thick: 1, path: ticks.filter((tick) => tick !== 0).map(upright).join("") } as const]),
      { is: "rule", path: upright(0), colour: cssOf("grey") },
      ...[...colours].map(([share, dots]): Shape => ({ is: "far", colour: paintOf(share / COLOURS), thick: 2 * halfOf(share / COLOURS), path: dots.map(({ x, y }) => `M${spot(x, y)}h0`).join("") })),
    ],
    labels: [
      ...up.words.map((name, i): Label => ({ x: 0, y: middleOf(i) + 4.5, words: cutTo(name, left - 8), anchor: "start", isClear: true })),
      ...ticks.map((tick, i): Label => {
        const label = signed(words[i]!, tick);
        const half = widestOf([label]) / 2;
        return { x: Math.min(width - half, Math.max(left, xOf(tick))), y: bottom + 17, words: label, anchor: "middle" };
      }),
    ],
    hits: () => placed.flatMap(({ up: at, points }) => points.map(({ x, y, adds: much, value, strength }): Hit => ({
      area: null,
      at: { x, y },
      chosen: { is: "dot", colour: paintOf(strength) },
      tell: () => ({
        head: up.words[at] ?? "",
        rows: [
          { name: adds, words: signed(written(much), much), colour: paintOf(strength) },
          { name: called, words: value === null ? "none" : numberWords(value) },
        ],
      }),
    }))),
    newest: () => [],
  };
}

/** Finds a place for each, as near to the middle as the others let it. Without chance, so that a
 * point is where it was before. */
function beside(all: { x: number; half: number }[], most: number): Dot[] {
  const order = all.map((_, i) => ({ i, key: (i * GOLDEN) % 1 })).sort((a, b) => a.key - b.key);
  const dots: Dot[] = Array.from(all, ({ x, half }) => ({ x, y: 0, half }));
  /** Those that have a place, by where they are, so that far ones need no look. */
  const columns = new Map<number, Dot[]>();
  const wide = 2 * LARGE;
  for (const { i } of order) {
    const { x, half } = all[i]!;
    const column = Math.floor(x / wide);
    const near = [column - 1, column, column + 1].flatMap((one) => columns.get(one) ?? []);
    let [best, room] = [0, -Infinity];
    for (let step = 0; room < 0; step += 1) {
      const y = Math.ceil(step / 2) * STEP * (step % 2 ? 1 : -1);
      if (Math.abs(y) > most - half) break;
      const own = near.reduce((gap, dot) => Math.min(gap, Math.hypot(x - dot.x, y - dot.y) - NEAR * (half + dot.half)), 0);
      // Without any room, the place where it covers the least of the others.
      if (own > room) [best, room] = [y, own];
    }
    dots[i] = { x, y: best, half };
    columns.set(column, [...(columns.get(column) ?? []), dots[i]]);
  }
  return dots;
}
