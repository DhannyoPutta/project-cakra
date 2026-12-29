// Finds what the pointer means. Nothing of it exists while no pointer is near, so that many
// charts on one page cost nothing.

import type { Hit, Plot } from "./plot.ts";

export type Awake = {
  hits: Hit[];
  /** The number of what is there, or nothing. */
  find: (x: number, y: number) => number | null;
};

/** Beside its edge, a small bar still counts. */
const EDGE = 1;

export function wake(plot: Plot): Awake {
  const hits = plot.hits();
  const areas = hits.flatMap(({ area }, i) => (area ? [{ area, i }] : []));
  const find = (x: number, y: number) => {
    const inside = areas.find(({ area, i }) => (hits[i]!.isIn?.(x, y) ?? true) &&
      x >= area.x - EDGE && x <= area.x + area.wide + EDGE && y >= area.y - EDGE && y <= area.y + area.high + EDGE);
    if (inside) return inside.i;
    // All of them each time: for 20,000 points it takes less than a millisecond, and sorting them
    // into squares before took longer than that saved.
    let [best, far, size] = [null as number | null, plot.reach ** 2, Infinity];
    hits.forEach(({ area, at, on, far: farFrom }, i) => {
      if (area) return;
      if (on?.has(x, y) && on.size < size) [best, size] = [i, on.size];
      if (size < Infinity) return;
      const now = farFrom ? farFrom(x, y) ** 2 : (at.x - x) ** 2 + (at.y - y) ** 2;
      if (now < far) [best, far] = [i, now];
    });
    return best;
  };
  return { hits, find };
}
