// The way of a wire around the cards that stand between its ends. Knows nothing of the page.

import { bendOf } from "./cards.ts";
import type { Box, Point } from "./grid.ts";

/** A level stretch in the middle of a wire, above or below what is in its way. */
export type Detour = { left: number; right: number; y: number };

/** Half a square, so the wire goes through the middle of the air between two cards. */
const AIR = 10;
/** A wire is looked at once in so many pixels. No card is that small. */
const LOOK = 12;
/** After so many cards more in the way, a straight wire is easier to follow. */
const MOST = 12;

/** `others` are all cards but the two that the wire connects. Nothing if the way is free. */
export function detourOf(from: Point, to: Point, others: readonly Box[]): Detour | null {
  // A wire that goes back makes a turn anyway.
  if (to.x <= from.x) return null;
  const near = others.filter(({ x, width }) => x < to.x && x + width > from.x);
  const inWay = hits([from, to], near);
  if (inWay.length === 0) return null;
  const middle = (from.y + to.y) / 2;
  const ways = [-1, 1].flatMap((side) => {
    const way = goAround(from, to, near, inWay, side);
    return way ? [way] : [];
  });
  ways.sort((a, b) => Math.abs(a.y - middle) - Math.abs(b.y - middle));
  return ways[0] ?? null;
}

function goAround(from: Point, to: Point, near: readonly Box[], first: Box[], side: number) {
  const group = new Set(first);
  for (let tries = 0; tries < MOST; tries += 1) {
    const all = [...group];
    const way: Detour = {
      left: Math.min(...all.map(({ x }) => x)) - AIR,
      right: Math.max(...all.map(({ x, width }) => x + width)) + AIR,
      y: side < 0
        ? Math.min(...all.map(({ y }) => y)) - AIR
        : Math.max(...all.map(({ y, height }) => y + height)) + AIR,
    };
    const more = hits(pointsOf(from, to, way), near).filter((box) => !group.has(box));
    // One that is still in the way is one that the wire cannot get around on this side.
    if (more.length === 0) return hits(pointsOf(from, to, way), near).length === 0 ? way : null;
    more.forEach((box) => group.add(box));
  }
  return null;
}

/** The points that a wire goes through, always from left to right. */
export const pointsOf = (from: Point, to: Point, way: Detour | null): Point[] =>
  way === null ? [from, to] : [from, { x: way.left, y: way.y }, { x: way.right, y: way.y }, to];

function hits(points: readonly Point[], boxes: readonly Box[]): Box[] {
  const found = new Set<Box>();
  points.slice(1).forEach((end, i) => {
    const start = points[i]!;
    const [top, bottom] = [Math.min(start.y, end.y), Math.max(start.y, end.y)];
    const close = boxes.filter(({ y, height }) => y < bottom + 1 && y + height > top - 1);
    if (close.length === 0) return;
    const bend = bendOf(start, end);
    const parts = Math.ceil((Math.abs(end.x - start.x) + bottom - top) / LOOK) + 1;
    for (let part = 0; part <= parts; part += 1) {
      const t = part / parts;
      const u = 1 - t;
      const mix = (a: number, b: number, c: number, d: number) =>
        u * u * u * a + 3 * u * u * t * b + 3 * u * t * t * c + t * t * t * d;
      const x = mix(start.x, start.x + bend, end.x - bend, end.x);
      const y = mix(start.y, start.y, end.y, end.y);
      for (const box of close) {
        if (x > box.x && x < box.x + box.width && y > box.y && y < box.y + box.height) found.add(box);
      }
    }
  });
  return [...found];
}
