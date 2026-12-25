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
  inputs: readonly Port[];
  results: readonly Port[];
  /** A single value that shows on the card. */
  look: string | null;
  foot: string;
};

export type Wire = { from: string; result: string; to: string; input: string };

// All of these are whole squares, so connection points lie on grid lines.
const FIRST_POINT = 3 * SQUARE;
const BELOW_POINTS = SQUARE;
const LOOK = 2 * SQUARE;
const NARROWEST = 6 * SQUARE;
const WIDEST = 13 * SQUARE;

/** The width of a character in each line, about. What is longer is cut with a sign. */
const OF_HEAD = 7.5;
const OF_KIND = 6.5;
const OF_POINT = 7.6;
const SIDES = 22;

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
    card.kind.length * OF_KIND,
    ...points.map((point) => point.name.length * OF_POINT),
  );
  const wide = Math.ceil((longest + SIDES) / SQUARE) * SQUARE;
  return {
    width: Math.min(WIDEST, Math.max(NARROWEST, wide)),
    height:
      FIRST_POINT + points.length * SQUARE + (card.look === null ? 0 : LOOK) + BELOW_POINTS,
  };
}

/** How far a connection point is below the top of the card. Results come after inputs. */
export const heightOf = (index: number): number => FIRST_POINT + index * SQUARE;

/** Where a wire ends. If the card has no such input, at its top. */
export function inputPoint(card: Card, at: Point, input: string): Point {
  const index = card.inputs.findIndex((port) => port.name === input);
  return { x: at.x, y: at.y + (index < 0 ? SQUARE : heightOf(index)) };
}

/** Where a wire starts. If the card has no such result, at its top. */
export function resultPoint(card: Card, at: Point, result: string): Point {
  const index = card.results.findIndex((port) => port.name === result);
  const below = index < 0 ? SQUARE : heightOf(card.inputs.length + index);
  return { x: at.x + sizeOf(card).width, y: at.y + below };
}

/** How far a wire goes straight on before it bends. */
const BEND = 30;

/** The way of a wire, for the `d` of a path. */
export function wayOf(from: Point, to: Point): string {
  // A wire that goes back makes a wider turn, or it would hide behind the cards.
  const back = Math.max(0, from.x - to.x);
  const bend = BEND + Math.min(120, back / 4);
  return `M${from.x} ${from.y}C${from.x + bend} ${from.y} ${to.x - bend} ${to.y} ${to.x} ${to.y}`;
}
