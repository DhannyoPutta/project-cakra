// A tree on its side: the names on the right, and what is alike meets first on the way to the left.

import { cssOf } from "./colours.ts";
import type { Chart, Join, MarkOf } from "./figure.ts";
import { numberFormat } from "./format.ts";
import { cutTo, widestOf } from "./letters.ts";
import { most, scaleOf, short, spot } from "./paths.ts";
import { NOTHING, type Hit, type Label, type Plot, type Shape, type Spot } from "./plot.ts";
import { farOf } from "./threads.ts";
import { numberWords, rowsOf, ticksIn, tickWords } from "./words.ts";

/** From one name to the next. */
const ROW = 20.5;
const TOP = 12;
/** From the last name to where the lines of the scale end, and the numbers below that. */
const END = 14;
const BELOW = 22;
/** Between the tree and the names. */
const BESIDE = 12;
const SIDE = 2;
const THICK = 2;
const NEAR = 8;

export function joinsOf({ up, marks, finish = {} }: Chart, { joins }: MarkOf<"joins">, width: number): Plot | string {
  if (up.is !== "words" || joins.length === 0) return NOTHING;
  const written = finish.format ? numberFormat(finish.format) : numberWords;
  const right = width - Math.min(width * 0.45, widestOf(up.words)) - BESIDE;
  const highest = most(joins.map(({ at }) => at));
  const xOf = highest > 0 ? scaleOf(highest, 0, SIDE, right) : () => right;
  const yOf = (at: number) => TOP + at * ROW;
  const bottom = yOf(up.words.length - 1) + END;
  const cuts = marks.filter((mark) => mark.is === "rule");
  const spotsOf = ({ branches: [one, other], at }: Join): Spot[] =>
    [{ x: xOf(one.from), y: yOf(one.up) }, { x: xOf(at), y: yOf(one.up) }, { x: xOf(at), y: yOf(other.up) }, { x: xOf(other.from), y: yOf(other.up) }];
  /** Each part in the colour of its own group, and one after the other, so that none lies on another. */
  const parts = joins.flatMap((one) => {
    const [begin, first, second, end] = spotsOf(one) as [Spot, Spot, Spot, Spot];
    return [
      { colour: one.branches[0].colour, path: `M${spot(begin.x, begin.y)}H${short(first.x)}` },
      { colour: one.branches[1].colour, path: `M${spot(end.x, end.y)}H${short(second.x)}` },
      { colour: one.colour, path: `M${spot(first.x, first.y)}V${short(second.y)}` },
    ];
  });
  const ticks = highest > 0 ? ticksIn(0, highest, Math.min(5, Math.floor(right / 45)), false) : [];
  const numbers = finish.format ? ticks.map(written) : ticks.length > 0 ? tickWords(ticks) : [];
  /** The join where the branch of a name begins. */
  const leafOf = (at: number) => joins.flatMap((join) => join.branches.map((branch) => ({ join, branch }))).find(({ branch }) => branch.from === 0 && branch.up === at);
  const [cut] = cuts;
  return {
    width, height: bottom + BELOW, right, top: SIDE, bottom, lines: [], reach: NEAR, newest: () => [],
    key: cut && { wide: 14, path: "M0,5H14", colour: "var(--colours-text)", words: cut.name, isDashed: true },
    labels: [
      ...up.words.map((name, i): Label => ({ x: right + BESIDE, y: yOf(i) + 4.5, words: cutTo(name, width - right - BESIDE), anchor: "start", isClear: true })),
      ...ticks.map((tick, i): Label => ({ x: xOf(tick), y: bottom + 18, words: numbers[i]!, anchor: xOf(tick) < 10 ? "start" : "middle" })),
    ],
    shapes: [
      ...(finish.grid === false ? [] : [{ is: "upright", colour: "", path: ticks.map((tick) => `M${short(xOf(tick))},${SIDE}V${short(bottom)}`).join("") } as Shape]),
      ...[...Map.groupBy(parts, ({ colour }) => colour)].map(([colour, own]): Shape => ({ is: "line", colour: cssOf(colour), thick: THICK, path: own.map(({ path }) => path).join("") })),
      ...cuts.map(({ at }): Shape => ({ is: "rule", path: `M${short(xOf(at))},${SIDE}V${short(bottom)}` })),
    ],
    hits: () => [
      ...joins.map((one): Hit => {
        const spots = spotsOf(one);
        const at = { x: spots[1]!.x, y: (spots[1]!.y + spots[2]!.y) / 2 };
        return {
          area: null, far: farOf(spots), at, chosen: { is: "path", path: `M${spots.map(({ x, y }) => spot(x, y)).join("L")}` },
          tell: () => ({ head: one.name, rows: one.said.flatMap((said) => rowsOf(said, written)) }),
        };
      }),
      // A long name is cut beside the tree.
      ...up.words.map((name, i): Hit => {
        const area = { x: right + BESIDE / 2, wide: width - right - BESIDE / 2, y: yOf(i) - ROW / 2, high: ROW };
        const leaf = leafOf(i);
        return {
          area, at: { x: area.x, y: area.y }, chosen: { is: "box", box: area },
          tell: () => ({ head: name, rows: leaf ? [{ name: "First meets others at", words: written(leaf.join.at) }] : [] }),
        };
      }),
    ],
  };
}
