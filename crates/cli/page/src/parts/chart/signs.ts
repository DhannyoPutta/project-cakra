// The shapes that a point can have, as paths around their middle.

import type { Sign } from "./figure.ts";
import { short, spot } from "./paths.ts";
import type { Spot } from "./plot.ts";

/** Half as wide as a dot, in pixels. The others are as large to the eye. */
const HALF = 3.4;

export const circlePath = ({ x, y }: Spot, r: number) => `M${spot(x - r, y)}a${r},${r} 0 1 0 ${2 * r},0a${r},${r} 0 1 0 ${-2 * r},0Z`;
export const round = (r: number) => (at: Spot) => circlePath(at, r);

const PATHS: Record<Sign, (at: Spot) => string> = {
  dot: round(HALF),
  ring: round(HALF),
  square: ({ x, y }) => `M${spot(x - 3, y - 3)}h6v6h-6Z`,
  triangle: ({ x, y }) => `M${spot(x, y - 4)}l4,7h-8Z`,
  cross: ({ x, y }) => `M${spot(x - 3, y - 3)}l6,6M${spot(x - 3, y + 3)}l6,-6`,
};

export const signPath = (sign: Sign, spots: Spot[]) => spots.map((at) => PATHS[sign]({ x: short(at.x), y: short(at.y) })).join("");

/** Drawn as a line around it, and not filled. */
export const isHollow = (sign: Sign) => sign === "ring" || sign === "cross";
