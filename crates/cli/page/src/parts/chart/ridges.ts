// Curves below each other, each a little over the one above.

import { belowOf, wordsAt } from "./axes.ts";
import { cssOf } from "./colours.ts";
import type { Chart, MarkOf } from "./figure.ts";
import { numberFormat, type Written } from "./format.ts";
import { cut, linePath, most, scaleOf } from "./paths.ts";
import { LETTER, NOTHING, REACH, type Hit, type Label, type Plot, type Shape } from "./plot.ts";
import { numberWords, rowsOf } from "./words.ts";

/** From one row to the next, and how high the highest curve is. */
const ROW = 17;
const HIGHEST = 30;
const BELOW = 22;
const THICK = 1.5;

export function ridgesOf({ across, up, series, finish = {} }: Chart, { series: index, ridges }: MarkOf<"ridges">, width: number): Plot | string {
  if (up.is !== "words" || across.is !== "number" || ridges.length === 0) return NOTHING;
  const written: Written = finish.format ? numberFormat(finish.format) : numberWords;
  const left = Math.min(width * 0.35, Math.max(32, Math.max(...up.words.map((word) => word.length)) * LETTER + 12));
  const ats = ridges[0]!.points.map(([at]) => at);
  const [from, to] = [ats[0]!, ats.at(-1)!];
  const xOf = scaleOf(from, to, left, width);
  const highest = most(ridges.flatMap(({ points }) => points.map(([, height]) => height))) || 1;
  /** Where each row stands. */
  const baseOf = (at: number) => HIGHEST + 4 + at * ROW;
  const bottom = baseOf(up.words.length - 1);
  const colourOf = (at: number) => cssOf(finish.tints?.get(at) ?? series[index]!.colour);
  const placeOf = wordsAt(across, ats);
  return {
    width, height: bottom + BELOW, right: width, top: 0, bottom, lines: [], reach: REACH.dot,
    shapes: ridges.toSorted((one, other) => one.up - other.up).flatMap(({ up, points }): Shape[] => {
      const colour = colourOf(up);
      const line = linePath(points, xOf, (height) => baseOf(up) - (height / highest) * HIGHEST);
      return [
        { is: "boxes", colour, path: `${line}L${width},${baseOf(up)}L${left},${baseOf(up)}Z` },
        { is: "line", colour, path: line, thick: THICK },
      ];
    }),
    labels: [
      ...up.words.map((words, i): Label => ({ x: 0, y: baseOf(i), words: cut(words, Math.floor((left - 8) / LETTER)), anchor: "start" })),
      ...belowOf(across, ats, { from, to, slot: width - left, right: width - left, y: bottom + BELOW - 4 }, (at) => xOf(at) - left, placeOf)
        .map((label) => ({ ...label, x: label.x + left })),
    ],
    hits: () => ridges.map(({ up: at, said }): Hit => {
      const area = { x: 0, wide: width, y: baseOf(at) - ROW, high: ROW };
      return {
        area,
        at: { x: (left + width) / 2, y: area.y },
        chosen: { is: "box", box: { ...area, x: left, wide: width - left } },
        tell: () => ({ head: up.words[at] ?? "", rows: said.flatMap((one) => rowsOf(one, written)) }),
      };
    }),
    newest: () => {
      const last = ridges.at(-1)!;
      return [{ name: "", value: up.words[last.up] ?? "" }, ...last.said.slice(0, 2)];
    },
  };
}
