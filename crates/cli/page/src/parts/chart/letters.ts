// How wide words are in a chart. Each computer has its own font, so the page measures them.

import { theme } from "../../theme.ts";

/** About as wide as a letter, where nothing can be measured, as in the tests without a browser. */
const LETTER = 6.6;
const MOST_KNOWN = 5000;
/** Between two words that do not belong together. */
export const APART = 12;

const known = new Map<string, number>();
let pen: CanvasRenderingContext2D | null | undefined;

function penOf(): CanvasRenderingContext2D | null {
  if (typeof document === "undefined") return null;
  const own = document.createElement("canvas").getContext("2d");
  if (own) own.font = `${theme.fonts.tag} ${theme.fonts.text}`;
  return own;
}

export function wideOf(words: string): number {
  const before = known.get(words);
  if (before !== undefined) return before;
  if (pen === undefined) pen = penOf();
  const wide = pen ? pen.measureText(words).width : words.length * LETTER;
  if (known.size >= MOST_KNOWN) known.clear();
  known.set(words, wide);
  return wide;
}

export const widestOf = (all: string[]) => all.reduce((wide, words) => Math.max(wide, wideOf(words)), 0);

/** As much of it as there is room for, and at least one letter. */
export function cutTo(words: string, room: number): string {
  if (wideOf(words) <= room) return words;
  const cut = (letters: number) => `${words.slice(0, letters).trimEnd()}…`;
  let [fits, over] = [1, words.length];
  while (over - fits > 1) {
    const middle = Math.floor((fits + over) / 2);
    if (wideOf(cut(middle)) <= room) fits = middle; else over = middle;
  }
  return cut(fits);
}
