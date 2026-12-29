// A small line chart for each series, all with the same axes.

import { acrossOf, placed, upOf, wordsAt } from "./axes.ts";
import { cssOf } from "./colours.ts";
import type { Chart, MarkOf } from "./figure.ts";
import { numberFormat, percentFormat } from "./format.ts";
import { APART, cutTo, wideOf, widestOf } from "./letters.ts";
import { linePath } from "./paths.ts";
import { NOTHING, REACH, type Hit, type Label, type Plot, type Shape } from "./plot.ts";
import { countWords, numberWords } from "./words.ts";

/** From one chart to the next. */
const ROOM = { wide: 14, high: 10 };
/** So wide a chart is at least, and so wide it becomes if its name needs that. */
const NARROW = { least: 90, most: 150 };
/** Its name, and the chart below. */
const NAME = 20;
const HIGH = 58;
const THICK = 1.6;
/** So many of them say their newest value below the chart. */
const FEW = 3;

export function panelsOf(chart: Chart, width: number): Plot | string {
  const { across, up, series, finish = {} } = chart;
  const lines = chart.marks.filter((mark): mark is MarkOf<"line"> => mark.is === "line");
  const ends = across.is === "words" ? { from: null, to: null } : across;
  const isIn = (at: number) => at >= (ends.from ?? -Infinity) && at <= (ends.to ?? Infinity);
  const values = lines.flatMap(({ points }) => points.flatMap(([at, value]) => (value === null || !isIn(at) ? [] : [value])));
  if (values.length === 0) return NOTHING;
  const { from, to } = upOf(up, values, false, false);
  const format = finish.format ?? up.format;
  const written = format ? (chart.percent ? percentFormat : numberFormat)(format) : numberWords;
  const ats = [...new Set(lines.flatMap(({ points }) => points.map(([at]) => at)))].filter(isIn).sort((a, b) => a - b);
  const placeOf = wordsAt(across, ats);
  const newestOf = ({ points }: MarkOf<"line">) => points.findLast(([at, value]) => value !== null && isIn(at));
  const headOf = (mark: MarkOf<"line">) => series[mark.series]!.name + written(newestOf(mark)?.[1] ?? 0);
  const least = Math.min(NARROW.most, Math.max(NARROW.least, widestOf(lines.map(headOf)) + APART));
  const columns = Math.max(1, Math.min(lines.length, Math.floor((width + ROOM.wide) / (least + ROOM.wide))));
  const wide = (width - (columns - 1) * ROOM.wide) / columns;
  const { xOf } = acrossOf(across, ats, wide, [], 1, []);
  const rows = Math.ceil(lines.length / columns);
  const high = NAME + HIGH + ROOM.high;
  const panels = lines.map((mark, i) => {
    const [x, y] = [(i % columns) * (wide + ROOM.wide), Math.floor(i / columns) * high];
    const yOf = placed(up.is === "number" && up.is_log, from, to, y + NAME + HIGH, y + NAME);
    const points = mark.points.filter(([at]) => isIn(at));
    return { mark, points, x, y, yOf, xOf: (at: number) => x + xOf(at), newest: newestOf(mark) };
  });
  // With ends that somebody chose, some of it can be outside.
  const isCut = up.is === "number" && (up.from !== null || up.to !== null);
  const edges = panels.flatMap(({ x, y }) => [y + NAME, y + NAME + HIGH].map((at) => `M${x},${at}h${wide}`)).join("");
  const colourOf = ({ series: index }: MarkOf<"line">) => cssOf(series[index]!.colour);
  const height = rows * high - ROOM.high + 4;
  return {
    width, height, right: width, top: 0, bottom: height, lines: [], reach: REACH.dot,
    ...(finish.opacity !== undefined && { opacity: finish.opacity }),
    says: `each from ${written(from)} to ${written(to)}, ${ats.length > 1 ? `${placeOf(ats[0]!, false)} to ` : ""}${placeOf(ats.at(-1)!, false)}`,
    shapes: [
      ...(finish.grid === false ? [] : [{ is: "line", colour: "var(--colours-gridStrong)", thick: 1, path: edges } as const]),
      ...panels.map(({ mark, points, x, y, xOf, yOf }): Shape => ({
        is: "line", colour: colourOf(mark), thick: finish.thick ?? THICK, path: linePath(points, xOf, yOf),
        ...(isCut && { window: { x, y: y + NAME - 1, wide, high: HIGH + 2 } }),
      })),
    ],
    labels: panels.flatMap(({ mark, x, y, newest }): Label[] => {
      const value = newest ? written(newest[1]!) : "";
      const room = wide - wideOf(value) - APART;
      return [
        { x, y: y + 12, words: cutTo(series[mark.series]!.name, room), anchor: "start", isClear: true },
        { x: x + wide, y: y + 12, words: value, anchor: "end" },
      ];
    }),
    hits: () => panels.flatMap(({ mark, points, x, y, xOf, yOf }) => {
      const colour = colourOf(mark);
      const own = points.map((point, i) => ({ point, rows: mark.rows?.[mark.points.indexOf(points[i]!)] })).filter(({ point: [, value] }) => value !== null && value >= from && value <= to);
      return own.map(({ point: [at, value], rows }, i): Hit => {
        const [left, right] = [own[i - 1], own[i + 1]].map((other) => other && (xOf(other.point[0]) + xOf(at)) / 2);
        const edge = left ?? x;
        return {
          area: { x: edge, wide: (right ?? x + wide) - edge, y, high: NAME + HIGH },
          at: { x: xOf(at), y: yOf(value!) },
          chosen: { is: "dot", colour },
          tell: () => ({
            head: series[mark.series]!.name,
            rows: [
              { name: across.is === "number" ? across.name ?? "" : "", words: placeOf(at, true) },
              { name: up.name ?? "", words: written(value!) },
              ...(rows === undefined ? [] : [{ name: "Rows", words: numberWords(rows) }]),
            ],
          }),
        };
      });
    }),
    newest: () => {
      const last = ats.at(-1)!;
      const there = panels.filter(({ newest }) => newest?.[0] === last);
      return [
        { name: "", value: placeOf(last, false) },
        ...there.slice(0, FEW).map(({ mark, newest }) => ({ name: series[mark.series]!.name, value: newest![1]! })),
        ...(there.length > FEW ? [{ name: "", value: `and ${countWords(there.length - FEW, "more")}`.replace(/s$/, "") }] : []),
      ];
    },
  };
}
