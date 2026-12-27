// What a story looks like: which letters are hidden, how the others look, and where something
// else stands instead of them. Knows nothing of the page.

import type { Mark } from "../code/codemirror.ts";
import type { Piece, Range } from "./read.ts";

/** What the page itself shows inside the text. */
export type Inset = Extract<Piece, { is: "value" | "equation" | "card" | "picture" }>;

export type Drawing = { marks: Mark[]; insets: ReadonlyMap<string, Inset> };

/** A story from somebody else can have any number of them, and each one costs time. */
const MOST = { value: 1000, equation: 1000, card: 100, picture: 100 };

/** `chosen` is what is chosen in the text, or nothing if nobody works in it. The letters around
 * it show as they are, so that one can change them. */
export function draw(pieces: readonly Piece[], chosen: Range | null, isValue: (name: string) => boolean): Drawing {
  const marks: Mark[] = [];
  const insets = new Map<string, Inset>();
  const counts = { value: 0, equation: 0, card: 0, picture: 0 };
  const isTouched = ({ from, to }: Range) => chosen !== null && chosen.from <= to && chosen.to >= from;
  const hide = (from: number, to: number) => {
    if (from < to) marks.push({ is: "hidden", from, to });
  };
  const line = (from: number, look: string) => marks.push({ is: "line", from, look });
  const put = (piece: Inset, isBlock: boolean) => {
    if (counts[piece.is] === MOST[piece.is]) return;
    const key = `${piece.is} ${(counts[piece.is] += 1)}`;
    insets.set(key, piece);
    const { from, to } = piece;
    const isShown = isTouched(piece);
    // What one writes is above what comes of it. A value says enough by its name.
    // A chart has a form, so the arrow keys do not have to go through its text.
    const how = { key, isBlock, isPassed: piece.is === "card" };
    if (!isShown) marks.push({ is: "inset", from, to, ...how });
    else if (isBlock) marks.push({ is: "inset", from: to, to, ...how });
    if (isShown) marks.push({ is: "words", from, to, look: "raw" });
  };
  for (const piece of pieces) {
    const { from, to } = piece;
    switch (piece.is) {
      case "heading":
        line(from, `heading-${Math.min(piece.level, 3)}`);
        // Together with the space behind them.
        if (!isTouched(piece)) hide(from, Math.min(from + piece.level + 1, to));
        else marks.push({ is: "words", from, to: from + piece.level, look: "faint" });
        break;
      case "item":
        line(from, "item");
        if (piece.number !== null) marks.push({ is: "words", ...piece.mark, look: "faint" });
        else if (!isTouched(piece.mark)) marks.push({ is: "sign", ...piece.mark, sign: "•" });
        break;
      case "quote":
        line(from, "quote");
        if (!isTouched(piece)) hide(piece.mark.from, piece.mark.to);
        break;
      case "rule":
        if (isTouched(piece)) break;
        line(from, "rule");
        hide(from, to);
        break;
      case "code block":
        marks.push({ is: "lines", from, to, look: "code-block" });
        break;
      case "bold":
      case "italic":
      case "code":
        marks.push({ is: "words", from, to, look: piece.is });
        if (isTouched(piece)) break;
        hide(from, from + piece.marks);
        hide(to - piece.marks, to);
        break;
      case "link": {
        const { words } = piece;
        const address = webAddress(piece.address);
        marks.push(address !== null
          ? { is: "words", ...words, look: "link", about: `Ctrl-click opens ${address}`, address }
          : { is: "words", ...words, look: "raw" });
        if (isTouched(piece) || words.from === words.to) break;
        hide(from, words.from);
        hide(words.to, to);
        break;
      }
      case "backslash":
        if (!isTouched({ from, to: to + 1 })) hide(from, to);
        break;
      case "value":
        // Braces can also be only braces.
        if (piece.name.includes(".") || isValue(piece.name)) put(piece, false);
        break;
      case "equation":
        put(piece, piece.isBlock);
        break;
      case "card":
        put(piece, true);
        break;
      case "picture":
        put(piece, false);
        break;
    }
  }
  return { marks, insets };
}

/** The address as the browser reads it, in plain letters: others can look like another page.
 * Nothing else is ever opened, such as something that would run. */
export function webAddress(address: string): string | null {
  if (!/^(https?:\/\/|mailto:)[^\s]+$/i.test(address) || !URL.canParse(address)) return null;
  return new URL(address).href;
}

/** They turn the letters after them around, so that a text looks like another one. */
const TURNING = /[\u202a-\u202e\u2066-\u2069]/g;

/** So many letters are enough for the board. */
const LONGEST = 160;

/** How a story begins, in plain words. `valueOf` gives what stands for a value. */
export function beginning(text: string, pieces: readonly Piece[], valueOf: (name: string) => string | null): string {
  const without: [Range, string][] = [];
  const cut = (from: number, to: number, instead = "") => void without.push([{ from, to }, instead]);
  for (const piece of pieces) {
    const { from, to } = piece;
    switch (piece.is) {
      case "heading": {
        cut(from, Math.min(from + piece.level + 1, to));
        // Or it would run into what comes after it.
        const last = text.slice(from, to).trimEnd().at(-1) ?? "";
        if (!/[.!?:…#]/.test(last)) cut(to, to, ".");
        break;
      }
      case "item":
        if (piece.number === null) cut(piece.mark.from, piece.mark.to, "•");
        break;
      case "quote":
        cut(piece.mark.from, piece.mark.to);
        break;
      case "rule":
      case "card":
      case "code block":
      case "picture":
        cut(from, to);
        break;
      case "equation":
        if (piece.isBlock) cut(from, to);
        else cut(from, to, piece.text);
        break;
      case "bold":
      case "italic":
      case "code":
        cut(from, from + piece.marks);
        cut(to - piece.marks, to);
        break;
      case "link":
        cut(from, piece.words.from);
        cut(piece.words.to, to);
        break;
      case "backslash":
        cut(from, to);
        break;
      case "value": {
        const value = valueOf(piece.name);
        if (value !== null) cut(from, to, value);
        break;
      }
    }
  }
  without.sort(([a], [b]) => a.from - b.from || b.to - a.to);
  let [words, at] = ["", 0];
  for (const [{ from, to }, instead] of without) {
    if (from < at) continue;
    words += text.slice(at, from) + instead;
    at = to;
  }
  const whole = (words + text.slice(at)).replace(TURNING, "").replace(/\s+/g, " ").trim();
  return whole.length > LONGEST ? `${[...whole.slice(0, LONGEST)].slice(0, -1).join("").trimEnd()}…` : whole;
}
