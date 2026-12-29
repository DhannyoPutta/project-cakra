// Where a table is empty: a column for each of its columns, from the first row to the last.

import { cssOf, paintBetween } from "./colours.ts";
import type { Chart, MarkOf } from "./figure.ts";
import { cutTo, wideOf } from "./letters.ts";
import { block } from "./paths.ts";
import { NOTHING, REACH, type Box, type Hit, type Label, type Plot, type Shape } from "./plot.ts";
import { countWords, numberWords, rowsOf, shortPercentWords } from "./words.ts";

/** For the names above and the shares below. */
const TOP = 20;
const BELOW = 22;
const ROOM = 6;
/** How strong the colour is of a band where only one row is empty, so that nobody misses it. */
const LEAST = 0.3;

export function bandsOf({ across, series }: Chart, { bands }: MarkOf<"bands">, width: number, height: number): Plot | string {
  if (across.is !== "words" || bands.length === 0) return NOTHING;
  const [there, empty] = [series[0]?.colour ?? "calm", series[1]?.colour ?? "orange"];
  const wide = (width + ROOM) / across.words.length;
  const room = Math.min(ROOM, wide / 5);
  const bottom = height - BELOW;
  const high = (bottom - TOP) / bands.length;
  // Few of them stay apart. Many would be mostly gaps.
  const gap = high >= 4 ? 1 : 0;
  const boxOf = (column: number, from: number, to: number): Box => ({ x: column * wide, wide: wide - room, y: TOP + from * high, high: (to - from) * high - gap });
  const free = wide - room;
  const shareOf = (column: number, band: number) => bands[band]!.empty[column]! / bands[band]!.rows;

  const shapes = across.words.flatMap((_, column): Shape[] => {
    const ground: Shape[] = gap > 0 ? [] : [{ is: "bars", colour: cssOf(there), path: block(boxOf(column, 0, bands.length)) }];
    const own = bands.flatMap((_, band) => {
      const share = shareOf(column, band);
      if (share === 0 && gap === 0) return [];
      const colour = share === 0 ? cssOf(there) : share === 1 ? cssOf(empty) : paintBetween(there, empty, LEAST + (1 - LEAST) * share);
      return [{ colour, path: block(boxOf(column, band, band + 1), 0) }];
    });
    const colours = Map.groupBy(own, ({ colour }) => colour);
    return [...ground, ...[...colours].map(([colour, all]): Shape => ({ is: "bars", colour, path: all.map(({ path }) => path).join("") }))];
  });
  const labels = across.words.flatMap((name, column): Label[] => {
    const [all, gone] = bands.reduce(([all, gone], { rows, empty }) => [all + rows, gone + empty[column]!], [0, 0]);
    const share = shortPercentWords((gone / all) * 100);
    return [
      { x: column * wide, y: 12, words: cutTo(name, free), anchor: "start", isClear: true },
      // The box beside the pointer has those that do not fit.
      ...(wideOf(share) > free ? [] : [{ x: column * wide, y: bottom + 16, words: gone === 0 && wideOf("none") <= free ? "none" : share, anchor: "start" } as const]),
    ];
  });
  return {
    width, height, right: width, top: TOP, bottom, lines: [], labels, shapes, reach: REACH.dot, newest: () => [],
    hits: () => across.words.flatMap((name, column) => bands.map((band, i): Hit => {
      const box = boxOf(column, i, i + 1);
      return {
        area: { ...box, high },
        at: { x: box.x + box.wide / 2, y: box.y },
        chosen: { is: "box", box: { ...box, high: Math.max(2, box.high) } },
        tell: () => {
          const last = band.first + band.rows - 1;
          const rows = band.rows === 1 ? `row ${numberWords(band.first)}` : `rows ${numberWords(band.first)} to ${numberWords(last)}`;
          const value = { count: band.empty[column]!, all: band.rows, of: band.rows === 1 ? "this row" : `these ${countWords(band.rows, "row")}` };
          return { head: `${name}, ${rows}`, rows: rowsOf({ name: "Empty", value }) };
        },
      };
    })),
  };
}
