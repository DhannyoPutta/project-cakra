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

/** The same as large as a circle with this radius. */
export function sizedPath(sign: Sign, { x, y }: Spot, r: number): string {
  // To the eye, a square is as large as a circle that is a little wider than it.
  const half = short(r * 0.9);
  switch (sign) {
    case "dot":
    case "ring": return circlePath({ x, y }, short(r));
    case "square": return `M${spot(x - half, y - half)}h${2 * half}v${2 * half}h${-2 * half}Z`;
    case "triangle": return `M${spot(x, y - 1.15 * r)}L${spot(x + 1.1 * r, y + 0.85 * r)}L${spot(x - 1.1 * r, y + 0.85 * r)}Z`;
    case "cross": return `M${spot(x - half, y - half)}L${spot(x + half, y + half)}M${spot(x - half, y + half)}L${spot(x + half, y - half)}`;
  }
}

/** Drawn as a line around it, and not filled. */
export const isHollow = (sign: Sign) => sign === "ring" || sign === "cross";
