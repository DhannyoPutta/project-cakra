// A spectrogram: how loud each pitch is at each time, as many small cells with the colours for amounts.

import { acrossOf, belowOf, upOf, wordsAt } from "./axes.ts";
import { numberAt, type Part } from "./closer.ts";
import { amountOf } from "./colours.ts";
import type { Chart, Field } from "./figure.ts";
import { numberFormat, type Written } from "./format.ts";
import { widestOf } from "./letters.ts";
import { NOTHING, type Hit, type Label, type Plot } from "./plot.ts";
import { numberWords } from "./words.ts";

const TOP = 10;
const BELOW = 22;
/** Thin lines need more room than bars, so it is higher than other charts. */
const HIGHER = 1.28;

export function fieldOf({ across, up, finish = {} }: Chart, field: Field, width: number, height: number): Plot | string {
  const { from: start, wide, columns, low, high, rows, quieter, quietest } = field;
  if (across.is === "words" || columns === 0) return NOTHING;
  height = finish.height ?? Math.round(height * HIGHER);
  const most = up.is === "number" ? up.to ?? low + rows * high : low + rows * high;
  const edges = Array.from({ length: columns + 1 }, (_, i) => start + i * wide);
  // The first and the last row have only half of their room, because no pitch is below 0.
  const heights = Array.from({ length: rows + 1 }, (_, i) => Math.max(0, Math.min(most, low + i * high)));
  const written: Written = finish.format ? numberFormat(finish.format) : numberWords;
  const { ticks, words } = upOf({ ...up, ...(finish.format && { format: finish.format }) }, [0, most], false, false);
  const right = width - widestOf(words) - 10;
  const bottom = height - BELOW;
  const { xOf: inside, from, to, slot } = acrossOf(across, [edges[0]!, edges[columns]!], right, [], 1, [], 0);
  // What is outside of the ends that somebody chose is not there.
  const xOf = (at: number) => Math.max(0, Math.min(right, inside(at)));
  const yOf = (value: number) => bottom - (value / most) * (bottom - TOP);
  const [xs, ys] = [edges.map(xOf), heights.map(yOf)];
  const fillOf = (quiet: number) => amountOf("main", 1 - quiet / quietest).fill;
  const fills = Array.from({ length: quietest + 1 }, (_, quiet) => fillOf(quiet));
  const placeOf = wordsAt(across, [edges[0]!, edges[columns]!]);
  const middleOf = (column: number) => rounded(start + (column + 0.5) * wide, wide);
  const hitOf = (i: number): Hit => {
    const [column, row] = [Math.floor(i / rows), i % rows];
    const [left, end, top, base] = [xs[column]!, xs[column + 1]!, ys[row + 1]!, ys[row]!];
    return {
      area: null,
      on: { size: 1, has: (x, y) => x >= left && x < end && y >= top && y < base },
      at: { x: (left + end) / 2, y: (top + base) / 2 },
      chosen: { is: "dot", colour: fills[quieter[i]!]! },
      tell: () => {
        const time = placeOf(middleOf(column), true);
        const pitch = written(rounded(low + (row + 0.5) * high, high));
        return {
          head: across.is === "number" && across.name ? `${across.name} ${time}` : time,
          rows: [
            { name: "Pitch", words: `${pitch} ${field.unit}` },
            { name: "Quieter by", words: `${quieter[i] === quietest ? "at least " : ""}${quieter[i]} dB` },
          ],
        };
      },
    };
  };
  const partOf = (one: number, other: number): Part | null => {
    const [left, end] = [Math.max(0, Math.min(one, other)), Math.min(right, Math.max(one, other))];
    const picked = xs.slice(1).filter((x, i) => x > left && xs[i]! < end && x > xs[i]!).length;
    const all = xs.slice(1).filter((x, i) => x > xs[i]!).length;
    return picked < 2 || picked === all ? null : { from: numberAt(inside, left, from, to), to: numberAt(inside, end, from, to), up: { from: 0, to: most, ticks } };
  };
  return {
    width, height, right, top: TOP, bottom, lines: [], reach: 0, partOf,
    ...(finish.opacity !== undefined && { opacity: finish.opacity }),
    shapes: [{ is: "field", across: xs, up: ys, fills: quieter.map((quiet) => fills[quiet]!) }],
    labels: [
      ...ticks.map((tick, i): Label => ({ x: width, y: yOf(tick) + 4.5, words: words[i]!, anchor: "end" })),
      ...belowOf(across, [from, to], { from, to, slot, right, y: bottom + BELOW - 4 }, inside, placeOf),
    ],
    hits: () => {
      const all = quieter.map((_, i) => i).filter((i) => xs[Math.floor(i / rows)]! < xs[Math.floor(i / rows) + 1]!);
      // The arrow keys go along the loudest pitch first.
      const loudest = new Set(Array.from({ length: columns }, (_, column) => {
        const own = quieter.slice(column * rows, (column + 1) * rows);
        return column * rows + own.indexOf(Math.min(...own));
      }));
      return [...all.filter((i) => loudest.has(i)), ...all.filter((i) => !loudest.has(i))].map(hitOf);
    },
    newest: () => [],
  };
}

/** Without digits that say nothing where one step is this wide. */
function rounded(value: number, step: number): number {
  const digits = Math.max(0, Math.min(15, 1 - Math.floor(Math.log10(step))));
  return Number(value.toFixed(digits));
}
