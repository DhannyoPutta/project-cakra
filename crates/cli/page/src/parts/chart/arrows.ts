// Arrows for where something goes from many places, longer and with a stronger colour for more.

import { amountOf } from "./colours.ts";
import type { Arrow, Paint } from "./figure.ts";
import { most, spot, type Scale } from "./paths.ts";
import { type Hit, type Plot, type Shape, type Spot } from "./plot.ts";
import { circlePath } from "./signs.ts";
import { numberWords, ticksIn } from "./words.ts";

/** Arrows need more height than most charts, unless somebody wants another one. */
export const TALLER = 44;
/** How long the longest one is, in pixels, and how much of the way to the next one it takes. */
const LONGEST = 30;
const SHORTEST = 9;
const FULL = 0.92;
/** One without length is a dot. */
const STILL = 2.2;
const DOT = 0.8;
/** The two lines at the tip, and how far they open. */
const TIP = 5.5;
const OPEN = 0.55;
/** So many colours, because each one is a shape. The weakest has to be seen well too. */
const COLOURS = 12;
const WEAKEST = 0.38;

const longOf = ({ right, up }: Arrow) => Math.hypot(right, up);
const LINE = 1.7;

/** Pixels for one of what they stand for, so that none covers the next one. */
export function sizeOf(arrows: Arrow[], width: number, height: number): { longest: number; high: number } {
  const longest = arrows.length === 0 ? 0 : most(arrows.map(longOf));
  const apart = Math.sqrt((width * height) / Math.max(1, arrows.length));
  return { longest, high: Math.max(SHORTEST, Math.min(LONGEST, apart * FULL)) };
}

type Size = ReturnType<typeof sizeOf>;
type Drawn = { xOf: Scale; yOf: Scale; paint: Paint };

const shareOf = (one: Arrow, { longest }: Size) => (longest > 0 ? longOf(one) / longest : 0);
const colourOf = (share: number, paint: Paint) =>
  amountOf("main", WEAKEST + (1 - WEAKEST) * (Math.ceil(share * COLOURS) / COLOURS), paint === "blue" ? undefined : paint).fill;

/** One with its middle at its place. */
function pathOf({ x, y }: Spot, right: number, up: number): string {
  const long = Math.hypot(right, up);
  if (long < STILL) return circlePath({ x, y }, DOT);
  const [from, to] = [{ x: x - right / 2, y: y + up / 2 }, { x: x + right / 2, y: y - up / 2 }];
  const [turn, tip] = [Math.atan2(-up, right), Math.min(TIP, long / 2)];
  const end = (open: number) => spot(to.x - tip * Math.cos(turn + open), to.y - tip * Math.sin(turn + open));
  return `M${spot(from.x, from.y)}L${spot(to.x, to.y)}M${end(OPEN)}L${spot(to.x, to.y)}L${end(-OPEN)}`;
}

/** Divided first, because the numbers can be as large as numbers can be. */
const drawnOf = (one: Arrow, size: Size, { xOf, yOf }: Drawn) => {
  const { longest, high } = size;
  const [right, up] = longest > 0 ? [(one.right / longest) * high, (one.up / longest) * high] : [0, 0];
  return pathOf({ x: xOf(one.at), y: yOf(one.value) }, right, up);
};

export function arrowShapes(arrows: Arrow[], size: Size, drawn: Drawn): Shape[] {
  const byColour = Map.groupBy(arrows, (one) => colourOf(shareOf(one, size), drawn.paint));
  return [...byColour].map(([colour, own]) => ({ is: "line", colour, thick: LINE, path: own.map((one) => drawnOf(one, size, drawn)).join("") }));
}

export const arrowHit = (one: Arrow, size: Size, drawn: Drawn, tell: Hit["tell"]): Hit =>
  ({ area: null, at: { x: drawn.xOf(one.at), y: drawn.yOf(one.value) }, tell, chosen: { is: "path", path: drawnOf(one, size, drawn) } });

/** How long an arrow is for a round number, to compare the others with. */
export function arrowKey(size: Size, paint: Paint, written = numberWords): Plot["key"] {
  const { longest, high } = size;
  const round = longest > 0 ? ticksIn(longest / 4, longest, 3, false).at(-1) : undefined;
  if (round === undefined) return undefined;
  const wide = (round / longest) * high;
  return { wide, path: pathOf({ x: wide / 2, y: 5 }, wide, 0), colour: colourOf(round / longest, paint), words: `is ${written(round)}` };
}
