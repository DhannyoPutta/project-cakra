// A chart of coloured cells: words on both sides instead of a scale.

import { amountOf, amountOn } from "./colours.ts";
import type { Cell, Chart, MarkOf, Val } from "./figure.ts";
import { numberFormat } from "./format.ts";
import { cutTo, wideOf, widestOf } from "./letters.ts";
import { block } from "./paths.ts";
import { NOTHING, REACH, type Box, type Hit, type Label, type Plot, type Shape } from "./plot.ts";
import { rowsOf, shortPercentWords, valueWords } from "./words.ts";

/** Between two cells. */
const ROOM = 2;
/** From one line of words to the next. */
const LINE = 15;

/** From one row to the next. Few rows get more room, so that their numbers are easy to read. */
const rowOf = (rows: number) => (rows <= 5 ? 42 : rows <= 9 ? 32 : 20);
/** The same where only the colour says how much. */
const plainRowOf = (rows: number) => (rows <= 4 ? 30 : 20);
const STEPS = 60;



export function gridOf({ across, up, series, finish = {} }: Chart, { cells, ramp }: MarkOf<"cells">, width: number): Plot | string {
  if (across.is !== "words" || up.is !== "words" || cells.length === 0) return NOTHING;
  const written = finish.format ? numberFormat(finish.format) : undefined;
  // With a middle, all of them are of one kind, and easy to compare with the same digits.
  const hasMiddle = ramp?.middle !== undefined;
  const short = written ?? (hasMiddle ? (value: number) => (Math.abs(value) === 1 ? String(value) : numberFormat("0.00")(value)) : undefined);
  const inCell = (value: Val) => (typeof value === "object" && "percent" in value ? shortPercentWords(value.percent) : valueWords(value, short));
  /** What a cell says in it. Where only the colour says how much, somebody can want the amount too. */
  const saysOf = (cell: Cell) => (ramp ? cell.said.slice(0, 1).map(({ value }) => value) : cell.words).map(inCell);
  const paintOf = (cell: Cell) => {
    const { tone, strength, amount } = cell;
    if (ramp && (hasMiddle || amount !== undefined)) return amountOn(ramp, finish.amounts, amount ?? ramp.from + strength * (ramp.to - ramp.from));
    if (ramp) return amountOf(tone, strength);
    // The colours of `Right` and `Wrong` are those of the series, if somebody chose others.
    const own = series[tone === "main" ? 0 : 1]?.colour;
    const isOwn = own !== undefined && own !== (tone === "main" ? "blue" : "orange");
    return amountOf(tone, tone === "main" ? 0.15 + 0.5 * strength : 0.1 + 2.2 * strength, isOwn ? own : undefined);
  };
  const isPlain = ramp !== undefined && !finish.values && !hasMiddle;
  const longest = widestOf(up.words) + 12;
  const left = Math.min(width * 0.35, Math.max(32, longest));
  const [wide, high] = [(width - left) / across.words.length, (isPlain ? plainRowOf : (rows: number) => Math.min(rowOf(rows), ramp ? 28 : Infinity))(up.words.length)];
  const top = ramp ? 2 : across.name ? 41 : 20;
  const boxOf = ({ across, up }: Cell): Box => ({ x: left + across * wide, y: top + up * high, wide: wide - Math.min(ROOM, wide / 4), high: high - ROOM });
  const bottom = top + up.words.length * high - ROOM;
  const names = up.words.map((words, i): Label => ({
    x: 0, y: top + (i + 0.5) * high - ROOM / 2 + 4.5, words: cutTo(words, left - 8), anchor: "start", isClear: !ramp || hasMiddle,
  }));
  const [height, shapes, labels] = ramp
    ? [bottom + 20, isPlain ? plainShapes(cells, boxOf, (cell) => paintOf(cell).fill) : cells.map((cell) => cellShape(boxOf(cell), paintOf(cell), saysOf(cell))), below(across.words, left, wide, bottom + 16)]
    : [bottom + 4, cells.map((cell) => cellShape(boxOf(cell), paintOf(cell), saysOf(cell))), [
        ...(across.name ? [{ x: left, y: 12, words: across.name, anchor: "start" } as const] : []),
        ...across.words.map((words, i): Label => ({
          x: left + (i + 0.5) * wide - ROOM / 2, y: top - 9, words: cutTo(words, wide - 4), anchor: "middle", isClear: true,
        })),
      ]];
  return {
    width, height, right: width, top, bottom, lines: [], labels: [...labels, ...names], shapes, reach: REACH.dot,
    hits: () => cells.map((cell): Hit => {
      const box = boxOf(cell);
      return {
        area: box,
        at: { x: box.x + box.wide / 2, y: box.y },
        chosen: { is: "box", box },
        tell: () => ({ head: cell.name, rows: cell.said.flatMap((one) => rowsOf(one, written)) }),
      };
    }),
    newest: () => [],
  };
}

function cellShape(box: Box, { fill, ink }: { fill: string; ink: string }, said: string[]): Shape {
  // The first ones matter most. What does not fit is in the box beside the pointer.
  const lines = said.slice(0, Math.floor((box.high - 2) / LINE));
  const words = lines.filter((words) => wideOf(words) < box.wide - 4);
  return { is: "cell", box, fill, ink, words: words.length === lines.length ? words : words.slice(0, 1) };
}

/** All cells of one colour are one shape, because there can be thousands of them. */
function plainShapes(cells: Cell[], boxOf: (cell: Cell) => Box, colourOf: (cell: Cell) => string): Shape[] {
  // Fewer colours than there are amounts, and more than anybody can tell apart.
  const step = (cell: Cell): Cell => (cell.amount === undefined ? { ...cell, strength: Math.round(cell.strength * STEPS) / STEPS } : cell);
  const colours = Map.groupBy(cells, (cell) => colourOf(step(cell)));
  return [...colours].map(([colour, own]) => ({ is: "bars", colour, path: own.map((cell) => block(boxOf(cell))).join("") }));
}

/** Every one, or every second one, and so on, so that they do not touch each other. */
function below(words: string[], left: number, wide: number, y: number): Label[] {
  const longest = widestOf(words) + 8;
  const every = Math.ceil(Math.min(longest, 90) / wide);
  const right = left + words.length * wide;
  let end = -Infinity;
  return words.flatMap((word, i): Label[] => {
    if (i % every !== 0) return [];
    // The last one can be wider than its cells. It then goes to the left, as far as there is room.
    const room = Math.min(every * wide, right - end) - 4;
    const own = cutTo(word, room);
    const half = wideOf(own) / 2;
    if (2 * half > room) return [];
    const x = Math.min(right - half, left + (i + 0.5) * wide - 1);
    end = x + half;
    return [{ x, y, words: own, anchor: "middle" }];
  });
}
