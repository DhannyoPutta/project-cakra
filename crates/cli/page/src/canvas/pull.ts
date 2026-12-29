// Pulling a wire out of a card: where one can take hold of it, where it may end, and which wire
// is under the pointer. Knows nothing of the page.

import { pullsOf, resultPoint, type Card, type Stop, type Wire } from "./cards.ts";
import type { Box, Point } from "./grid.ts";

/** The result that a wire comes from. */
export type Start = { step: string; result: string };

/** How far beside a connection point one can press and still mean it, in pixels of the window. */
export const REACH = 11;

/** Half of what is between two connection points, so that each has its own place. */
const MOST = 10;

/** The result whose connection point is there. The last card lies on top. */
export function startAt(
  at: Point,
  cards: ReadonlyMap<string, Card>,
  boxes: ReadonlyMap<string, Box>,
  zoom: number,
): Start | null {
  const reach = Math.min(MOST, REACH / zoom);
  const near = (one: Point) => Math.max(Math.abs(one.x - at.x), Math.abs(one.y - at.y)) <= reach;
  for (const [step, card] of [...cards].reverse()) {
    const box = boxes.get(step);
    const found = box && card.results.find(({ name }) => near(resultPoint(card, box, name)));
    if (found) return { step, result: found.name };
  }
  return null;
}

/** A step, and all that it needs. A wire from it to one of these would lead in a circle. */
export function needsOf(wires: readonly Pick<Wire, "from" | "to">[], step: string): Set<string> {
  const needs = new Set([step]);
  // A set also goes through what is added on the way.
  for (const one of needs) for (const { from, to } of wires) if (to === one) needs.add(from);
  return needs;
}

/** The cards where a wire from this step cannot end. */
export function closedTo(
  step: string,
  cards: readonly Card[],
  wires: readonly Wire[],
): ReadonlySet<string> {
  const needs = needsOf(wires, step);
  return new Set(cards.filter(({ name, isData, chart }) => isData || chart || needs.has(name)).map(({ name }) => name));
}

/** Each bend is looked at in so many places. */
const PARTS = 24;

/** The nearest wire that is not farther away. `ways` are the points that each goes through. */
export function wireAt(
  at: Point,
  ways: Iterable<readonly [Wire, readonly Stop[]]>,
  reach: number,
): Wire | null {
  let best: Wire | null = null;
  let least = reach;
  for (const [wire, points] of ways) {
    const far = distanceTo(at, points);
    if (far <= least) [best, least] = [wire, far];
  }
  return best;
}

function distanceTo(at: Point, points: readonly Stop[]): number {
  let least = Infinity;
  points.slice(1).forEach((end, i) => {
    const start = points[i]!;
    const [first, second] = pullsOf(start, end);
    let before = start;
    for (let part = 1; part <= PARTS; part += 1) {
      const t = part / PARTS;
      const u = 1 - t;
      const mix = (a: number, b: number, c: number, d: number) =>
        u * u * u * a + 3 * u * u * t * b + 3 * u * t * t * c + t * t * t * d;
      const next = {
        x: mix(start.x, first.x, second.x, end.x),
        y: mix(start.y, start.y, end.y, end.y),
      };
      least = Math.min(least, toLine(at, before, next));
      before = next;
    }
  });
  return least;
}

function toLine(at: Point, from: Point, to: Point): number {
  const [x, y] = [to.x - from.x, to.y - from.y];
  const along = ((at.x - from.x) * x + (at.y - from.y) * y) / (x * x + y * y || 1);
  const part = Math.max(0, Math.min(1, along));
  return Math.hypot(at.x - from.x - part * x, at.y - from.y - part * y);
}
