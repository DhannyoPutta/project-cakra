// Who is linked with whom: dots with lines between them. The engine says where each one stands.

import { cssOf } from "./colours.ts";
import type { Chart, Knot, MarkOf, Series, Sign } from "./figure.ts";
import { numberFormat } from "./format.ts";
import { cutTo, wideOf } from "./letters.ts";
import { most, spot } from "./paths.ts";
import { NOTHING, type Box, type Hit, type Label, type Plot, type Shape, type Spot } from "./plot.ts";
import { isHollow, sizedPath } from "./signs.ts";
import { farOf } from "./threads.ts";
import { numberWords, rowsOf } from "./words.ts";

const HEIGHT = 222;
/** Around the middles of the dots, with room for a name above them. */
const SIDE = 18;
const TOP = 26;
const BOTTOM = 14;
/** Half of a dot, from almost nothing to the most. */
const SMALL = 3.4;
const LARGER = 6.4;
/** The same for a line. */
const THIN = 0.6;
const THICKER = 3.8;
/** Beside a dot, the pointer still means it. */
const NEAR = 3;
const REACH = 6;
const LONGEST_NAME = 110;
/** The height of small letters, and how far below their place they go. */
const LETTERS = 11;
const TAILS = 3;

/** Not only the colour says which group it is. */
const SIGNS = ["dot", "square", "triangle"] as const;
export const signOf = ({ sign }: Series, index: number): Sign => sign ?? SIGNS[index % SIGNS.length]!;

export function networkOf({ up, series, finish = {} }: Chart, { knots, links }: MarkOf<"links">, width: number): Plot | string {
  if (up.is !== "words" || knots.length === 0) return NOTHING;
  const written = finish.format ? numberFormat(finish.format) : numberWords;
  const nameOf = (at: number) => up.words[at] ?? "";
  const [strongest, widest] = [most(knots.map(({ value }) => value)), Math.max(0, ...links.map(({ value }) => value))];
  const dots = new Map(knots.map((knot) => [knot.up, {
    knot, x: SIDE + knot.across * (width - 2 * SIDE), y: TOP + knot.down * (HEIGHT - TOP - BOTTOM),
    r: SMALL + LARGER * Math.sqrt(knot.value / (strongest || 1)),
  }]));
  type Dot = Spot & { knot: Knot; r: number };
  const lines = links.flatMap((link) => {
    const [from, to] = [dots.get(link.from), dots.get(link.to)];
    return from && to ? [{ link, from, to, thick: THIN + THICKER * (link.value / (widest || 1)) }] : [];
  });
  const pathOf = ({ from, to }: { from: Spot; to: Spot }) => `M${spot(from.x, from.y)}L${spot(to.x, to.y)}`;

  /** Few shapes, also of very many lines. */
  const drawnLines = (own: typeof lines, colour: string): Shape[] =>
    [...Map.groupBy(own, ({ thick }) => Math.round(thick * 5) / 5)].map(([thick, own]) => ({ is: "line", colour, thick, path: own.map(pathOf).join("") }));
  const drawnDots = (own: Dot[]): Shape[] => series.flatMap((one, i): Shape[] => {
    const path = own.filter(({ knot }) => knot.series === i).map((dot) => sizedPath(signOf(one, i), dot, dot.r)).join("");
    return path === "" ? [] : [{ is: isHollow(signOf(one, i)) ? "hollow" : "signs", colour: cssOf(one.colour), path }];
  });
  /** The names of these, where they are free of each other and of all dots. The first ones have the
   * first choice. */
  const named = (own: Dot[]): Label[] => {
    const taken: Box[] = own.map(({ x, y, r }) => ({ x: x - r, y: y - r, wide: 2 * r, high: 2 * r }));
    return own.flatMap(({ knot, x, y, r }): Label[] => {
      const words = cutTo(nameOf(knot.up), LONGEST_NAME);
      const wide = wideOf(words);
      const beside = y + LETTERS / 2 - 1;
      const places = [
        { x, y: y - r - 4, anchor: "middle", left: x - wide / 2 },
        { x, y: y + r + LETTERS + 2, anchor: "middle", left: x - wide / 2 },
        { x: x + r + 4, y: beside, anchor: "start", left: x + r + 4 },
        { x: x - r - 4, y: beside, anchor: "end", left: x - r - 4 - wide },
      ] as const;
      for (const { left, ...place } of places) {
        const box = { x: left, y: place.y - LETTERS, wide, high: LETTERS + TAILS };
        if (left < 0 || left + wide > width || box.y < 0 || box.y + box.high > HEIGHT) continue;
        // Its own dot is beside it.
        if (taken.some((other) => isOn(box, other))) continue;
        taken.push(box);
        return [{ ...place, words, isClear: true, isOver: true }];
      }
      return [];
    });
  };
  const all = [...dots.values()].sort((one, other) => other.knot.value - one.knot.value);

  const friendsOf = (dot: Dot): Dot[] => lines.flatMap(({ from, to }) => (from === dot ? [to] : to === dot ? [from] : []));
  const lit = (dot: Dot): Hit["chosen"] => {
    const own = lines.filter(({ from, to }) => from === dot || to === dot);
    const friends = friendsOf(dot).sort((one, other) => other.knot.value - one.knot.value);
    return { is: "lit", shapes: [...drawnLines(own, "var(--colours-soft)"), ...drawnDots([dot, ...friends]), { is: "hollow", colour: "var(--colours-onDark)", path: sizedPath(signOf(series[dot.knot.series]!, dot.knot.series), dot, dot.r) }], labels: named([dot, ...friends]) };
  };
  return {
    width, height: HEIGHT, right: width, top: 0, bottom: HEIGHT, lines: [], reach: REACH, newest: () => [],
    labels: named(all), shapes: [...drawnLines(lines, "var(--colours-wire)"), ...drawnDots(all)],
    // First everybody, those with the most at the beginning, and then what is between them.
    hits: () => [
      ...all.map((dot): Hit => ({
        area: null, at: dot, on: { size: dot.r, has: (x, y) => Math.hypot(x - dot.x, y - dot.y) <= dot.r + NEAR },
        // Only worked out for the one that is chosen.
        get chosen() { return lit(dot); },
        get isBelow() { return friendsOf(dot).filter(({ y }) => y < dot.y).length * 2 > friendsOf(dot).length; },
        tell: () => ({ head: nameOf(dot.knot.up) + (series.length > 1 ? `, ${series[dot.knot.series]!.name}` : ""), rows: dot.knot.said.flatMap((said) => rowsOf(said, written)) }),
      })),
      ...lines.map((line): Hit => ({
        area: null, far: farOf([line.from, line.to]), at: { x: (line.from.x + line.to.x) / 2, y: (line.from.y + line.to.y) / 2 },
        chosen: { is: "path", path: pathOf(line) },
        tell: () => ({ head: `${nameOf(line.link.from)} and ${nameOf(line.link.to)}`, rows: line.link.said.flatMap((said) => rowsOf(said, written)) }),
      })),
    ],
  };
}

const isOn = (one: Box, other: Box) =>
  one.x < other.x + other.wide && other.x < one.x + one.wide && one.y < other.y + other.high && other.y < one.y + one.high;
