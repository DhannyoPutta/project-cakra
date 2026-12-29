// A waterfall: each bar begins where the one before it ended.

import { acrossOf, belowOf, upOf } from "./axes.ts";
import { cssOf } from "./colours.ts";
import type { Chart, Fall, MarkOf } from "./figure.ts";
import { numberFormat } from "./format.ts";
import { between, block, cut, most, scaleOf, short, spot } from "./paths.ts";
import { LETTER, NOTHING, REACH, type Box, type Label, type Plot, type Shape } from "./plot.ts";
import { THIN } from "./lengths.ts";
import { numberWords, rowsOf } from "./words.ts";

/** Above the bars, for the number of the highest one. */
const TOP = 20;
const LINE = 14;
const WIDEST = 40;
/** With fewer letters, nobody knows which name was cut. */
const SHORTEST = 6;

export function fallsOf(chart: Chart, { falls }: MarkOf<"falls">, width: number, height: number): Plot | string {
  const { across, series, finish = {} } = chart;
  if (across.is !== "words" || falls.length === 0) return NOTHING;
  const written = finish.format ? numberFormat(finish.format) : numberWords;
  const { ticks, words, from, to } = upOf(chart.up, [0, ...falls.flatMap(({ from, to }) => [from, to])], false, true);
  const right = width - Math.max(38, ...words.map((word) => word.length * LETTER + 8));
  const { xOf, slot } = acrossOf(across, [], right, [], 1, []);

  const longest = most(across.words.map((word) => word.length)) * LETTER;
  const room = Math.floor((2 * slot - 4) / LETTER);
  // Side by side, or else every second one a line lower.
  const isOneLine = longest <= slot - 4;
  const isTwoLines = !isOneLine && room >= SHORTEST;
  const bottom = height - 22;
  const names: Label[] = isOneLine || isTwoLines
    ? across.words.map((word, i) => {
        const own = cut(word, isOneLine ? word.length : room);
        const half = (own.length * LETTER) / 2;
        const x = Math.min(width - half, Math.max(half, xOf(i)));
        return { x, y: bottom + 18 + (isTwoLines && i % 2 === 1 ? LINE : 0), words: own, anchor: "middle" };
      })
    : belowOf(across, [], { from: 0, to: across.words.length - 1, slot, right, y: bottom + 18 }, xOf, (at) => across.words[at] ?? "");

  const yOf = scaleOf(from, to, bottom, TOP);
  const thick = Math.max(1, Math.min(WIDEST, slot * 0.7));
  const boxOf = (one: Fall): Box => {
    const box = between(xOf(one.at) - thick / 2, thick, yOf(one.from), yOf(one.to));
    // Also what changes nothing has its place.
    return { ...box, high: Math.max(1, box.high) };
  };
  const colourOf = ({ series: index }: Fall) => cssOf(series[index]?.colour ?? "blue");
  const isWhole = ({ series: index }: Fall) => index === 2;
  const links = falls.slice(0, -1).map((one, i) => {
    const [end, next] = [xOf(one.at) + thick / 2, xOf(falls[i + 1]!.at) - thick / 2];
    return `M${spot(end, yOf(one.to))}H${short(next)}`;
  });
  const wordsOf = (one: Fall) => (isWhole(one) ? written(one.to) : `${one.to > one.from ? "+" : ""}${written(one.to - one.from)}`);
  // All or none, or only small changes would have one. The box beside the pointer has them too.
  const isRoom = falls.every((one) => wordsOf(one).length * LETTER <= slot + 4);
  const numbers = (isRoom ? falls : []).map((one): Label =>
    ({ x: xOf(one.at), y: boxOf(one).y - 5, words: wordsOf(one), anchor: "middle", isClear: true, isOver: true }));
  return {
    width, height: height + (isTwoLines ? LINE : 0), right, top: TOP, bottom, reach: REACH.dot, newest: () => [],
    lines: finish.grid === false ? [] : ticks.map(yOf),
    labels: [...ticks.map((tick, i): Label => ({ x: width, y: yOf(tick) + 4.5, words: words[i]!, anchor: "end" })), ...names, ...numbers],
    shapes: [
      { is: "whiskers", colour: THIN, path: links.join("") },
      ...[...Map.groupBy(falls, colourOf)].map(([colour, own]): Shape => ({ is: "bars", colour, path: own.map((one) => block(boxOf(one))).join("") })),
    ],
    hits: () => falls.map((one) => {
      const box = boxOf(one);
      return {
        area: { x: xOf(one.at) - slot / 2, wide: slot, y: 0, high: height + LINE },
        at: { x: box.x + box.wide / 2, y: box.y },
        chosen: { is: "box", box },
        tell: () => ({ head: across.words[one.at] ?? "", rows: one.said.flatMap((said) => rowsOf(said, written)) }),
      };
    }),
  };
}
