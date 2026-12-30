// A map with lines of the same height, stronger for higher, and a dot at the highest place.

import { acrossOf, belowOf, placed, upOf, wordsAt } from "./axes.ts";
import { amountOn } from "./colours.ts";
import type { Chart, Hills } from "./figure.ts";
import { numberFormat, type Written } from "./format.ts";
import { widestOf, wideOf } from "./letters.ts";
import { block, spot } from "./paths.ts";
import { NOTHING, REACH, type Hit, type Label, type Plot, type Shape, type Spot } from "./plot.ts";
import { round } from "./signs.ts";
import { numberWords, valueWords } from "./words.ts";

const TOP = 10;
const BELOW = 22;
/** A map needs more room than bars, so it is higher than other charts. */
const HIGHER = 1.28;
const THIN = 0.9;
const DOT = 4.5;
/** Where the numbers of the lines stand, seen from the highest place: to the lower left. */
const TOWARDS = (142 / 180) * Math.PI;
/** At least so far from each other, in pixels. */
const APART = 14;
const DARK = "var(--colours-card)";

export function hillsOf({ across, up, finish = {} }: Chart, mark: Hills, width: number, height: number): Plot | string {
  const { hills, ground, values, top, ramp } = mark;
  if (across.is === "words" || up.is !== "number" || hills.length === 0 || values[top] == null) return NOTHING;
  height = finish.height ?? Math.round(height * HIGHER);
  const written: Written = finish.format ? numberFormat(finish.format) : numberWords;
  const [low, high] = [up.from ?? mark.up[0]!, up.to ?? mark.up.at(-1)!];
  // The map ends where the last place is, and not at the next round number.
  const { ticks, words } = upOf({ ...up, from: low, to: high }, mark.up, false, false);
  const right = width - widestOf(words) - 10;
  const bottom = height - BELOW;
  const { xOf, from, to, slot } = acrossOf(across, mark.across, right, [], 1, [], 0);
  const yOf = placed(up.is_log, low, high, bottom, TOP);
  const pathOf = (points: [number, number][]) => `M${points.map(([x, y]) => spot(xOf(x), yOf(y))).join("L")}`;
  const ringsOf = (rings: [number, number][][]) => rings.map((ring) => `${pathOf(ring)}Z`).join("");
  const step = hills.length > 1 ? hills[1]!.level - hills[0]!.level : 1;
  // With only one line, there still are two colours.
  const colours = ramp.from < ramp.to ? ramp : { ...ramp, from: ramp.from - step, to: ramp.to + step };
  /** Of what is over so many lines. Its number is in the middle to the next one. */
  const paintOf = (over: number) => amountOn(colours, finish.amounts, over < hills.length ? hills[over]!.level - (over === 0 ? step : step / 2) : hills.at(-1)!.level + step);
  const placeOf = wordsAt(across, mark.across);
  const wide = mark.across.length;
  const spotOf = (i: number): Spot => ({ x: xOf(mark.across[i % wide]!), y: yOf(mark.up[Math.floor(i / wide)]!) });
  const isIn = ({ x, y }: Spot) => x >= -1 && x <= right + 1 && y >= TOP - 1 && y <= bottom + 1;
  const best = spotOf(top);
  const highest = written(values[top]);
  const isLeft = best.x + DOT + 5 + wideOf(highest) * 1.2 > right;
  // Every second one is enough to know the others, and the last one is most important.
  const named = hills.filter((_, i) => (hills.length - 1 - i) % (hills.length > 5 ? 2 : 1) === 0);
  const labels: Label[] = [];
  /** The line stops around its number, as on a printed map. So no other colour is below it. */
  const under: Shape[] = [];
  for (const { level, lines } of named.toReversed()) {
    const at = placeFor(lines.map((line) => line.map(([x, y]) => ({ x: xOf(x), y: yOf(y) }))), best);
    const words = written(level);
    const half = wideOf(words) / 2;
    const isFree = at && at.x - half > 2 && at.x + half < right - 2 && at.y > TOP + 8 && at.y < bottom - 6
      && [...labels, best].every((other) => Math.hypot(other.x - at.x, other.y - at.y) >= APART);
    if (!isFree) continue;
    const { fill, ink } = paintOf(hills.findIndex((hill) => hill.level === level) + 1);
    under.push({ is: "bars", colour: fill, path: block({ x: at.x - half - 3, y: at.y - 7, wide: 2 * half + 6, high: 14 }) });
    labels.push({ x: at.x, y: at.y + 4.5, words, anchor: "middle", ink, isCalm: true });
  }
  return {
    width, height, right, top: TOP, bottom, lines: [], reach: REACH.dot, window: { x: 0, y: TOP, wide: right, high: bottom - TOP },
    ...(finish.opacity !== undefined && { opacity: finish.opacity }),
    shapes: [
      { is: "bars", colour: paintOf(0).fill, path: ringsOf(ground) },
      ...hills.flatMap(({ edges, lines }, i): Shape[] => [
        { is: "bars", colour: paintOf(i + 1).fill, path: ringsOf(edges) },
        { is: "line", colour: DARK, thick: THIN, path: lines.map(pathOf).join("") },
      ]),
      ...under,
      { is: "signs", colour: "var(--colours-text)", path: round(DOT)(best) },
    ],
    labels: [
      ...labels,
      ...(isIn(best) ? [{ x: best.x + (isLeft ? -1 : 1) * (DOT + 5), y: best.y + 4.5, words: highest, anchor: isLeft ? "end" : "start", ink: paintOf(hills.length).ink } as const] : []),
      ...ticks.map((tick, i): Label => ({ x: width, y: yOf(tick) + 4.5, words: words[i]!, anchor: "end" })),
      ...belowOf(across, mark.across, { from, to, slot, right, y: bottom + BELOW - 4 }, xOf, placeOf),
    ],
    hits: () => values.flatMap((value, i): Hit[] => {
      const at = spotOf(i);
      if (value === null || !isIn(at)) return [];
      const x = placeOf(mark.across[i % wide]!, true);
      return [{
        area: null, at, chosen: { is: "dot", colour: "var(--colours-main)" },
        tell: () => ({
          head: across.is === "number" && across.name ? `${across.name} ${x}` : x,
          rows: [{ name: up.name ?? "", words: valueWords(mark.up[Math.floor(i / wide)]!) }, { name: ramp.name, words: written(value) }],
        }),
      }];
    }),
    newest: () => [],
  };
}

/** Of the longest line, the place that is to the lower left of the highest one. */
function placeFor(lines: Spot[][], from: Spot): Spot | undefined {
  const longest = lines.reduce<Spot[]>((one, other) => (other.length > one.length ? other : one), []);
  const farOf = ({ x, y }: Spot) => {
    const turn = Math.abs(Math.atan2(y - from.y, x - from.x) - TOWARDS);
    return Math.min(turn, 2 * Math.PI - turn);
  };
  return longest.reduce<Spot | undefined>((one, other) => (one === undefined || farOf(other) < farOf(one) ? other : one), undefined);
}
