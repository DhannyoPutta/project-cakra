// The grid of the board (D15). Cards stand on whole squares and keep one square of air
// between them. Knows nothing of the page.

/** The side of a square, in pixels at 100%. */
export const SQUARE = 20;

export type Point = { x: number; y: number };
export type Size = { width: number; height: number };
export type Box = Point & Size;

/** The nearest place where grid lines cross. */
export function snap(point: Point): Point {
  // Adding 0 turns -0 into 0.
  const near = (value: number) => Math.round(value / SQUARE) * SQUARE + 0;
  return { x: near(point.x), y: near(point.y) };
}

export const isInside = (at: Point, box: Box): boolean =>
  at.x >= box.x && at.x < box.x + box.width && at.y >= box.y && at.y < box.y + box.height;

/** Whether two boxes are closer than one square. */
export function areTooClose(one: Box, other: Box): boolean {
  return (
    one.x < other.x + other.width + SQUARE &&
    other.x < one.x + one.width + SQUARE &&
    one.y < other.y + other.height + SQUARE &&
    other.y < one.y + one.height + SQUARE
  );
}

/**
 * The free place on the grid that is nearest to the box.
 *
 * It is the place itself, or it touches the air around another card from the left, the
 * right, above or below. So only those lines have to be tried, the nearest ones first.
 */
export function freePlace(box: Box, others: readonly Box[]): Point {
  const wanted = snap(box);
  const isFree = (x: number, y: number) =>
    !others.some((other) => areTooClose({ ...box, x, y }, other));
  const lines = (at: number, size: number, sides: (other: Box) => [number, number]) => {
    const tried = new Set([at]);
    for (const other of others) {
      const [start, end] = sides(other);
      tried.add(Math.floor((start - SQUARE - size) / SQUARE) * SQUARE);
      tried.add(Math.ceil((end + SQUARE) / SQUARE) * SQUARE);
    }
    return [...tried].sort((a, b) => Math.abs(a - at) - Math.abs(b - at));
  };
  const columns = lines(wanted.x, box.width, (other) => [other.x, other.x + other.width]);
  const rows = lines(wanted.y, box.height, (other) => [other.y, other.y + other.height]);

  let best = wanted;
  let distance = Infinity;
  for (const x of columns) {
    if (Math.abs(x - wanted.x) >= distance) break;
    for (const y of rows) {
      const far = Math.hypot(x - wanted.x, y - wanted.y);
      if (far >= distance) break;
      if (isFree(x, y)) {
        best = { x, y };
        distance = far;
        break;
      }
    }
  }
  return best;
}

/** Exactly where the box is, if it may stand between the lines and nothing is too close. */
export function nearestPlace(box: Box, others: readonly Box[], isSnapping: boolean): Point {
  // Places are saved in hundredths of a square, so a touch too close is close enough.
  const { x, y, width, height } = box;
  const inner = { x: x + 0.2, y: y + 0.2, width: width - 0.4, height: height - 0.4 };
  if (isSnapping || others.some((other) => areTooClose(inner, other))) return freePlace(box, others);
  return { x: box.x, y: box.y };
}

export type Direction = "left" | "right" | "up" | "down";

const WAYS: Record<Direction, Point> = {
  left: { x: -1, y: 0 },
  right: { x: 1, y: 0 },
  up: { x: 0, y: -1 },
  down: { x: 0, y: 1 },
};

/** Goes some squares in a direction, and on past any card that is in the way. */
export function step(
  box: Box,
  direction: Direction,
  squares: number,
  others: readonly Box[],
  isSnapping = true,
): Point {
  const way = WAYS[direction];
  let { x, y } = isSnapping ? snap(box) : box;
  let left = squares;
  do {
    x += way.x * SQUARE;
    y += way.y * SQUARE;
    left -= 1;
  } while (left > 0 || others.some((other) => areTooClose({ ...box, x, y }, other)));
  return { x, y };
}

export type Line = { from: Point; to: Point };

/** The lines that show which cards a box is level with: one down and one across. */
export function levelWith(box: Box, others: readonly Box[]): Line[] {
  const lines: Line[] = [];
  const below = others.filter((other) => other.x === box.x);
  if (below.length > 0) {
    const all = [box, ...below];
    const top = Math.min(...all.map((one) => one.y));
    const bottom = Math.max(...all.map((one) => one.y + one.height));
    lines.push({ from: { x: box.x, y: top }, to: { x: box.x, y: bottom } });
  }
  const beside = others.filter((other) => other.y === box.y);
  if (beside.length > 0) {
    const all = [box, ...beside];
    const left = Math.min(...all.map((one) => one.x));
    const right = Math.max(...all.map((one) => one.x + one.width));
    lines.push({ from: { x: left, y: box.y }, to: { x: right, y: box.y } });
  }
  return lines;
}
