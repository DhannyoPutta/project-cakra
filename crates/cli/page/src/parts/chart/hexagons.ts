// Hexagons over very many points, each with a colour for how many are in it.

import { amountOn } from "./colours.ts";
import type { Amounts, Hexagon, MarkOf, Said } from "./figure.ts";
import { spot, type Scale } from "./paths.ts";
import type { Hit, Shape } from "./plot.ts";

/** If all points are at one place, it still has to be seen. Half of it, in pixels. */
const SMALLEST = 4;

const finite = (value: number) => Math.max(-Number.MAX_VALUE, Math.min(Number.MAX_VALUE, value));

type Hexagons = MarkOf<"hexagons">;

/** How far the values of one go. Its upper and lower corners are farther away than half a step,
 * because the next row stands between them. */
export const heightOf = ({ value }: Hexagon, high: number): [number, number] => [finite(value - high / 3), finite(value + high / 3)];
export const widthOf = ({ at }: Hexagon, wide: number): [number, number] => [finite(at - wide / 2), finite(at + wide / 2)];

type Place = { left: number; right: number; top: number; bottom: number };

function placeOf(one: Hexagon, { wide, high }: Hexagons, xOf: Scale, yOf: Scale): Place {
  const [left, right] = widthOf(one, wide).map(xOf) as [number, number];
  const [bottom, top] = heightOf(one, high).map(yOf) as [number, number];
  const [x, y] = [(left + right) / 2, (top + bottom) / 2];
  const [across, up] = [Math.max(SMALLEST, (right - left) / 2), Math.max(SMALLEST, (bottom - top) / 2)];
  return { left: x - across, right: x + across, top: y - up, bottom: y + up };
}

function pathOf({ left, right, top, bottom }: Place): string {
  const [x, quarter] = [(left + right) / 2, (bottom - top) / 4];
  return `M${[spot(x, top), spot(right, top + quarter), spot(right, bottom - quarter), spot(x, bottom), spot(left, bottom - quarter), spot(left, top + quarter)].join("L")}Z`;
}

export function hexagonShapes(mark: Hexagons, amounts: Amounts | undefined, xOf: Scale, yOf: Scale): Shape[] {
  const byColour = Map.groupBy(mark.hexagons, ({ rows }) => amountOn(mark.ramp, amounts, rows).fill);
  return [...byColour].map(([colour, own]) => ({ is: "hexagons", colour, path: own.map((one) => pathOf(placeOf(one, mark, xOf, yOf))).join("") }));
}

export function hexagonHit(one: Hexagon, mark: Hexagons, xOf: Scale, yOf: Scale, tell: Hit["tell"]): Hit {
  const place = placeOf(one, mark, xOf, yOf);
  const { left, right, top, bottom } = place;
  const at = { x: (left + right) / 2, y: (top + bottom) / 2 };
  const [across, up] = [right - at.x, bottom - at.y];
  // From half of its height at the sides to all of it in the middle.
  const has = (x: number, y: number) => Math.abs(x - at.x) <= across && Math.abs(y - at.y) <= up * (1 - Math.abs(x - at.x) / across / 2);
  return { area: null, at, tell, on: { size: across, has }, chosen: { is: "around", path: pathOf(place) } };
}

/** The middle of one, as exact as it matters for steps of this size. */
export function middleOf(value: number, step: number): number {
  const digits = Math.max(0, Math.min(15, 1 - Math.floor(Math.log10(step))));
  return Number(value.toFixed(digits));
}

/** How many rows it has, and out of how many. */
export const ofAll = (rows: number, all: number): Said => ({ name: "Rows", value: { count: rows, all, of: "all" } });
