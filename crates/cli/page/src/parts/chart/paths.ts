// The lines and boxes that a chart is drawn with, in pixels.

import { theme } from "../../theme.ts";
import type { Box, Spot } from "./plot.ts";

export type Scale = (value: number) => number;

/** Halves, because the whole way can be more than a number can be. */
export function scaleOf(low: number, high: number, from: number, to: number): Scale {
  if (low === high) return () => (from + to) / 2;
  return (value) => from + ((value / 2 - low / 2) / (high / 2 - low / 2)) * (to - from);
}

export const between = (x: number, wide: number, one: number, other: number): Box => ({
  x, wide, y: Math.min(one, other), high: Math.abs(one - other),
});

export function linePath(points: [number, number | null][], xOf: Scale, yOf: Scale): string {
  // One alone is a dot, because the ends of the line are round.
  return runsOf(points, ([, value]) => value !== null)
    .map((run) => {
      const [first, ...rest] = run.map(([at, value]) => spot(xOf(at), yOf(value!)));
      return rest.length === 0 ? `M${first}h0` : `M${[first, ...rest].join("L")}`;
    })
    .join("");
}

/** The same if each value holds until the next place. The first one comes from `start`. */
export function stepsPath(points: [number, number | null][], xOf: Scale, yOf: Scale, start = 0): string {
  const [first, ...rest] = points.map(([at, value]) => [short(xOf(at)), short(yOf(value ?? 0))]);
  return first === undefined ? "" : `M${first[0]},${short(yOf(start))}V${first[1]}${rest.map(([x, y]) => `H${x}V${y}`).join("")}`;
}

export const areaPath = (points: [number, number | null, number | null][], xOf: Scale, yOf: Scale) =>
  runsOf(points, ([, low, high]) => low !== null && high !== null)
    .map((run) => {
      const lower = run.map(([at, low]) => spot(xOf(at), yOf(low!)));
      const upper = run.toReversed().map(([at, , high]) => spot(xOf(at), yOf(high!)));
      return `M${[...lower, ...upper].join("L")}Z`;
    })
    .join("");

/** Where an area in steps has its corners: both edges hold until the next place. */
export const stairs = (points: [number, number | null, number | null][]) =>
  points.flatMap((point, i): typeof points => {
    const next = points[i + 1];
    return next && point[1] !== null ? [point, [next[0], point[1], point[2]]] : [point];
  });

/** Each is a line without length, and its round ends make it a dot. */
export const dotsPath = (spots: Spot[]) => spots.map(({ x, y }) => `M${spot(x, y)}h0`).join("");

/** The parts of a list without gaps. */
function runsOf<T>(all: T[], isThere: (one: T) => boolean): T[][] {
  const runs: T[][] = [[]];
  for (const one of all) {
    if (isThere(one)) runs.at(-1)!.push(one);
    else if (runs.at(-1)!.length > 0) runs.push([]);
  }
  return runs.filter((run) => run.length > 0);
}

/** Whether two boxes cover each other. */
export const isOn = (one: Box, other: Box) =>
  one.x < other.x + other.wide && other.x < one.x + one.wide && one.y < other.y + other.high && other.y < one.y + one.high;

const pixels = (size: string) => Number.parseFloat(size);
export const ROUND = { bar: pixels(theme.shapes.roundBar), track: pixels(theme.shapes.roundTrack) };

/** A bar with round corners, as far as there is room for them. */
export function block({ x, y, wide, high }: Box, round = ROUND.bar): string {
  const r = Math.max(0, Math.min(round, wide / 2, high / 2));
  const [w, h] = [wide - 2 * r, high - 2 * r].map(short);
  const turn = (dx: number, dy: number) => `a${short(r)},${short(r)} 0 0 1 ${short(dx)},${short(dy)}`;
  return `M${spot(x + r, y)}h${w}${turn(r, r)}v${h}${turn(-r, r)}h${-w!}${turn(-r, -r)}v${-h!}${turn(r, -r)}Z`;
}

export const cut = (words: string, most: number) => (words.length > most ? `${words.slice(0, Math.max(1, most - 1)).trimEnd()}…` : words);
export const least = (all: number[]) => all.reduce((a, b) => Math.min(a, b));
export const most = (all: number[]) => all.reduce((a, b) => Math.max(a, b));
export const short = (pixels: number) => Number(pixels.toFixed(1));
export const spot = (x: number, y: number) => `${short(x)},${short(y)}`;
