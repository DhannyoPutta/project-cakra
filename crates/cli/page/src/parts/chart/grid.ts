// A chart of coloured cells: words on both sides instead of a scale.

import { amountOf } from "./colours.ts";
import type { Cell, Chart, MarkOf, Val } from "./figure.ts";
import { block, cut } from "./paths.ts";
import { LETTER, NOTHING, REACH, type Box, type Hit, type Label, type Plot, type Shape } from "./plot.ts";
import { rowsOf, shortPercentWords, valueWords } from "./words.ts";

/** Between two cells. */
const ROOM = 2;
/** From one line of words to the next. */
const LINE = 15;

/** From one row to the next. Few rows get more room, so that their numbers are easy to read. */
const rowOf = (rows: number) => (rows <= 5 ? 42 : rows <= 9 ? 32 : 20);
/** The same where only the colour says how much. */
const plainRowOf = (rows: number) => (rows <= 4 ? 30 : 20);
/** So many different colours, which are more than anybody can tell apart. */
const STEPS = 60;

const inCell = (value: Val) => (typeof value === "object" && "percent" in value ? shortPercentWords(value.percent) : valueWords(value));

const cutTo = (words: string, room: number) => cut(words, Math.max(1, Math.floor(room / LETTER)));

export function gridOf({ across, up }: Chart, { cells, ramp }: MarkOf<"cells">, width: number): Plot | string {
  if (across.is !== "words" || up.is !== "words" || cells.length === 0) return NOTHING;
  const longest = Math.max(...up.words.map((word) => word.length)) * LETTER + 12;
  const left = Math.min(width * 0.35, Math.max(32, longest));
  const [wide, high] = [(width - left) / across.words.length, (ramp ? plainRowOf : rowOf)(up.words.length)];
  const top = ramp ? 2 : across.name ? 41 : 20;
  const boxOf = ({ across, up }: Cell): Box => ({ x: left + across * wide, y: top + up * high, wide: wide - Math.min(ROOM, wide / 4), high: high - ROOM });
  const bottom = top + up.words.length * high - ROOM;
  const names = up.words.map((words, i): Label => ({
    x: 0, y: top + (i + 0.5) * high - ROOM / 2 + 4.5, words: cutTo(words, left - 8), anchor: "start", isClear: !ramp,
  }));
  const [height, shapes, labels] = ramp
    ? [bottom + 20, plainShapes(cells, boxOf), below(across.words, left, wide, bottom + 16)]
    : [bottom + 4, cells.map((cell) => cellShape(cell, boxOf(cell))), [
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
        tell: () => ({ head: cell.name, rows: cell.said.flatMap(rowsOf) }),
      };
    }),
    newest: () => [],
  };
}

function cellShape(cell: Cell, box: Box): Shape {
  const { fill, ink } = amountOf(cell.tone, cell.tone === "main" ? 0.15 + 0.5 * cell.strength : 0.1 + 2.2 * cell.strength);
  // The first ones matter most. What does not fit is in the box beside the pointer.
  const lines = cell.words.map(inCell).slice(0, Math.floor((box.high - 4) / LINE));
  const words = lines.filter((words) => words.length * LETTER < box.wide - 4);
  return { is: "cell", box, fill, ink, words: words.length === lines.length ? words : words.slice(0, 1) };
}

/** All cells of one colour are one shape, because there can be thousands of them. */
function plainShapes(cells: Cell[], boxOf: (cell: Cell) => Box): Shape[] {
  const colours = Map.groupBy(cells, ({ tone, strength }) => amountOf(tone, Math.round(strength * STEPS) / STEPS).fill);
  return [...colours].map(([colour, own]) => ({ is: "bars", colour, path: own.map((cell) => block(boxOf(cell), 2)).join("") }));
}

/** Every one, or every second one, and so on, so that they do not touch each other. */
function below(words: string[], left: number, wide: number, y: number): Label[] {
  const longest = Math.max(...words.map((word) => word.length)) * LETTER + 8;
  const every = Math.ceil(Math.min(longest, 90) / wide);
  return words.flatMap((word, i): Label[] =>
    i % every === 0 ? [{ x: left + (i + 0.5) * wide - 1, y, words: cutTo(word, every * wide - 4), anchor: "middle" }] : []);
}
