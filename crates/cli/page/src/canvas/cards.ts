// What a card and a wire are, how large a card is and where its connection points lie.
// Knows nothing of the page.

import { SQUARE, type Point, type Size } from "./grid.ts";

/** The shape of a connection point. */
export type Shape = "table" | "value" | "file";

export type Port = { name: string; shape: Shape };

/** A meaning that has a colour. */
export type Tone = "light" | "medium" | "heavy" | "extreme" | "note";

export type Card = {
  name: string;
  /** What it runs in, or the file of data. */
  kind: string;
  /** How heavy it is. Data has none. */
  grade: { word: string; tone: Tone } | null;
  /** How its work grows with the data, such as O(n). */
  growth: string | null;
  /** How much it has to go through. */
  work: { text: string; isGuess: boolean } | null;
  inputs: readonly Port[];
  results: readonly Port[];
  look: Look | null;
  foot: Foot;
  /** What stands above it, in a frame around it. */
  mark?: string;
  /** Nothing leads into data. */
  isData?: boolean;
};

/** What a card shows of its result: a single value, or a picture once it is there. One from an
 * earlier run is dim. */
export type Look = ({ value: string } | { picture: string | null }) & { isOld: boolean };

/** How a card stands, with a sign and its colour. */
export type Foot = {
  mark: string;
  tone: Tone | null;
  text: string;
  /** Since when it runs. The card then counts on by itself. */
  seconds?: number;
};

export type Wire = {
  from: string;
  /** Nothing if it comes from the answer of a choice, or only says what comes first. */
  result: string | null;
  to: string;
  input: string | null;
  /** Such as the answer that it stands for. */
  label: string | null;
};

// All of these are whole squares, so connection points lie on grid lines.
const FIRST_POINT = 3 * SQUARE;
const BELOW_POINTS = SQUARE;
const VALUE = 2 * SQUARE;
const PICTURE = 4 * SQUARE;
const NARROWEST = 6 * SQUARE;
const WIDEST = 13 * SQUARE;
const NARROWEST_PICTURE = 9 * SQUARE;

/** The width of a character in each line, about. What is longer is cut with a sign. */
const OF_HEAD = 7.5;
const OF_KIND = 6.5;
const OF_POINT = 7.6;
const OF_GROWTH = 7.3;
/** Between two texts in one line. */
const BETWEEN = 8;
const SIDES = 22;

/** The room that is always there in the last line for how the step stands, in characters. */
const STANDS = "not run yet".length;

/** Whether a line may be longer than there is room for. */
export const isLong = {
  head: (characters: number, width: number) => characters * OF_HEAD > width - SIDES,
  kind: (characters: number, width: number) => characters * OF_KIND > width - SIDES,
  point: (characters: number, width: number) => characters * OF_POINT > width - SIDES,
};

export function sizeOf(card: Card): Size {
  const head = card.name.length + (card.grade === null ? 0 : card.grade.word.length + 2);
  const points = [...card.inputs, ...card.results];
  const longest = Math.max(
    head * OF_HEAD,
    card.kind.length * OF_KIND + (card.growth ? card.growth.length * OF_GROWTH + BETWEEN : 0),
    (card.work ? STANDS + card.work.text.length : 0) * OF_KIND + BETWEEN,
    ...points.map((point) => point.name.length * OF_POINT),
  );
  const isPicture = card.look !== null && "picture" in card.look;
  const wide = Math.ceil((longest + SIDES) / SQUARE) * SQUARE;
  return {
    width: Math.min(WIDEST, Math.max(isPicture ? NARROWEST_PICTURE : NARROWEST, wide)),
    height: FIRST_POINT + points.length * SQUARE + heightOfLook(card.look) + BELOW_POINTS,
  };
}

/** Whether the last line has room for the work too. If not, how the step stands matters more. */
export function hasRoom(card: Card): boolean {
  const { foot, work } = card;
  // While it runs, a sign and the time are next to it.
  const more = foot.seconds !== undefined ? "⠋  59.9 s".length : foot.mark ? 2 : 0;
  const characters = foot.text.length + more + (work?.text.length ?? 0);
  return work !== null && characters * OF_KIND + BETWEEN <= sizeOf(card).width - SIDES;
}

/** How long something took or runs, in the words of the terminal. */
export function clockOf(seconds: number): string {
  // Rounded first, so that this never says 60.0 s.
  if (seconds < 59.95) return `${seconds.toFixed(1)} s`;
  const whole = Math.max(60, Math.floor(seconds));
  if (whole < 3600) return `${Math.floor(whole / 60)} min ${whole % 60} s`;
  return `${Math.floor(whole / 3600)} h ${Math.floor((whole % 3600) / 60)} min`;
}

export const heightOfLook = (look: Look | null): number =>
  look === null ? 0 : "picture" in look ? PICTURE : VALUE;

/** How far a connection point is below the top of the card. Results come after inputs. */
export const heightOf = (index: number): number => FIRST_POINT + index * SQUARE;

/** Where a wire ends. If the card has no such input, at its top. */
export function inputPoint(card: Card, at: Point, input: string | null): Point {
  const index = card.inputs.findIndex((port) => port.name === input);
  return { x: at.x, y: at.y + (index < 0 ? SQUARE : heightOf(index)) };
}

/** Where a wire starts. If the card has no such result, at its top. */
export function resultPoint(card: Card, at: Point, result: string | null): Point {
  const index = card.results.findIndex((port) => port.name === result);
  const below = index < 0 ? SQUARE : heightOf(card.inputs.length + index);
  return { x: at.x + sizeOf(card).width, y: at.y + below };
}

/** Where a wire starts and ends. Nothing if one of its cards is not there. */
export function endsOf(
  { from, result, to, input }: Wire,
  cards: ReadonlyMap<string, Card>,
  placeOf: (name: string) => Point,
): [Point, Point] | null {
  const [start, end] = [cards.get(from), cards.get(to)];
  if (!start || !end) return null;
  return [resultPoint(start, placeOf(from), result), inputPoint(end, placeOf(to), input)];
}

/** How far a wire goes straight on before it bends. */
const BEND = 30;

/** The same for this wire. One that goes back makes a wider turn, or it would hide behind the
 * cards. */
export const bendOf = (from: Point, to: Point): number =>
  BEND + Math.min(120, Math.max(0, from.x - to.x) / 4);

/** How large the arrow in the middle of a wire is. */
export type ArrowSize = { length: number; width: number };

/** The way of a wire through these points, with an arrow in its middle, for the `d` of a
 * path. */
export function wayOf(points: readonly Point[], { length, width }: ArrowSize): string {
  const ways = points.slice(1).map((to, i) => {
    const from = points[i]!;
    const bend = bendOf(from, to);
    return `C${from.x + bend} ${from.y} ${to.x - bend} ${to.y} ${to.x} ${to.y}`;
  });
  const [from, to] = middlePart(points);
  const middle = middleOf(points);
  // Where the wire goes in its middle: `along` it and, for the two sides, across.
  const way = { x: to.x - from.x - bendOf(from, to), y: to.y - from.y };
  // A level stretch goes to the right, however short it is.
  if (points.length > 2) way.x = 1;
  const far = Math.hypot(way.x, way.y) || 1;
  const along = { x: way.x / far, y: way.y / far };
  const point = (forward: number, aside: number) => {
    const x = middle.x + forward * along.x - aside * along.y;
    const y = middle.y + forward * along.y + aside * along.x;
    return `${round(x)} ${round(y)}`;
  };
  const start = points[0]!;
  return (
    `M${start.x} ${start.y}${ways.join("")}` +
    `M${point(-length / 2, -width / 2)}L${point(length / 2, 0)}L${point(-length / 2, width / 2)}`
  );
}

const middlePart = (points: readonly Point[]): [Point, Point] => {
  const middle = Math.floor(points.length / 2);
  return [points[middle - 1]!, points[middle]!];
};

/** Both halves of a part are the same, so its middle is in the middle of its ends. */
export const middleOf = (points: readonly Point[]): Point => {
  const [from, to] = middlePart(points);
  return { x: (from.x + to.x) / 2, y: (from.y + to.y) / 2 };
};

const round = (value: number) => Math.round(value * 100) / 100 + 0;
