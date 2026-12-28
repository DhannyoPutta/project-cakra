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
  // As large as what counts as near, so that only the squares around the pointer matter.
  const squareOf = (x: number, y: number) => [Math.floor(x / plot.reach), Math.floor(y / plot.reach)] as const;
  const areas = hits.flatMap(({ area }, i) => (area ? [{ area, i }] : []));
  const squares = new Map<string, number[]>();
  hits.forEach(({ area, at }, i) => {
    if (area) return;
    const square = squareOf(at.x, at.y).join();
    const own = squares.get(square);
    if (own) own.push(i);
    else squares.set(square, [i]);
  });
  const find = (x: number, y: number) => {
    const inside = areas.find(({ area }) =>
      x >= area.x - EDGE && x <= area.x + area.wide + EDGE && y >= area.y - EDGE && y <= area.y + area.high + EDGE);
    if (inside) return inside.i;
    let [best, far] = [null as number | null, plot.reach ** 2];
    const [column, row] = squareOf(x, y);
    for (const dx of [-1, 0, 1]) {
      for (const dy of [-1, 0, 1]) {
        for (const i of squares.get(`${column + dx},${row + dy}`) ?? []) {
          const { at } = hits[i]!;
          const now = (at.x - x) ** 2 + (at.y - y) ** 2;
          if (now < far) [best, far] = [i, now];
        }
      }
    }
    return best;
  };
  return { hits, find };
}
