// What a card and a wire are, how large a card is and where its connection points lie.
// Knows nothing of the page.

import { isChanged, NO_VALUE, shownOf, type Knob } from "../knobs/knobs.ts";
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
  /** What can be changed about it without its code. */
  knobs: readonly Knob[];
  /** Whether it shows them. If not, one line says how many there are. */
  isOpen?: boolean;
  look: Look | null;
  foot: Foot;
  /** What stands above it, in a frame around it. */
  mark?: string;
  /** Its step has a mistake, so nobody knows its grade. */
  isWrong?: boolean;
  /** Nothing leads into data. */
  isData?: boolean;
  /** Of a chart. What is on it is drawn by the page, so only it knows how large that is. */
  chart?: Size;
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

/** Whether a wire fades, so that those of the chosen card stand out. One that was clicked never does. */
export const isCalm = (wire: Wire, chosen: string | null, picked: Wire | null): boolean =>
  chosen !== null && wire !== picked && wire.from !== chosen && wire.to !== chosen;

// All of these are whole squares, so connection points lie on grid lines.
const FIRST_POINT = 3 * SQUARE;
const BELOW_POINTS = SQUARE;
const VALUE = 2 * SQUARE;
const PICTURE = 4 * SQUARE;
const NARROWEST = 6 * SQUARE;
const WIDEST = 13 * SQUARE;
const NARROWEST_PICTURE = 9 * SQUARE;
const WIDEST_KNOBS = 15 * SQUARE;

/** A value that can be changed, and the air between two of them. */
export const KNOB = 30;
export const BETWEEN_KNOBS = 5;
/** The line that says how many more there are. */
export const MORE = 20;
/** Above the first and below the last, at least. */
const ABOVE_KNOBS = 2;
const UNDER_KNOBS = 10;
/** The line that opens and folds them, and the air above it. */
const FOLD = 30;
const ABOVE_FOLD = 2 * SQUARE - FOLD;
/** The sign in front of that line, and the air around the words. */
const IN_FOLD = 26;
/** Beside them, on a card. */
export const BESIDE_KNOBS = 10;
/** Around the name in one of them. */
const IN_KNOB = 18;

/** The width of a character in each line, about. What is longer is cut with a sign. */
const OF_HEAD = 7.5;
const OF_KIND = 6.8;
const OF_POINT = 7.6;
const OF_GROWTH = 7.6;
/** Of a single value: a digit, and what stands between them. */
const OF_DIGIT = 11.2;
const OF_POINT_IN_NUMBER = 6.4;
/** So much more room a number gets than it needs, or it would look squeezed in. */
const AIR = 1.25;
/** Between two texts in one line. */
const BETWEEN = 8;
const SIDES = 22;

/** The room that is always there in the last line for how the step stands, in characters. */
const STANDS = "not run yet".length;

const isNumber = (value: string) => /^-?[\d,]+(\.\d+)?$/.test(value);
const wideOfValue = (value: string) =>
  [...value].reduce((wide, letter) => wide + (/[.,-]/.test(letter) ? OF_POINT_IN_NUMBER : OF_DIGIT), 0);

/** Whether a line may be longer than there is room for. */
export const isLong = {
  head: (characters: number, width: number) => characters * OF_HEAD > width - SIDES,
  kind: (characters: number, width: number) => characters * OF_KIND > width - SIDES,
  point: (characters: number, width: number) => characters * OF_POINT > width - SIDES,
};

export const isLongValue = (value: string, width: number) => wideOfValue(value) > width - SIDES;

export function sizeOf(card: Card): Size {
  if (card.chart) return card.chart;
  const head = card.name.length + (card.grade === null ? 0 : card.grade.word.length + 2);
  const points = [...card.inputs, ...card.results];
  const longest = Math.max(
    head * OF_HEAD,
    card.kind.length * OF_KIND + (card.growth ? card.growth.length * OF_GROWTH + BETWEEN : 0),
    (card.work ? STANDS + card.work.text.length : 0) * OF_KIND + BETWEEN,
    ...points.map((point) => point.name.length * OF_POINT),
  );
  const isPicture = card.look !== null && "picture" in card.look;
  // So that hardly any number is cut. A text can be of any length.
  const value = card.look !== null && "value" in card.look && isNumber(card.look.value) ? card.look.value : "";
  const whole = (length: number) => Math.ceil(length / SQUARE) * SQUARE;
  const wide = Math.min(WIDEST, whole(Math.max(longest, value === "" ? 0 : AIR * wideOfValue(value) + BETWEEN) + SIDES));
  const knobs = shownOf(card.knobs).shown.map((knob) => knob.name.length * OF_POINT + IN_KNOB + widthOfKnob(knob));
  // The same when they do not show, so that no card beside it moves when it opens.
  const wideOfKnobs = Math.min(WIDEST_KNOBS, whole(Math.max(0, ...knobs) + (knobs.length && 2 * BESIDE_KNOBS)));
  const words = card.knobs.length > 0 ? `${foldWords(card.knobs)}${changedWords(card.knobs.length)}`.length : 0;
  const wideOfFold = words && whole(words * OF_KIND + IN_FOLD + SIDES);
  return {
    width: Math.max(isPicture ? NARROWEST_PICTURE : NARROWEST, wide, wideOfKnobs, wideOfFold),
    height: FIRST_POINT + points.length * SQUARE + heightOfKnobs(card) + heightOfLook(card.look) + BELOW_POINTS,
  };
}

/** The words on a card far away: how large they may be. */
export type Simple = { name: number; title: number; word: number; least: number };

/** What a card says of a step with a mistake, far away. */
export const HAS_MISTAKE = "has a mistake";

/** The width of a strong and of a plain letter, about, for each pixel of its size. */
const STRONG = 0.6;
const PLAIN = 0.56;
/** From one line to the next there, as in `world.css`. */
const SIMPLE_LINE = 1.1;
/** Beside these words. */
const BESIDE_SIMPLE = 8;

/** How large the name and the word below it are far away, as large as fits. The title of a chart is
 * its name. `isLong` is whether the name has to be cut all the same. */
export function simpleOf(card: Card, most: Simple): { name: number; word: number; isLong: boolean } {
  const { width, height } = sizeOf(card);
  const room = width - 2 * BESIDE_SIMPLE;
  const letters = STRONG * (card.chart ? card.kind : card.name).length;
  const name = Math.max(most.least, Math.min(card.chart ? most.title : most.name, Math.floor(room / letters)));
  const said = card.isWrong ? HAS_MISTAKE : (card.grade?.word ?? "");
  const word = Math.min(most.word, Math.floor(room / (PLAIN * Math.max(1, said.length))));
  // On two lines, those words are larger.
  const below = (height - BESIDE_SIMPLE / 2) / SIMPLE_LINE - name;
  return { name, word: card.isWrong ? Math.max(word, Math.min(most.word, Math.floor(below / 2))) : word, isLong: name * letters > room };
}

/** How wide the part with the value is. It has room for a few more digits, so that the card does
 * not change with every click. */
export function widthOfKnob({ takes, value, options }: Knob): number {
  const wide = (text: string) => Math.ceil(text.length * OF_POINT);
  const own = wide(value ?? NO_VALUE);
  switch (takes) {
    case "whole":
    case "number":
      return 44 + Math.min(100, Math.max(40, own + 8));
    case "text":
      return Math.min(140, Math.max(60, own + 10));
    case "switch":
      return value === null ? 85 : 56;
    case "one_of":
      return Math.min(140, Math.max(own, ...options!.map(wide)) + 28);
  }
}

/** What the line says that opens and folds them. */
export const foldWords = (knobs: readonly Knob[]): string =>
  `${knobs.length} ${knobs.length === 1 ? "setting" : "settings"}`;
export const changedWords = (many: number): string => (many === 0 ? "" : `${many} changed`);

type Middle = Pick<Card, "inputs" | "results" | "knobs" | "isOpen">;

/** The part of a card with what can be changed. */
export function heightOfKnobs(card: Pick<Card, "knobs" | "isOpen">): number {
  return card.knobs.length === 0 ? 0 : ABOVE_FOLD + FOLD + heightOfOpen(card);
}

function heightOfOpen({ knobs, isOpen }: Pick<Card, "knobs" | "isOpen">): number {
  if (!isOpen) return 0;
  return Math.ceil((ABOVE_KNOBS + heightOfLines(knobs) + UNDER_KNOBS) / SQUARE) * SQUARE;
}

export function heightOfLines(knobs: readonly Knob[]): number {
  const { shown, more } = shownOf(knobs);
  return shown.length * (KNOB + BETWEEN_KNOBS) - BETWEEN_KNOBS + (more > 0 ? MORE : 0);
}

/** Where the line that opens them is, below the top of the card. */
export function foldOf(card: Middle): { top: number; height: number } | null {
  if (card.knobs.length === 0) return null;
  const points = card.inputs.length + card.results.length;
  // As far below the last connection point as the last line of a card without them.
  return { top: FIRST_POINT + (points + 1) * SQUARE - FOOT + ABOVE_FOLD, height: FOLD };
}

/** Where the first one is, below the top of the card. */
export function topOfKnobs(card: Middle): number {
  const { top, height } = foldOf(card)!;
  const air = heightOfOpen({ ...card, isOpen: true }) - heightOfLines(card.knobs);
  return top + height + ABOVE_KNOBS + Math.floor((air - ABOVE_KNOBS - UNDER_KNOBS) / 2);
}

/** An arrow, a tick or the sign of a menu in the line of a value, or whether the card is open, and
 * its corner in the card. */
export type Sign = { is: "less" | "greater" | "hide" | "tick" | "open" | "folded"; isChanged: boolean; x: number; y: number };

/** The side of a sign, and of what one clicks to have less or more. */
export const SIGN = 11;
const ARROW = 22;

/** Where the signs of all lines are, because a card has one drawing for all of them. They are
 * at the same place as those of the real fields. */
export function signsOf(card: Card): Sign[] {
  const { width } = sizeOf(card);
  const right = width - BESIDE_KNOBS - 2;
  const fold = foldOf(card);
  if (!fold) return [];
  const sign: Sign = { is: card.isOpen ? "open" : "folded", isChanged: false, x: 11, y: fold.top + (fold.height + 1 - SIGN) / 2 };
  if (!card.isOpen) return [sign];
  const first = topOfKnobs(card);
  return [sign, ...shownOf(card.knobs).shown.flatMap((knob, i): Sign[] => {
    const y = first + i * (KNOB + BETWEEN_KNOBS) + (KNOB - SIGN) / 2;
    const sign = (is: Sign["is"], x: number) => ({ is, isChanged: isChanged(knob), x, y });
    const side = (ARROW - SIGN) / 2;
    switch (knob.takes) {
      case "whole":
      case "number":
        return [sign("less", right - widthOfKnob(knob) + side), sign("greater", right - ARROW + side)];
      case "one_of":
        return [sign("hide", right - 6 - SIGN)];
      case "switch":
        return knob.value === "true" ? [sign("tick", right - 8 - SIGN)] : [];
      case "text":
        return [];
    }
  })];
}

/** Whether the name or the value of a line may be longer than there is room for. */
export function isLongKnob(card: Card, knob: Knob): { name: boolean; value: boolean } {
  const wide = widthOfKnob(knob);
  const beside = { whole: 50, number: 50, text: 6, one_of: 26, switch: 0 }[knob.takes];
  const isLonger = (text: string, room: number) => text.length * OF_POINT > room;
  return {
    name: isLonger(knob.name, sizeOf(card).width - 2 * BESIDE_KNOBS - IN_KNOB - wide),
    value: isLonger(knob.value ?? NO_VALUE, wide - beside),
  };
}

/** The last line of a card, with its edge. */
const FOOT = 27;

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

/** The only connection point of a chart, below its top. */
export const CHART_POINT = SQUARE;

/** Where a wire ends. If the card has no such input, at its top. */
export function inputPoint(card: Card, at: Point, input: string | null): Point {
  const index = card.inputs.findIndex((port) => port.name === input);
  return { x: at.x, y: at.y + (index < 0 ? CHART_POINT : heightOf(index)) };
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

/** A point that a wire goes through. */
export type Stop = Point & {
  /** How much farther to the right the wire bends on its way from here to the next point. */
  lean?: number;
};

/** The two points that pull a wire on its way between two others. */
export function pullsOf(from: Stop, to: Point): [Point, Point] {
  const [bend, lean] = [bendOf(from, to), from.lean ?? 0];
  return [{ x: from.x + bend + lean, y: from.y }, { x: to.x - bend + lean, y: to.y }];
}

/** How large the arrow in the middle of a wire is. */
export type ArrowSize = { length: number; width: number };

/** The way of a wire through these points, with an arrow in its middle, for the `d` of a
 * path. */
export function wayOf(points: readonly Stop[], { length, width }: ArrowSize): string {
  const ways = points.slice(1).map((to, i) => {
    const from = points[i]!;
    const [first, second] = pullsOf(from, to);
    return `C${first.x} ${first.y} ${second.x} ${second.y} ${to.x} ${to.y}`;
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

const middlePart = (points: readonly Stop[]): [Stop, Point] => {
  const middle = Math.floor(points.length / 2);
  return [points[middle - 1]!, points[middle]!];
};

/** Both halves of a part are the same, so its middle is in the middle of its ends. Of what
 * pulls it aside, three quarters arrive there. */
export const middleOf = (points: readonly Stop[]): Point => {
  const [from, to] = middlePart(points);
  return { x: (from.x + to.x) / 2 + (from.lean ?? 0) * 0.75, y: (from.y + to.y) / 2 };
};

const round = (value: number) => Math.round(value * 100) / 100 + 0;
