// How well rows fit their groups: a block of thin lying bars for each group, the best one on top, and
// the average of all as a line through them.

import { cssOf } from "./colours.ts";
import type { Chart, MarkOf } from "./figure.ts";
import { numberFormat } from "./format.ts";
import { cutTo, wideOf, widestOf } from "./letters.ts";
import { least, scaleOf, short } from "./paths.ts";
import { NOTHING, REACH, type Box, type Hit, type Label, type Plot, type Shape } from "./plot.ts";
import { countWords, numberWords, rowsOf, write } from "./words.ts";

/** For what the line in the chart is called. */
const TOP = 20;
/** Of all groups together. A small one still has room for its name and how many rows it has. */
const HIGH = 184;
const LEAST = 34;
const ROOM = 7;
const BELOW = 24;
const LAST = "1 fits well";
const TICKS = [-1, -0.5, 0, 0.5, 1];
const GRID = "var(--colours-gridStrong)";

export function fitsOf({ series, marks, finish = {} }: Chart, width: number): Plot | string {
  const groups = marks.filter((mark): mark is MarkOf<"fit"> => mark.is === "fit" && mark.values.length > 0);
  if (groups.length === 0) return NOTHING;
  const rule = marks.find((mark) => mark.is === "rule");
  const written = finish.format ? numberFormat(finish.format) : (value: number) => write(value, { minimumFractionDigits: 2, maximumFractionDigits: 2 });
  const rows = groups.reduce((sum, one) => sum + one.rows, 0);
  const names = groups.map((one) => [series[one.series]!.name, countWords(one.rows, "row")] as const);
  const left = Math.min(width * 0.36, widestOf(names.flat()) + 14);
  const averages = groups.map(({ average }) => written(average));
  const right = width - widestOf(averages) - 10;
  const low = Math.min(0, least(groups.map(({ values }) => least(values))));
  const xOf = scaleOf(low, 1, left, right);
  let top = TOP;
  const blocks = groups.map((group, i) => {
    const high = Math.max(LEAST, (group.rows / rows) * HIGH);
    const own = { ...group, i, top, high, each: high / group.values.length, colour: cssOf(series[group.series]!.colour) };
    top += high + ROOM;
    return own;
  });
  const bottom = top - ROOM + 4;
  /** One step for each bar, so that many of them are one shape. */
  const pathOf = ({ values, top, each }: (typeof blocks)[number]) =>
    `M${short(xOf(0))},${short(top)}${values.map((value, i) => `H${short(xOf(value))}V${(top + (i + 1) * each).toFixed(2)}`).join("")}H${short(xOf(0))}Z`;
  const ticks = TICKS.filter((tick) => tick >= low - 1e-9);
  const upright = (at: number) => `M${short(xOf(at))},${TOP - 4}V${short(bottom)}`;
  const nameOf = rule && `${rule.name} ${written(rule.at)}`;
  return {
    width, height: bottom + BELOW, right: width, top: 0, bottom, lines: [], reach: REACH.dot,
    ...(finish.opacity !== undefined && { opacity: finish.opacity }),
    shapes: [
      { is: "line", colour: GRID, thick: 1, path: ticks.filter((tick) => tick !== 0).map(upright).join("") },
      ...blocks.map((one): Shape => ({ is: "bars", colour: one.colour, path: pathOf(one) })),
      { is: "line", colour: cssOf("grey"), thick: 1.3, path: upright(0) },
      ...(rule ? [{ is: "rule", path: upright(rule.at) } as const] : []),
    ],
    labels: [
      ...blocks.flatMap(({ i, top, high }): Label[] => [
        { x: 0, y: top + high / 2 - 3, words: cutTo(names[i]![0], left - 10), anchor: "start", isClear: true },
        { x: 0, y: top + high / 2 + 14, words: cutTo(names[i]![1], left - 10), anchor: "start" },
        { x: width, y: top + high / 2 + 4.5, words: averages[i]!, anchor: "end", isClear: true },
      ]),
      ...(rule ? [{ x: xOf(rule.at), y: TOP - 9, words: nameOf!, anchor: "middle" } as const] : []),
      ...ticks.filter((tick) => tick === 1 || xOf(tick) + wideOf(numberWords(tick)) / 2 + 10 < right - wideOf(LAST)).map((tick): Label => ({ x: xOf(tick), y: bottom + 17, words: tick === 1 ? LAST : numberWords(tick), anchor: tick === 1 ? "end" : "middle" })),
    ],
    hits: () => blocks.flatMap(({ values, said, series: index, top, each, colour }) => values.map((value, i): Hit => {
      const y = top + i * each;
      const [from, to] = [xOf(0), xOf(value)];
      const box: Box = { x: Math.min(from, to), wide: Math.max(2, Math.abs(to - from)), y, high: Math.max(2, each) };
      return {
        area: { x: 0, wide: width, y, high: each },
        at: { x: Math.max(from, to), y },
        chosen: { is: "box", box },
        tell: () => ({
          head: series[index]!.name,
          rows: [{ name: "This row", words: numberWords(value), colour }, ...said.flatMap((one) => rowsOf(one))],
        }),
      };
    })),
    newest: () => [],
  };
}
