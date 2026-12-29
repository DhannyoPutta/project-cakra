// Two dots in each row with a line between them, such as before and after.

import { cssOf } from "./colours.ts";
import type { Chart, MarkOf } from "./figure.ts";
import { numberFormat } from "./format.ts";
import { DOT, roomFor, rowOf, THIN } from "./lengths.ts";
import { cutTo, wideOf } from "./letters.ts";
import { least, most, scaleOf, short, spot } from "./paths.ts";
import { NOTHING, REACH, type Label, type Plot, type Spot } from "./plot.ts";
import { round } from "./signs.ts";
import { numberWords, rowsOf, ticksIn, tickWords } from "./words.ts";

const TOP = 2;
/** For the numbers below. */
const BELOW = 22;
const THICK = 2.5;

export function movesOf({ up, series, finish = {} }: Chart, { moves }: MarkOf<"moves">, width: number): Plot | string {
  if (up.is !== "words" || moves.length === 0) return NOTHING;
  const written = finish.format ? numberFormat(finish.format) : numberWords;
  const row = rowOf(up.words.length);
  const left = roomFor(up.words, width);
  const values = moves.flatMap(({ before, after }) => [before, after]);
  const [low, high] = [least(values), most(values)];
  // The dots say where and not how long, so the scale need not begin at nothing.
  const xOf = scaleOf(low, high, left + DOT, width - DOT - 2);
  const bottom = TOP + up.words.length * row;
  const middleOf = (at: number) => TOP + (at + 0.5) * row;
  const spotsOf = (one: (typeof moves)[number]): [Spot, Spot] => [
    { x: xOf(one.before), y: middleOf(one.up) }, { x: xOf(one.after), y: middleOf(one.up) },
  ];
  const lines = (isLess: boolean) => moves.filter(({ before, after }) => after < before === isLess && after !== before)
    .map((one) => spotsOf(one)).map(([from, to]) => `M${spot(from.x, from.y)}H${short(to.x)}`).join("");
  const dots = (side: 0 | 1) => moves.map((one) => round(DOT)(spotsOf(one)[side])).join("");
  const ticks = low === high ? [low] : ticksIn(low, high, 4, false);
  const own = finish.format ? ticks.map(written) : tickWords(ticks);
  const labels = ticks.map((tick, i): Label => {
    const half = wideOf(own[i]!) / 2;
    return { x: Math.min(width - half, Math.max(left + half, xOf(tick))), y: bottom + 16, words: own[i]!, anchor: "middle" };
  });
  return {
    width, height: bottom + BELOW, right: width, top: 0, bottom, lines: [], reach: REACH.dot, newest: () => [],
    labels: [
      ...up.words.map((word, i): Label => ({ x: 0, y: middleOf(i) + 4.5, words: cutTo(word, left - 8), anchor: "start" })),
      ...labels,
    ],
    shapes: [
      { is: "line", colour: THIN, thick: THICK, path: lines(false) },
      { is: "line", colour: cssOf("orange"), thick: THICK, path: lines(true) },
      { is: "bars", colour: cssOf(series[0]?.colour ?? "grey"), path: dots(0) },
      { is: "bars", colour: cssOf(series[1]?.colour ?? "blue"), path: dots(1) },
    ],
    hits: () => moves.map((one) => ({
      area: { x: 0, wide: width, y: TOP + one.up * row, high: row },
      at: spotsOf(one)[1],
      chosen: { is: "path", path: spotsOf(one).map(round(DOT)).join("") },
      tell: () => ({ head: up.words[one.up] ?? "", rows: one.said.flatMap((said) => rowsOf(said, written)) }),
    })),
  };
}
