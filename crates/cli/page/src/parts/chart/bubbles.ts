// Circles with an area for an amount. Their names stand beside them where there is room.

import { cssOf } from "./colours.ts";
import type { Bubble, MarkOf, Paint } from "./figure.ts";
import { wideOf } from "./letters.ts";
import type { Scale } from "./paths.ts";
import { type Box, type Hit, type Label, type Shape, type Spot } from "./plot.ts";
import { circlePath } from "./signs.ts";

/** Half as wide as the largest circle, and as one for nothing, which one still has to find. */
const LARGEST = 18;
const SMALLEST = 2;
/** Between a circle and its name, and how high that is. */
const BESIDE = 5;
const TALL = 14;

export type Circle = Bubble & { series: number; sizeName: string; r: number };

/** From the largest to the smallest one, so that no small one is hidden. */
export function circlesOf(marks: MarkOf<"bubbles">[]): Circle[] {
  const all = marks.flatMap(({ series, bubbles, size }) => bubbles.map((one) => ({ ...one, series, sizeName: size })));
  const largest = all.reduce((most, { size }) => Math.max(most, size), 0);
  // The area is the amount, so half the width is its root.
  return all.map((one) => ({ ...one, r: largest > 0 ? Math.max(SMALLEST, LARGEST * Math.sqrt(one.size / largest)) : SMALLEST }))
    .sort((one, other) => other.r - one.r);
}

type Drawn = { xOf: Scale; yOf: Scale; paintOf: (series: number, at: number) => Paint };

export function circleShapes(circles: Circle[], { xOf, yOf, paintOf }: Drawn): Shape[] {
  const byColour = Map.groupBy(circles, ({ series, at }) => cssOf(paintOf(series, at)));
  return [...byColour].map(([colour, own]) => ({ is: "bubbles", colour, path: own.map(({ at, value, r }) => circlePath({ x: xOf(at), y: yOf(value) }, r)).join("") }));
}

/** The names of those that have room for one, the largest first. */
export function circleNames(circles: Circle[], { xOf, yOf }: Drawn, room: Box): Label[] {
  const spots = circles.map(({ at, value, r }) => ({ x: xOf(at), y: yOf(value), r }));
  const taken: Box[] = [];
  return circles.flatMap(({ name }, i): Label[] => {
    const { x, y, r } = spots[i]!;
    if (name === "") return [];
    const wide = wideOf(name);
    const own = (from: number): Box => ({ x: from, y: y - TALL / 2, wide, high: TALL });
    const isFree = (box: Box) =>
      box.x >= room.x && box.x + wide <= room.x + room.wide && box.y >= room.y && box.y + TALL <= room.y + room.high
      && !taken.some((other) => box.x < other.x + other.wide && other.x < box.x + wide && box.y < other.y + TALL && other.y < box.y + TALL)
      && !spots.some((other, j) => j !== i && isOn(other, box));
    const [right, left] = [own(x + r + BESIDE), own(x - r - BESIDE - wide)];
    const box = [right, left].find(isFree);
    if (!box) return [];
    taken.push(box);
    return [{ x: box === right ? box.x : box.x + wide, y: y + 4.5, words: name, anchor: box === right ? "start" : "end", isClear: true }];
  });
}

/** Whether a circle covers some of a box. */
function isOn({ x, y, r }: Spot & { r: number }, box: Box): boolean {
  const [near, up] = [Math.max(box.x, Math.min(x, box.x + box.wide)), Math.max(box.y, Math.min(y, box.y + box.high))];
  return (near - x) ** 2 + (up - y) ** 2 < r ** 2;
}

/** What the pointer finds: a circle that it is on, the smallest of several. */
export const circleHit = ({ at, value, r }: Circle, { xOf, yOf }: Drawn, tell: Hit["tell"]): Hit => {
  const [x, y] = [xOf(at), yOf(value)];
  return {
    area: null, at: { x, y }, tell, row: [at, value],
    on: { size: r, has: (px, py) => (px - x) ** 2 + (py - y) ** 2 <= r ** 2 },
    chosen: { is: "path", path: circlePath({ x, y }, r) },
  };
};
