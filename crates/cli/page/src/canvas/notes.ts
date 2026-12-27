// Where the beginning of a story stands on the board: near its card, and on no card if there is
// room. Knows nothing of the page.

import type { Box, Size } from "./grid.ts";

/** Between a card and its story. */
const GAP = 8;

const WIDEST = 200;
const NARROWEST = 140;
/** The name and one line, or two. */
const HEIGHTS = [40, 55] as const;
/** So many letters fit into one line, for each pixel. A little less than it is. */
const PER_PIXEL = 0.165;

/** Of a story with these words. */
export function sizeOfNote(words: string, card: Size): Size {
  const width = Math.max(NARROWEST, Math.min(WIDEST, card.width));
  const isShort = words.length <= (width - 20) * PER_PIXEL;
  return { width, height: HEIGHTS[isShort ? 0 : 1] };
}

const areOver = (one: Box, other: Box) =>
  one.x < other.x + other.width && other.x < one.x + one.width && one.y < other.y + other.height && other.y < one.y + one.height;

/** Below the card, above it, or beside it. If nothing is free, below it. */
function placeOf(card: Box, size: Size, others: readonly Box[]): Box {
  const { x, y, width, height } = card;
  const below = { ...size, x, y: y + height + GAP };
  const all = [
    below,
    { ...size, x, y: y - size.height - GAP },
    { ...size, x: x + width + GAP, y },
    { ...size, x: x - size.width - GAP, y },
  ];
  return all.find((box) => !others.some((other) => areOver(box, other))) ?? below;
}

/** Where all of them stand, by the name of their card. */
export function notesOf(words: ReadonlyMap<string, string>, cards: ReadonlyMap<string, Box>): ReadonlyMap<string, Box> {
  const taken = [...cards.values()];
  const notes = new Map<string, Box>();
  for (const [name, card] of cards) {
    const own = words.get(name);
    if (own === undefined) continue;
    const box = placeOf(card, sizeOfNote(own, card), taken);
    taken.push(box);
    notes.set(name, box);
  }
  return notes;
}
