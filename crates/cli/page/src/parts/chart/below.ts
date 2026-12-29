// The parts of a line in rows below each other. All have the same scale, so that their sizes compare.

import { acrossOf, belowOf, wordsAt } from "./axes.ts";
import { cssOf } from "./colours.ts";
import type { Chart, MarkOf } from "./figure.ts";
import { numberFormat, type Written } from "./format.ts";
import { widestOf } from "./letters.ts";
import { least, linePath, most, scaleOf, short } from "./paths.ts";
import { NOTHING, REACH, type Hit, type Label, type Plot, type Shape } from "./plot.ts";
import { numberWords, ticksIn, tickWords } from "./words.ts";

/** The name above each row. */
const NAME = 19;
const GAP = 9;
const BELOW = 24;
/** Above the lowest number of a row, two numbers need so much room between them. */
const APART = 16;
const THICK = { line: 1.8, bar: 2.2 };
/** So much of the height is for the numbers themselves. */
const SHARE = 0.72;

type Row = { name: string; marks: MarkOf<"line" | "bars">[]; low: number; high: number };

export function belowOfEach({ across, up, series, marks, finish = {} }: Chart, width: number, height: number): Plot | string {
  const ends = across.is === "words" ? { from: null, to: null } : across;
  const isIn = (at: number) => at >= (ends.from ?? -Infinity) && at <= (ends.to ?? Infinity);
  const layers = marks.filter((mark) => mark.is === "line" || mark.is === "bars").map((mark) => ({ ...mark, points: mark.points.filter(([at, value]) => isIn(at) && (value === null || Number.isFinite(value))) }));
  const lines = layers.filter(({ is }) => is === "line");
  const bars = layers.filter(({ is }) => is === "bars");
  const rows = [...lines.map((mark) => [mark]), ...(bars.length > 0 ? [bars] : [])].flatMap((own): Row[] => {
    const values = own.flatMap(({ points }) => points.flatMap(([, value]) => (value === null ? [] : [value])));
    if (values.length === 0) return [];
    // A bar begins at nothing.
    if (own[0]!.is === "bars") values.push(0);
    return [{ name: series[own[0]!.series]!.name, marks: own, low: least(values), high: most(values) }];
  });
  if (rows.length === 0) return NOTHING;
  const ats = [...new Set(layers.flatMap(({ points }) => points.map(([at]) => at)))].sort((a, b) => a - b);
  // Halves, because all together can be more than a number can be.
  const spans = rows.map(({ low, high }) => high / 2 - low / 2);
  const all = spans.reduce((sum, span) => sum + span / rows.length, 0) * rows.length;
  const heights = spans.map((span) => (all > 0 ? (span / all) * height * SHARE : 0));

  const written: Written = finish.format ?? up.format ? numberFormat((finish.format ?? up.format)!) : numberWords;
  let top = 0;
  const placed = rows.map((row, i) => {
    const high = Math.max(4, heights[i]!);
    const base = top + NAME + high;
    const own = { ...row, i, top, base, yOf: scaleOf(row.low, row.high, base, base - high) };
    top = base + GAP;
    // The first one has its own numbers, and of the others one is enough to know where they are.
    const most = Math.floor(high / APART);
    const isRound = row.low > 0 || row.high < 0 || i === 0;
    const ticks = isRound ? ticksIn(row.low, row.high, i === 0 ? Math.max(2, Math.min(4, most)) : 2, false).slice(0, i === 0 ? 4 : 1) : [0];
    return { ...own, ticks, words: finish.format ?? up.format ? ticks.map(written) : tickWords(ticks) };
  });
  const bottom = top - GAP;
  const right = width - widestOf(placed.flatMap(({ words }) => words)) - 10;
  const { xOf, slot, from, to } = acrossOf(across, ats, right, [], 1, []);
  const placeOf = wordsAt(across, ats);
  const near = ats.length > 1 ? (xOf(ats.at(-1)!) - xOf(ats[0]!)) / (ats.length - 1) : right;
  const bar = Math.max(0.6, Math.min(finish.thick ?? THICK.bar, near * 0.8));
  const colourOf = (index: number) => cssOf(series[index]!.colour);

  const shapes = placed.flatMap(({ marks, yOf, ticks }): Shape[] => [
    ...(finish.grid === false || ticks.length === 0 ? [] : [{ is: "line", colour: "var(--colours-gridStrong)", thick: 1, path: ticks.map((tick) => `M0,${short(yOf(tick))}H${short(right)}`).join("") } as const]),
    ...marks.map((mark): Shape => (mark.is === "line"
      ? { is: "line", colour: colourOf(mark.series), thick: finish.thick ?? THICK.line, path: linePath(mark.points, xOf, yOf) }
      : { is: "line", colour: colourOf(mark.series), thick: bar, path: mark.points.map(([at, value]) => `M${short(xOf(at))},${short(yOf(0))}V${short(yOf(value ?? 0))}`).join("") })),
  ]);
  const labels = placed.flatMap(({ name, marks, top, yOf, ticks, words }): Label[] => [
    { x: 0, y: top + 11, words: name, anchor: "start", isClear: true },
    ...ticks.map((tick, i): Label => ({ x: width, y: yOf(tick) + 4.5, words: words[i]!, anchor: "end" })),
    ...marks.slice(1).flatMap(({ points }): Label[] => {
      // What stands out most is said, because it is what one looks for.
      const [at, value] = points.toSorted(([, one], [, other]) => Math.abs(other ?? 0) - Math.abs(one ?? 0))[0] ?? [0, null];
      if (value === null) return [];
      const said = `${placeOf(at, false)}, ${written(Math.abs(value) >= 10 ? Math.round(value) : value)}`;
      const isLeft = xOf(at) - 8 > widestOf([said]);
      return [{ x: xOf(at) + (isLeft ? -7 : 7), y: yOf(value) + (value < 0 ? 3 : 9), words: said, anchor: isLeft ? "end" : "start", isClear: true, isOver: true }];
    }),
  ]);
  const known = layers.map(({ series: index, points }) => ({ index, values: new Map(points) }));
  const valueAt = (at: number) => known.flatMap(({ index, values }) => {
    const value = values.get(at) ?? null;
    return value === null ? [] : [{ index, value }];
  });
  return {
    width, height: bottom + BELOW, right, top: 0, bottom, lines: [], shapes, reach: REACH.line,
    ...(finish.opacity !== undefined && { opacity: finish.opacity }),
    labels: [...labels, ...belowOf(across, ats, { from, to, slot, right, y: bottom + BELOW - 7 }, xOf, placeOf)],
    hits: () => ats.map((at, i): Hit => {
      const x = xOf(at);
      const start = i === 0 ? 0 : (xOf(ats[i - 1]!) + x) / 2;
      const end = i === ats.length - 1 ? width : (xOf(ats[i + 1]!) + x) / 2;
      const own = valueAt(at);
      const rowOf = (index: number) => placed.find(({ marks }) => marks.some(({ series }) => series === index))!;
      const spots = own.map(({ index, value }) => ({ x, y: rowOf(index).yOf(value), colour: colourOf(index) }));
      return {
        area: { x: start, wide: end - start, y: 0, high: bottom + BELOW },
        at: { x, y: spots[0]?.y ?? 0 },
        chosen: { is: "place", spots },
        tell: () => ({
          head: across.is === "number" && across.name ? `${across.name} ${placeOf(at, true)}` : placeOf(at, true),
          rows: own.map(({ index, value }) => ({ name: series[index]!.name, colour: colourOf(index), words: written(value) })),
        }),
      };
    }),
    newest: () => {
      const last = ats.at(-1)!;
      return [{ name: "", value: placeOf(last, false) }, ...valueAt(last).slice(0, 1).map(({ index, value }) => ({ name: series[index]!.name, value }))];
    },
  };
}
