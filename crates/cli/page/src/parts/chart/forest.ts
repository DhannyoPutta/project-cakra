// Estimates below each other, each on the range where the true one could be, and what all say
// together as a diamond.

import { placed } from "./axes.ts";
import { cssOf } from "./colours.ts";
import type { Chart, Estimate, MarkOf } from "./figure.ts";
import { numberFormat } from "./format.ts";
import { roomFor } from "./lengths.ts";
import { block, cut, least, most, short, spot } from "./paths.ts";
import { LETTER, NOTHING, REACH, type Label, type Plot, type Shape } from "./plot.ts";
import { numberWords, rowsOf, ticksIn, tickWords } from "./words.ts";

const TOP = 4;
const ROW = 22;
/** Above the overall result, if it is the last one. */
const APART = 4;
/** For the numbers below. */
const BELOW = 22;
/** Half as wide as the square on a range, and half as high as the diamond. */
const HALF = { square: 4, diamond: 6 };
const CLEAR = "var(--colours-text)";
const SAME = "the same";

export function forestOf({ up, series, finish = {} }: Chart, { series: index, estimates, is_ratio }: MarkOf<"estimates">, width: number): Plot | string {
  if (up.is !== "words" || estimates.length === 0) return NOTHING;
  const written = finish.format ? numberFormat(finish.format) : numberWords;
  /** Where nothing differs. */
  const same = is_ratio ? 1 : 0;
  const wordsOf = ({ value }: Estimate) => `${!is_ratio && value > 0 ? "+" : ""}${written(value)}`;
  const left = roomFor(up.words, width);
  const behind = most(estimates.map((one) => wordsOf(one).length)) * LETTER + 12;
  const right = Math.max(left + 20, width - behind);
  const [low, high] = [least([same, ...estimates.map(({ from }) => from)]), most([same, ...estimates.map(({ to }) => to)])];
  const xOf = low === high ? () => (left + right) / 2 : placed(is_ratio, low, high, left + HALF.square, right - HALF.square);
  // Somebody can have put the overall one elsewhere.
  const apart = (one: Estimate) => (one.is_overall && one.up === up.words.length - 1 ? APART : 0);
  const height = TOP + up.words.length * ROW + most(estimates.map(apart));
  const middleOf = (one: Estimate) => TOP + (one.up + 0.5) * ROW + apart(one);
  const singles = estimates.filter(({ is_overall }) => !is_overall);
  const colourOf = (one: Estimate) => cssOf(finish.tints?.get(one.up) ?? series[index]?.colour ?? "blue");
  const diamond = (one: Estimate) => {
    const y = middleOf(one);
    // Also if its range has no width.
    const [from, to] = [Math.min(xOf(one.from), xOf(one.value) - 1), Math.max(xOf(one.to), xOf(one.value) + 1)];
    return `M${spot(from, y)}L${spot(xOf(one.value), y - HALF.diamond)}L${spot(to, y)}L${spot(xOf(one.value), y + HALF.diamond)}Z`;
  };
  const square = (one: Estimate) => block({ x: xOf(one.value) - HALF.square, y: middleOf(one) - HALF.square, wide: 2 * HALF.square, high: 2 * HALF.square });

  const ticks = is_ratio ? timesIn(low, high) : ticksIn(low, high, 4, false);
  const numbers = finish.format ? ticks.map(written) : is_ratio ? ticks.map(numberWords) : ticks.length > 0 ? tickWords(ticks) : [];
  // The words for no difference come first, and a number that has no room beside them is left out.
  const below = [{ at: same, words: SAME }, ...ticks.map((at, i) => ({ at, words: numbers[i]! })).filter(({ at }) => at !== same)]
    .reduce<(Label & { half: number })[]>((all, { at, words }) => {
      const half = (words.length * LETTER) / 2;
      const x = Math.min(width - half, Math.max(half, xOf(at)));
      const fits = all.every((one) => Math.abs(one.x - x) >= one.half + half + 6);
      return fits ? [...all, { x, y: height + 18, words, anchor: "middle", half }] : all;
    }, []);
  return {
    width, height: height + BELOW, right: width, top: 0, bottom: height, lines: [], reach: REACH.dot, newest: () => [],
    labels: [
      ...estimates.flatMap((one): Label[] => {
        // A strong one, like the title of the card.
        const ink = one.is_overall ? { ink: CLEAR } : {};
        const y = middleOf(one) + 4.5;
        return [
          { x: 0, y, words: cut(up.words[one.up] ?? "", Math.floor((left - 8) / LETTER)), anchor: "start", ...ink },
          { x: width, y, words: wordsOf(one), anchor: "end", isClear: true, ...ink },
        ];
      }),
      ...below.map(({ half: _, ...label }) => label),
    ],
    shapes: [
      { is: "rule", colour: "var(--colours-seriesGrey)", path: `M${short(xOf(same))},0V${short(height)}` },
      ...[...Map.groupBy(singles, colourOf)].flatMap(([colour, own]): Shape[] => [
        { is: "whiskers", colour, path: own.map((one) => `M${spot(xOf(one.from), middleOf(one))}H${short(xOf(one.to))}`).join("") },
        { is: "bars", colour, path: own.map(square).join("") },
      ]),
      ...estimates.filter(({ is_overall }) => is_overall).map((one): Shape => {
        const tint = finish.tints?.get(one.up);
        return { is: "bars", colour: tint ? cssOf(tint) : CLEAR, path: diamond(one) };
      }),
    ],
    hits: () => estimates.map((one) => ({
      area: { x: 0, wide: width, y: middleOf(one) - ROW / 2, high: ROW },
      at: { x: xOf(one.value), y: middleOf(one) - HALF.square },
      chosen: { is: "path", path: one.is_overall ? diamond(one) : square(one) },
      tell: () => ({ head: up.words[one.up] ?? "", rows: one.said.flatMap((said) => rowsOf(said, written)) }),
    })),
  };
}

/** Round numbers on a scale where twice as much is as far from 1 as half of it. Of many, only every
 * tenfold. */
function timesIn(low: number, high: number): number[] {
  const powers = Array.from({ length: Math.ceil(Math.log10(high)) - Math.floor(Math.log10(low)) + 1 }, (_, i) => i + Math.floor(Math.log10(low)));
  const all = powers.flatMap((power) => [1, 2, 5].map((one) => Number((one * 10 ** power).toPrecision(14)))).filter((one) => one >= low && one <= high);
  if (all.length <= 5) return all;
  const tens = all.filter((one) => Number.isInteger(Number(Math.log10(one).toFixed(9))));
  const every = Math.ceil(tens.length / 5);
  return tens.filter((one) => Math.round(Math.log10(one)) % every === 0);
}
