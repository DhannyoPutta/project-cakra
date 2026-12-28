// Lying bars: a name on the left, a bar, and its number behind it.

import { cssOf } from "./colours.ts";
import type { Chart, MarkOf } from "./figure.ts";
import { numberFormat } from "./format.ts";
import { block, cut, scaleOf } from "./paths.ts";
import { LETTER, NOTHING, REACH, type Box, type Label, type Plot } from "./plot.ts";
import { numberWords, rowsOf } from "./words.ts";

/** Above the first one. */
const TOP = 6;
/** From one row to the next. Many get less room. */
const rowOf = (rows: number) => (rows <= 12 ? 27 : 20);

export function lengthsOf({ up, series, finish = {} }: Chart, { series: index, lengths }: MarkOf<"lengths">, width: number): Plot | string {
  if (up.is !== "words" || lengths.length === 0) return NOTHING;
  const written = finish.format ? numberFormat(finish.format) : numberWords;
  const colourOf = (at: number) => cssOf(finish.tints?.get(at) ?? series[index]!.colour);
  const row = rowOf(up.words.length);
  const thick = Math.round(row * 0.67);
  const values = lengths.map(({ value }) => value);
  const longest = Math.max(...up.words.map((word) => word.length)) * LETTER + 14;
  const left = Math.min(width * 0.4, Math.max(48, longest));
  const behind = Math.max(...values.map((value) => written(value).length)) * LETTER + 10;
  const xOf = scaleOf(Math.min(0, ...values), Math.max(0, ...values), left, Math.max(left + 20, width - behind));
  const isFlat = values.every((value) => value === 0);
  const middleOf = (at: number) => TOP + (at + 0.5) * row;
  const boxOf = ({ up, value }: { up: number; value: number }): Box => {
    const [from, to] = isFlat ? [left, left] : [xOf(0), xOf(value)];
    return { x: Math.min(from, to), wide: Math.abs(to - from), y: middleOf(up) - thick / 2, high: thick };
  };
  const labels = lengths.flatMap((one): Label[] => {
    const box = boxOf(one);
    const y = middleOf(one.up) + 4.5;
    return [
      { x: 0, y, words: cut(up.words[one.up] ?? "", Math.floor((left - 8) / LETTER)), anchor: "start" },
      { x: box.x + box.wide + 6, y, words: written(one.value), anchor: "start", isClear: true },
    ];
  });
  const height = TOP + up.words.length * row;
  return {
    width, height, right: width, top: 0, bottom: height, lines: [], labels, reach: REACH.dot,
    shapes: [...Map.groupBy(lengths, ({ up }) => colourOf(up))].map(([colour, own]) => ({ is: "bars", colour, path: own.map((one) => block(boxOf(one), 2)).join("") })),
    hits: () => lengths.map((one) => {
      const box = boxOf(one);
      return {
        area: { x: 0, wide: width, y: TOP + one.up * row, high: row },
        at: { x: box.x + box.wide / 2, y: box.y },
        chosen: { is: "box", box },
        tell: () => ({ head: up.words[one.up] ?? "", rows: one.said.flatMap((said) => rowsOf(said, written)) }),
      };
    }),
    newest: () => [],
  };
}
