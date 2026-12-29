// A funnel: how many are left after each step, with its share of the step before.

import { amountOf, cssOf } from "./colours.ts";
import type { Chart, Length, MarkOf } from "./figure.ts";
import { numberFormat } from "./format.ts";
import { APART, cutTo, wideOf } from "./letters.ts";
import { block, most } from "./paths.ts";
import { NOTHING, REACH, type Box, type Label, type Plot, type Shape } from "./plot.ts";
import { numberWords, rowsOf, shortPercentWords } from "./words.ts";

/** For the shares on the right. */
const RIGHT = 38;
/** From the first letter of a name to that of the next one, and how high the bar below it is. */
const rowOf = (rows: number) => (rows <= 6 ? { row: 40, thick: 16 } : { row: 32, thick: 9 });

export function stagesOf({ up, series, finish = {} }: Chart, { series: index, lengths }: MarkOf<"stages">, width: number): Plot | string {
  if (up.is !== "words" || lengths.length === 0) return NOTHING;
  const written = finish.format ? numberFormat(finish.format) : numberWords;
  const own = series[index]?.colour ?? "blue";
  const { row, thick } = rowOf(lengths.length);
  const largest = most(lengths.map(({ value }) => value)) || 1;
  const boxOf = ({ up, value }: Length): Box => ({ x: 0, y: up * row + 20, wide: (value / largest) * (width - RIGHT), high: thick });
  // A little calmer each time.
  const colourOf = ({ up }: Length) => {
    const tint = finish.tints?.get(up);
    return tint ? cssOf(tint) : amountOf("main", Math.max(0.3, 0.6 - 0.1 * up), own === "blue" ? undefined : own).fill;
  };
  const labels = lengths.flatMap((one): Label[] => {
    const [y, value] = [one.up * row, written(one.value)];
    const share = one.said[0]?.value;
    const words = typeof share === "object" && "count" in share ? (share.all === 0 ? "none" : shortPercentWords((share.count / share.all) * 100)) : null;
    return [
      { x: 0, y: y + 14, words: cutTo(up.words[one.up] ?? "", width - wideOf(value) - APART), anchor: "start", isClear: true },
      { x: width, y: y + 14, words: value, anchor: "end", isClear: true },
      ...(words === null ? [] : [{ x: width, y: y + 20 + thick / 2 + 4.5, words, anchor: "end" } as const]),
    ];
  });
  const height = up.words.length * row;
  return {
    width, height, right: width, top: 0, bottom: height, lines: [], labels, reach: REACH.dot, newest: () => [],
    shapes: lengths.map((one): Shape => ({ is: "bars", colour: colourOf(one), path: block(boxOf(one)) })),
    hits: () => lengths.map((one) => {
      const box = boxOf(one);
      return {
        area: { x: 0, wide: width, y: one.up * row, high: row },
        at: { x: box.x + box.wide / 2, y: box.y },
        chosen: { is: "box", box },
        tell: () => ({ head: up.words[one.up] ?? "", rows: one.said.flatMap((said) => rowsOf(said, written)) }),
      };
    }),
  };
}
