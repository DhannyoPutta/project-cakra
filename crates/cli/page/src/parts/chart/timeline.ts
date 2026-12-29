// Lying bars from one time to another.

import { cssOf } from "./colours.ts";
import type { Chart, MarkOf } from "./figure.ts";
import { timeFormat } from "./format.ts";
import { block, cut, least, most, scaleOf, short } from "./paths.ts";
import { LETTER, NOTHING, REACH, type Box, type Hit, type Label, type Plot, type Shape } from "./plot.ts";
import { rowsOf, timeWords } from "./words.ts";

const MINUTE = 60_000;
const HOUR = 60 * MINUTE;
const DAY = 24 * HOUR;
/** Above the first row, also for the word above the line of today. */
const TOP = 14;
const BELOW = 22;
const THICK = 18;
/** From one row to the next. Many get less room. */
const rowOf = (rows: number) => (rows <= 12 ? 25 : 20);
/** A very short one can be seen too. */
const NARROWEST = 2;

export function timelineOf({ across, up, series, marks, finish = {} }: Chart, width: number, now = Date.now()): Plot | string {
  const all = marks.filter((mark): mark is MarkOf<"spans"> => mark.is === "spans").flatMap(({ series, spans }) => spans.map((span) => ({ ...span, series })));
  if (up.is !== "words" || all.length === 0) return NOTHING;
  const [low, high] = [least(all.map(({ from }) => from)), most(all.map(({ to }) => to))];
  const row = rowOf(up.words.length);
  const thick = Math.min(THICK, row - 4);
  const left = Math.min(width * 0.4, Math.max(48, Math.max(...up.words.map((word) => word.length)) * LETTER + 14));
  const xOf = scaleOf(low, high === low ? low + HOUR : high, left, width - 4);
  const bottom = TOP + up.words.length * row;
  const colourOf = ({ up, series: index }: { up: number; series: number }) => cssOf(finish.tints?.get(up) ?? series[index]!.colour);
  const boxOf = ({ up, from, to }: { up: number; from: number; to: number }): Box => ({
    x: xOf(from), wide: Math.max(NARROWEST, xOf(to) - xOf(from)), y: TOP + (up + 0.5) * row - thick / 2, high: thick,
  });
  const { ticks, words } = ticksAt(low, high, Math.max(2, Math.floor((width - left) / 46)));
  // The day of whoever looks at it, and not that in Greenwich.
  const moment = now - new Date(now).getTimezoneOffset() * 60_000;
  const isDay = across.is === "time" && across.is_day;
  const today = isDay ? Math.floor(moment / DAY) * DAY : moment;
  const wantsToday = marks.some((mark) => mark.is === "today");
  const isToday = wantsToday && today >= low && today <= high;
  const x = xOf(today);
  const isRight = x + 5 + 5 * LETTER <= width;
  return {
    width, height: bottom + BELOW, right: width, top: 4, bottom, lines: [], reach: REACH.dot,
    ...(wantsToday && !isToday && { says: today < low ? "today is before all of them" : "today is after all of them" }),
    shapes: [
      { is: "line", colour: "var(--colours-gridStrong)", thick: 1, path: ticks.map((tick) => `M${short(xOf(tick))},8V${bottom}`).join("") },
      ...[...Map.groupBy(all, colourOf)].map(([colour, own]): Shape => ({ is: "bars", colour, path: own.map((span) => block(boxOf(span))).join("") })),
      ...(isToday ? [{ is: "rule", path: `M${short(x)},4V${bottom}` } as const] : []),
    ],
    labels: [
      ...up.words.map((words, i): Label => ({ x: 0, y: TOP + (i + 0.5) * row + 4.5, words: cut(words, Math.floor((left - 8) / LETTER)), anchor: "start" })),
      ...ticks.flatMap((tick, i): Label[] => {
        const half = (words[i]!.length * LETTER) / 2;
        return [{ x: Math.min(width - half, xOf(tick)), y: bottom + BELOW - 6, words: words[i]!, anchor: "middle" }];
      }),
      ...(isToday ? [{ x: isRight ? x + 5 : x - 5, y: 10, words: "today", anchor: isRight ? "start" : "end", isClear: true } as const] : []),
    ],
    hits: () => all.toSorted((one, other) => one.up - other.up || one.from - other.from).map((span): Hit => {
      const box = boxOf(span);
      return {
        area: { ...box, y: TOP + span.up * row, high: row },
        at: { x: Math.min(box.x + box.wide / 2, width - 30), y: box.y },
        chosen: { is: "box", box },
        tell: () => ({
          head: up.words[span.up] ?? "",
          rows: [
            ...(series.length > 1 ? [{ name: series[span.series]!.name, words: "", colour: colourOf(span) }] : []),
            ...span.said.flatMap((one) => rowsOf(one)),
          ],
        }),
      };
    }),
    newest: () => [{ name: "", value: `${timeWords(low, isDay)} to ${timeWords(isDay ? high - DAY : high, isDay)}` }],
  };
}

/** Round places in time, at most so many, and what each is called. */
function ticksAt(low: number, high: number, many: number): { ticks: number[]; words: string[] } {
  const span = high - low;
  const step = [1, 5, 15, 30].map((minutes) => minutes * MINUTE).concat([1, 2, 3, 6, 12].map((hours) => hours * HOUR), [1, 2, 7, 14].map((days) => days * DAY)).find((step) => span / step <= many);
  if (step !== undefined) {
    // Weeks from the first day, because a plan mostly begins with its week.
    const from = step > DAY ? Math.ceil(low / DAY) * DAY : Math.ceil(low / step) * step;
    const ticks = Array.from({ length: Math.floor((high - from) / step) + 1 }, (_, i) => from + i * step);
    if (ticks.length === 0) return { ticks: [low], words: [timeFormat("%H:%M:%S")(low)] };
    const day = timeFormat("%-d %b");
    const clock = timeFormat("%H:%M");
    return { ticks, words: ticks.map((tick) => (tick % DAY === 0 ? day(tick) : clock(tick))) };
  }
  const months = [1, 2, 3, 6, 12, 24, 60, 120, 240, 600, 1200].find((months) => span / (months * 30.4 * DAY) <= many) ?? 12_000;
  const start = new Date(Math.max(-8.6e15, low));
  const first = Math.ceil((start.getUTCFullYear() * 12 + start.getUTCMonth() + (start.getUTCDate() > 1 ? 1 : 0)) / months) * months;
  const ticks: number[] = [];
  for (let month = first; ticks.length <= many; month += months) {
    const at = new Date(0).setUTCFullYear(Math.floor(month / 12), ((month % 12) + 12) % 12, 1);
    if (Number.isNaN(at) || at > high) break;
    ticks.push(at);
  }
  const [year, month] = [timeFormat("%Y"), timeFormat("%b")];
  return { ticks, words: ticks.map((tick) => (new Date(tick).getUTCMonth() === 0 ? year(tick) : month(tick))) };
}
