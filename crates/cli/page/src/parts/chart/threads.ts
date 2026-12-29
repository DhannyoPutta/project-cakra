// Rows as lines over upright scales, each scale for one column. A thick line is the median of a group.

import { cssOf } from "./colours.ts";
import type { Chart, MarkOf } from "./figure.ts";
import { numberFormat } from "./format.ts";
import { cutTo } from "./letters.ts";
import { linePath, scaleOf, short } from "./paths.ts";
import { NOTHING, type Hit, type Label, type Plot, type Shape, type Spot } from "./plot.ts";
import { countWords, numberWords } from "./words.ts";

/** Unless somebody wants another height. */
const HEIGHT = 204;
/** Above the scales are the name of each and its largest number, and below its smallest one. */
const NAME = 14;
const TOP = 44;
const BELOW = 22;
/** Between the first or the last scale and the edge. */
const SIDE = 2;
const APART = 8;
const THICK = 2.8;
/** Around a median, in the colour of the card, so that it stands out from the lines behind it. */
const RIM = 6;
const NEAR = 10;

/** Every second group has dashes, so that the colour is not the only sign. */
const isDashed = (index: number, own: boolean | undefined) => own || index % 2 === 1;

/** How its name in the legend shows that. */
export const threadIs = (index: number, own: boolean | undefined) => (isDashed(index, own) ? "dashes" : "line");

export function threadsOf({ across, series, marks: all, finish = {} }: Chart, width: number, usual: number): Plot | string {
  const marks = all.filter((mark): mark is MarkOf<"threads"> => mark.is === "threads");
  const names = across.is === "words" ? across.words : [];
  if (names.length === 0 || marks.length === 0) return NOTHING;
  const height = finish.height === undefined ? HEIGHT : usual;
  const bottom = Math.max(TOP + 20, height - BELOW);
  const written = finish.format ? numberFormat(finish.format) : numberWords;
  const step = names.length > 1 ? (width - 2 * SIDE) / (names.length - 1) : 0;
  const xOf = (at: number) => (names.length > 1 ? SIDE + at * step : width / 2);
  const scales = marks[0]!.ends.map(([low, high]) => scaleOf(low, high, bottom, TOP));

  const pathOf = (values: (number | null)[]) => {
    const heights = values.map((value, i): [number, number | null] => [i, value === null ? null : scales[i]!(value)]);
    return linePath(heights, xOf, (y) => y);
  };
  const spotsOf = (values: (number | null)[]): Spot[] => values.flatMap((value, i) => (value === null ? [] : [{ x: xOf(i), y: scales[i]!(value) }]));
  const colourOf = (index: number) => cssOf(series[index]!.colour);
  const dashed = (index: number) => isDashed(index, series[index]!.is_dashed);
  const isAlone = (values: (number | null)[]) => values.every((value) => value === null);

  const shapes: Shape[] = [
    ...marks.map(({ series: index, lines }): Shape => ({ is: dashed(index) ? "looseThreads" : "threads", colour: colourOf(index), path: lines.map(pathOf).join("") })),
    { is: "scales", colour: "", path: names.map((_, i) => `M${short(xOf(i))},${TOP}V${bottom}`).join("") },
    ...marks.filter(({ middles }) => !isAlone(middles)).flatMap(({ series: index, middles }): Shape[] => {
      const path = pathOf(middles);
      return [
        { is: "line", colour: "var(--colours-card)", thick: RIM, path },
        { is: dashed(index) ? "longDashes" : "line", colour: colourOf(index), thick: finish.thick ?? THICK, path },
      ];
    }),
  ];

  const last = names.length - 1;
  /** At the edges they stand inside. */
  const label = (i: number, y: number, words: string, isClear: boolean): Label => {
    const isEdge = names.length > 1 && (i === 0 || i === last);
    // Next to a narrow one there is more room, but nobody can know that beforehand.
    const own = cutTo(words, (names.length > 1 ? step : width) * (isEdge && last > 1 ? 0.75 : 1) - APART);
    return { x: !isEdge ? xOf(i) : i === 0 ? 0 : width, y, words: own, anchor: !isEdge ? "middle" : i === 0 ? "start" : "end", isClear };
  };
  const labels = names.flatMap((name, i): Label[] => [
    label(i, NAME, name, true),
    ...(marks[0]!.ends[i]![0] === marks[0]!.ends[i]![1] ? [] : [label(i, TOP - 10, written(marks[0]!.ends[i]![1]), false)]),
    label(i, bottom + 18, written(marks[0]!.ends[i]![0]), false),
  ]);

  const hitOf = (index: number, values: (number | null)[], head: string, more: (i: number) => string = () => ""): Hit => {
    const spots = spotsOf(values);
    return {
      area: null, far: farOf(spots), at: spots[Math.floor((spots.length - 1) / 2)]!, chosen: { is: "path", path: pathOf(values) },
      tell: () => ({ head, rows: names.map((name, i) => ({ name, words: values[i] === null ? "empty" : `${written(values[i]!)}${more(i)}`, ...(i === 0 && series.length > 1 && { colour: colourOf(index) }) })) }),
    };
  };
  const nameOf = (index: number) => (series.length > 1 ? `${series[index]!.name}, ` : "");
  /** A column with something empty has a median of fewer rows, so then each says its own count. */
  const medianOf = ({ series: index, middles, numbers }: MarkOf<"threads">): Hit => {
    const [first = 0, ...others] = numbers.filter((rows) => rows > 0);
    return others.every((rows) => rows === first)
      ? hitOf(index, middles, `${nameOf(index)}median of ${countWords(first, "row")}`)
      : hitOf(index, middles, `${nameOf(index)}median`, (i) => ` (${countWords(numbers[i]!, "row")})`);
  };
  return {
    width, height, right: width, top: TOP, bottom, lines: [], labels, shapes, reach: NEAR,
    // The medians first, because they say most.
    hits: () => [
      ...marks.filter(({ middles }) => !isAlone(middles)).map(medianOf),
      ...marks.flatMap(({ series: index, lines }) => lines.map((values) => hitOf(index, values, `${nameOf(index)}one row`))),
    ],
    newest: () => [{ name: "", value: countWords(marks.reduce((sum, { rows }) => sum + rows, 0), "row") }],
  };
}

/** How far a place is from a line over these spots. */
export function farOf(spots: Spot[]): (x: number, y: number) => number {
  return (x, y) => {
    let best = Infinity;
    spots.forEach((from, i) => {
      const to = spots[i + 1] ?? from;
      const [wide, high] = [to.x - from.x, to.y - from.y];
      const long = wide ** 2 + high ** 2;
      const share = long === 0 ? 0 : Math.max(0, Math.min(1, ((x - from.x) * wide + (y - from.y) * high) / long));
      best = Math.min(best, Math.hypot(from.x + share * wide - x, from.y + share * high - y));
    });
    return best;
  };
}
