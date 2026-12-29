// Small charts of a few columns, each against each other. Where a column meets itself, bars say how
// often which numbers come in it.

import { cssOf } from "./colours.ts";
import type { Bin, Chart, MarkOf } from "./figure.ts";
import { numberFormat } from "./format.ts";
import { cutTo } from "./letters.ts";
import { block, dotsPath, scaleOf } from "./paths.ts";
import { NOTHING, REACH, type Box, type Hit, type Label, type Plot, type Spot } from "./plot.ts";
import { placeWords, rowsOf } from "./words.ts";

/** Of one small chart, and from one to the next. */
const HIGH = 70;
const ROOM = 6;
/** Between its edge and what is in it, and the same above its bars, where its name stands. */
const EDGE = 6;
const TOP = 20;

/** A row in the small chart of two columns. */
type Point = Spot & { up: number; across: number; values: [number, number] };

export function pairsOf({ up, series, finish = {} }: Chart, { series: index, columns, rows }: MarkOf<"pairs">, width: number): Plot | string {
  if (columns.length === 0) return NOTHING;
  const wide = (width - ROOM * (columns.length - 1)) / columns.length;
  const colour = cssOf(series[index]!.colour);
  const written = finish.format ? numberFormat(finish.format) : placeWords;
  // They can have other names than in the table.
  const names = columns.map(({ name }, i) => (up.is === "words" ? up.words[i] : undefined) ?? name);
  const boxOf = (up: number, across: number): Box => ({ x: across * (wide + ROOM), y: up * (HIGH + ROOM), wide, high: HIGH });
  /** From the smallest to the largest number of a column. */
  const along = ({ bins }: { bins: Bin[] }, from: number, to: number) => scaleOf(bins[0]!.from, bins.at(-1)!.to, from, to);
  const places = columns.flatMap((_, up) => columns.map((_, across) => ({ up, across, box: boxOf(up, across) })));

  const bars = columns.flatMap((column, i) => {
    const box = boxOf(i, i);
    const xOf = along(column, box.x + EDGE, box.x + wide - EDGE);
    const high = scaleOf(0, Math.max(...column.bins.map(({ value }) => value)), 0, HIGH - TOP - EDGE / 2);
    return column.bins.map((bin) => {
      const tall = high(bin.value);
      const own: Box = { x: xOf(bin.from) + 0.5, wide: Math.max(1, xOf(bin.to) - xOf(bin.from) - 1), y: box.y + HIGH - EDGE / 2 - tall, high: tall };
      return { i, bin, own };
    });
  });
  const dots = places.filter(({ up, across }) => up !== across).flatMap(({ up, across, box }) => {
    const xOf = along(columns[across]!, box.x + EDGE, box.x + wide - EDGE);
    const yOf = along(columns[up]!, box.y + HIGH - EDGE, box.y + EDGE);
    return rows.flatMap((row): Point[] => {
      const [x, y] = [row[across] ?? null, row[up] ?? null];
      return x === null || y === null ? [] : [{ x: xOf(x), y: yOf(y), up, across, values: [x, y] }];
    });
  });
  const height = columns.length * (HIGH + ROOM) - ROOM;
  return {
    width, height, right: width, top: 0, bottom: height, lines: [], reach: REACH.dot,
    shapes: [
      { is: "wells", colour, path: places.map(({ box }) => block(box)).join("") },
      { is: "bars", colour, path: bars.filter(({ bin }) => bin.value > 0).map(({ own }) => block(own)).join("") },
      { is: "specks", colour, path: dotsPath(dots) },
    ],
    labels: names.map((name, i): Label => {
      const { x, y } = boxOf(i, i);
      return { x: x + EDGE, y: y + 14, words: cutTo(name, wide - 2 * EDGE), anchor: "start", isClear: true };
    }),
    // From one small chart to the next, and in each from left to right.
    hits: () => places.flatMap(({ up, across, box }): Hit[] => {
      if (up === across) {
        return bars.filter(({ i }) => i === up).map(({ bin, own }) => ({
          area: { x: own.x, wide: own.wide, y: box.y, high: HIGH },
          at: { x: own.x + own.wide / 2, y: own.y },
          chosen: { is: "box", box: own },
          tell: () => ({ head: `${names[up]} ${written(bin.from)} to ${written(bin.to)}`, rows: bin.said.flatMap((one) => rowsOf(one)) }),
        }));
      }
      return dots.filter((one) => one.up === up && one.across === across).sort((a, b) => a.x - b.x).map(({ x, y, values }) => ({
        area: null, at: { x, y }, chosen: { is: "dot", colour },
        tell: () => ({ head: `${names[across]} ${written(values[0])}`, rows: [{ name: names[up]!, words: written(values[1]) }] }),
      }));
    }),
    newest: () => [],
  };
}
