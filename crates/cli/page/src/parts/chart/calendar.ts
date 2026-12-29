// A cell for each day, in weeks from left to right with Monday on top.

import { amountIn } from "./colours.ts";
import type { Chart, Day, MarkOf } from "./figure.ts";
import { DAYS, numberFormat } from "./format.ts";
import { wideOf } from "./letters.ts";
import { block } from "./paths.ts";
import { NOTHING, REACH, type Box, type Hit, type Label, type Plot, type Shape } from "./plot.ts";
import { MONTHS, rowsOf, timeWords, yearOf } from "./words.ts";

const DAY = 86_400_000;
/** For the names of the days, and those of the months. */
const LEFT = 34;
const TOP = 18;
/** From one cell to the next. Two rows are as high as the name of a day at least. */
const LEAST = 11;
const MOST = 20;
const ROOM = 2;
/** So that there are fewer colours than amounts, and more than anybody can tell apart. */
const STEPS = 60;

/** From 0 for Monday. The first day of 1970 was a Thursday. */
const weekdayOf = (at: number) => (((at / DAY + 3) % 7) + 7) % 7;

export function calendarOf({ finish = {} }: Chart, { days, ramp }: MarkOf<"days">, width: number): Plot | string {
  if (days.length === 0) return NOTHING;
  const written = finish.format ? numberFormat(finish.format) : undefined;
  const first = days[0]!.at - weekdayOf(days[0]!.at) * DAY;
  const weekOf = (at: number) => Math.floor((at - first) / DAY / 7);
  const weeks = weekOf(days.at(-1)!.at) + 1;
  const wide = Math.min(MOST, (width - LEFT) / weeks);
  const high = Math.max(LEAST, wide);
  const boxOf = ({ at }: Day): Box => ({
    x: LEFT + weekOf(at) * wide, y: TOP + weekdayOf(at) * high, wide: wide - Math.min(ROOM, wide / 4), high: high - ROOM,
  });
  const fillOf = (value: number) => {
    const share = ramp.to > ramp.from ? Math.round(((value - ramp.from) / (ramp.to - ramp.from)) * STEPS) / STEPS : 0;
    return amountIn({ ...ramp, to: Math.max(ramp.to, ramp.from + Number.MIN_VALUE) }, finish.amounts ?? {}, ramp.from + share * (ramp.to - ramp.from)).fill;
  };
  const height = TOP + 7 * high;
  const there = days.filter(({ value }) => value !== null);
  // Only an edge, because the colour of 0 would say that somebody counted.
  const missing = days.filter(({ value }) => value === null).map((day) => {
    const { x, y, wide, high } = boxOf(day);
    return block({ x: x + 0.5, y: y + 0.5, wide: Math.max(0.5, wide - 1), high: high - 1 });
  });
  return {
    width, height, right: width, top: 0, bottom: height, lines: [], reach: REACH.dot,
    shapes: [
      ...[...Map.groupBy(there, ({ value }) => fillOf(value!))].map(([colour, own]): Shape => ({ is: "bars", colour, path: own.map((day) => block(boxOf(day))).join("") })),
      ...(missing.length > 0 ? [{ is: "hollow", colour: "var(--colours-gridStrong)", thick: 1, path: missing.join("") } as const] : []),
    ],
    labels: [
      ...[0, 2, 4, 6].map((at): Label => ({ x: 0, y: TOP + at * high + (high - ROOM) / 2 + 4.5, words: DAYS[(at + 1) % 7]!.slice(0, 3), anchor: "start" })),
      ...monthsOf(days, (at) => LEFT + weekOf(at) * wide, width),
    ],
    hits: () => days.map((day): Hit => {
      const box = boxOf(day);
      return {
        area: box,
        at: { x: box.x + box.wide / 2, y: box.y },
        chosen: { is: "box", box },
        tell: () => ({
          head: `${DAYS[(weekdayOf(day.at) + 1) % 7]!.slice(0, 3)}, ${timeWords(day.at, true)}`,
          rows: day.said.flatMap((one) => rowsOf(one, written)),
        }),
      };
    }),
    newest: () => [],
  };
}

/** Above the week in which each month begins, as far as there is room. January says its year. */
function monthsOf(days: Day[], xOf: (at: number) => number, width: number): Label[] {
  let end = -Infinity;
  const hasYears = yearOf(days[0]!.at) !== yearOf(days.at(-1)!.at);
  const begins = days.filter(({ at }, i) => i === 0 || new Date(at).getUTCDate() === 1);
  return begins.flatMap(({ at }, i): Label[] => {
    const month = new Date(at).getUTCMonth();
    const words = MONTHS[month]!.slice(0, 3) + (hasYears && month === 0 ? ` ${yearOf(at)}` : "");
    const x = xOf(at);
    // The first one can have only a few days, and then the next one matters more.
    const next = begins[i + 1];
    const isCut = i === 0 && next !== undefined && xOf(next.at) < x + wideOf(words) + 4;
    if (isCut || x < end + 4 || x + wideOf(words) > width) return [];
    end = x + wideOf(words);
    return [{ x, y: 11, words, anchor: "start" }];
  });
}
