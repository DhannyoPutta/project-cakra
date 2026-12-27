// What the buttons and keys of a story do to its text. Each gives one change, so that one
// Ctrl-Z takes it back. Knows nothing of the page.

import type { Range } from "./read.ts";

/** Puts `insert` in place of the letters from `from` to `to`, and chooses `chosen` then. */
export type Edit = Range & { insert: string; chosen: Range };

type Way = (text: string, chosen: Range) => Edit;

const isAround = (text: string, { from, to }: Range, marks: string) =>
  text.slice(from - marks.length, from) === marks && text.slice(to, to + marks.length) === marks;

/** Where the letters like this one begin that end here. */
function startOf(text: string, to: number, letter: string): number {
  let from = to;
  while (from > 0 && text[from - 1] === letter) from -= 1;
  return from;
}

/** Whether the marks around it are these ones, and not a part of longer ones. */
function has(text: string, chosen: Range, marks: string): boolean {
  if (!isAround(text, chosen, marks)) return false;
  const all = chosen.from - startOf(text, chosen.from, "*");
  return marks === "**" ? all >= 2 : all % 2 === 1;
}

/** The word around the cursor, or what is chosen without the spaces at its ends. */
function wordAt(text: string, { from, to }: Range): Range {
  if (from === to) {
    // No word of people is longer.
    const before = /(?<![\p{L}\p{N}_])[\p{L}\p{N}_]+$/u.exec(text.slice(Math.max(0, from - 100), from))?.[0].length ?? 0;
    const after = /^[\p{L}\p{N}_]*/u.exec(text.slice(to))![0].length;
    // Behind the last letter, one goes on to write.
    return after === 0 && before === 0 ? { from, to } : { from: from - before, to: to + after };
  }
  const chosen = text.slice(from, to);
  const start = from + (chosen.length - chosen.trimStart().length);
  return { from: start, to: Math.max(start, to - (chosen.length - chosen.trimEnd().length)) };
}

const inMarks = (marks: string): Way => (text, chosen) => {
  const { from, to } = wordAt(text, chosen);
  const words = text.slice(from, to);
  const [size, isNone] = [marks.length, chosen.from === chosen.to];
  const cursor = (by: number): Range =>
    isNone ? { from: chosen.from + by, to: chosen.from + by } : { from: from + by, to: to + by };
  if (has(text, { from, to }, marks)) {
    return { from: from - size, to: to + size, insert: words, chosen: cursor(-size) };
  }
  return { from, to, insert: marks + words + marks, chosen: cursor(size) };
};

export const bold = inMarks("**");
export const italic = inMarks("*");

/** The whole lines. */
function linesAt(text: string, { from, to }: Range): Range {
  const end = text.indexOf("\n", to);
  return { from: text.slice(0, from).lastIndexOf("\n") + 1, to: end < 0 ? text.length : end };
}

/** Changes the beginning of each line, and keeps the cursor at the same letters. */
function eachLine(text: string, chosen: Range, how: (lines: string[]) => string[]): Edit {
  const { from, to } = linesAt(text, chosen);
  const before = text.slice(from, to).split("\n");
  const after = how(before);
  let [startOld, startNew] = [from, from];
  const moved = { ...chosen };
  before.forEach((line, i) => {
    const now = after[i]!;
    const by = now.length - line.length;
    for (const end of ["from", "to"] as const) {
      const at = chosen[end] - startOld;
      if (at >= 0 && at <= line.length) moved[end] = startNew + Math.max(0, at + by);
    }
    startOld += line.length + 1;
    startNew += now.length + 1;
  });
  return { from, to, insert: after.join("\n"), chosen: moved };
}

/** A heading, a smaller one, an even smaller one, and none again. */
export const heading: Way = (text, chosen) =>
  eachLine(text, chosen, (lines) => {
    const level = /^(#{1,6})\s/.exec(lines[0]!)?.[1]!.length ?? 0;
    const marks = level >= 3 ? "" : `${"#".repeat(level + 1)} `;
    return lines.map((line, i) => (i > 0 && line.trim() === "" ? line : marks + line.replace(/^#{1,6}\s+/, "")));
  });

const DOT = /^(\s*)[-*+]\s+/;

export const list: Way = (text, chosen) =>
  eachLine(text, chosen, (lines) => {
    const isEmpty = (line: string) => lines.length > 1 && line.trim() === "";
    const isList = lines.every((line) => isEmpty(line) || DOT.test(line));
    return lines.map((line) => {
      if (isEmpty(line)) return line;
      return isList ? line.replace(DOT, "$1") : line.replace(/^(\s*)(?:[-*+]\s+)?/, "$1- ");
    });
  });

/** Chooses what is missing: the address, or the words. */
export const link: Way = (text, chosen) => {
  const { from, to } = wordAt(text, chosen);
  const words = text.slice(from, to);
  if (/^(https?:\/\/|mailto:)\S+$/.test(words)) {
    return { from, to, insert: `[](${words})`, chosen: { from: from + 1, to: from + 1 } };
  }
  const start = from + words.length + 3;
  return { from, to, insert: `[${words}](https://)`, chosen: { from: start, to: start + "https://".length } };
};

/** Between words it stands in the line. Alone in its line, it is a large one. */
export const equation: Way = (text, chosen) => {
  const line = linesAt(text, chosen);
  const words = text.slice(chosen.from, chosen.to);
  const isAlone = text.slice(line.from, line.to).trim() === words.trim();
  const marks = isAlone ? "$$" : "$";
  const start = chosen.from + marks.length;
  return { ...chosen, insert: marks + words + marks, chosen: { from: start, to: start + words.length } };
};

export const value = (name: string): Way => (_, chosen) => {
  const insert = `{${name}}`;
  const end = chosen.from + insert.length;
  return { ...chosen, insert, chosen: { from: end, to: end } };
};

/** In lines of its own, with an empty one before and after it. */
const block = (words: string): Way => (text, chosen) => {
  const line = linesAt(text, chosen);
  // Behind the line where one is, unless there is nothing in it.
  const isEmpty = text.slice(line.from, line.to).trim() === "";
  const { from, to } = isEmpty ? line : { from: line.to, to: line.to };
  const before = text.slice(0, from);
  const breaks = before.trim() === "" ? "" : "\n".repeat(Math.max(0, 2 - (from - startOf(text, from, "\n"))));
  const after = /^\n*/.exec(text.slice(to))![0].length;
  const insert = breaks + words + "\n".repeat(Math.max(0, 2 - after));
  const end = from + insert.length + Math.min(after, 2);
  return { from, to, insert, chosen: { from: end, to: end } };
};

/** A card can have such marks in its own text, so there are more of them around it. */
function inFence(card: string): string {
  const longest = Math.max(2, ...(card.match(/`+/g) ?? []).map((marks) => marks.length));
  const marks = "`".repeat(longest + 1);
  return `${marks}card\n${card.trimEnd()}\n${marks}`;
}

export const card = (text: string) => block(inFence(text));

export const picture = (path: string) => block(`![](${path})`);

/** Another text for a card that is there. */
export function changeCard({ from, to }: Range, text: string): Edit {
  const insert = inFence(text);
  return { from, to, insert, chosen: { from: from + insert.length, to: from + insert.length } };
}

/** Without it, and without the empty line that it leaves. */
export function without(text: string, { from, to }: Range): Edit {
  const after = /^\n{0,2}/.exec(text.slice(to))![0].length;
  return { from, to: to + after, insert: "", chosen: { from, to: from } };
}

const ITEM = /^(\s*)([-*+]|(\d{1,9})([.)]))(\s+)/;

/** Enter in a list begins the next item, and in an empty one it ends the list. Nothing if
 * this is no list. */
export function goOn(text: string, chosen: Range): Edit | null {
  const line = linesAt(text, { from: chosen.from, to: chosen.from });
  const [all, space, mark, number, end, gap] = ITEM.exec(text.slice(line.from, line.to)) ?? [];
  if (all === undefined || chosen.from < line.from + all.length) return null;
  if (chosen.from === chosen.to && line.to - line.from === all.length) {
    return { ...line, insert: "", chosen: { from: line.from, to: line.from } };
  }
  const next = number === undefined ? mark : `${Number(number) + 1}${end}`;
  const insert = `\n${space}${next}${gap}`;
  const at = chosen.from + insert.length;
  return { ...chosen, insert, chosen: { from: at, to: at } };
}

/** Tab in a list, with 1 for further in and -1 for back. Nothing if this is no list. */
export function shift(text: string, chosen: Range, by: 1 | -1): Edit | null {
  const { from, to } = linesAt(text, chosen);
  if (!text.slice(from, to).split("\n").some((line) => ITEM.test(line))) return null;
  return eachLine(text, chosen, (lines) => lines.map((line) => (by === 1 ? `  ${line}` : line.replace(/^ {1,2}/, ""))));
}
