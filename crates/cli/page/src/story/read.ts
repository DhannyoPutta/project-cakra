// Finds what a story is made of. It is a small part of Markdown, and three things of ours:
// values, cards and equations (`crates/engine/src/stories.rs`). Knows nothing of the page.
//
// The engine reads the same text when a step gets another name, in `stories/names.rs`. What
// both have to read alike is in `crates/engine/tests/stories.json`.

/** Letters of a text, from the first one to before the last one. */
export type Range = { from: number; to: number };

export type Piece = Range &
  (
    | { is: "heading"; level: number }
    /** `mark` is its dash or number. */
    | { is: "item"; mark: Range; number: string | null }
    | { is: "quote"; mark: Range }
    | { is: "rule" }
    /** With the lines around it. */
    | { is: "code block" }
    /** So many letters at each end only say what it is. */
    | { is: "bold" | "italic" | "code"; marks: number }
    | { is: "link"; words: Range; address: string }
    /** What comes after this backslash means only itself. */
    | { is: "backslash" }
    /** A step, or one of its results, such as `forecast.cups`. */
    | { is: "value"; name: string }
    | { is: "equation"; text: string; isBlock: boolean }
    | { is: "card"; text: string; inner: Range }
    | { is: "picture"; words: string; address: string }
  );

export const isInside = (inner: Range, outer: Range) => inner.from >= outer.from && inner.to <= outer.to;

/** From left to right. What is inside something else comes after it. */
export function read(text: string): Piece[] {
  const pieces: Piece[] = [];
  const lines = linesOf(text);
  for (let at = 0; at < lines.length; at += 1) {
    const line = lines[at]!;
    const bare = line.text.trim();
    const last = (isEnd: (bare: string) => boolean) => {
      let end = at + 1;
      while (end < lines.length && !isEnd(lines[end]!.text.trim())) end += 1;
      return { isClosed: end < lines.length, line: Math.min(end, lines.length - 1) };
    };
    const fence = /^(`{3,}|~{3,})(.*)$/s.exec(bare);
    if (fence && !(fence[1]!.startsWith("`") && fence[2]!.includes("`"))) {
      const [, marks, about] = fence as unknown as [string, string, string];
      const end = last((bare) => bare.startsWith(marks) && bare === marks[0]!.repeat(bare.length));
      const whole = { from: line.from, to: lines[end.line]!.to };
      if (about.trim() === "card" && end.isClosed) {
        const from = Math.min(line.to + 1, whole.to);
        const inner = { from, to: Math.max(from, lines[end.line]!.from) };
        pieces.push({ is: "card", ...whole, inner, text: text.slice(inner.from, inner.to) });
      } else pieces.push({ is: "code block", ...whole });
      at = end.line;
      continue;
    }
    if (bare.startsWith("$$") && !bare.slice(2).includes("$$")) {
      const end = last((bare) => bare.endsWith("$$"));
      const whole = { from: line.from, to: lines[end.line]!.to };
      const inner = text.slice(whole.from, whole.to).trim().slice(2);
      if (end.isClosed) pieces.push({ is: "equation", ...whole, text: inner.slice(0, -2).trim(), isBlock: true });
      else pieces.push({ is: "code block", ...whole });
      at = end.line;
      continue;
    }
    for (const piece of lineOf(line)) pieces.push(piece);
  }
  return pieces;
}

type Line = Range & { text: string };

function linesOf(text: string): Line[] {
  let from = 0;
  return text.split("\n").map((text) => {
    const line = { from, to: from + text.length, text };
    from = line.to + 1;
    return line;
  });
}

function lineOf(line: Line): Piece[] {
  const { from, to, text } = line;
  const inside = (after: number) => wordsOf(text, after).map((piece) => shifted(piece, from));
  if (/^\s{0,3}[-*_]/.test(text) && /^([-*_])\1{2,}$/.test(text.replace(/\s+/g, ""))) return [{ is: "rule", from, to }];
  const heading = /^(#{1,6})(\s+|$)/.exec(text);
  if (heading) return [{ is: "heading", from, to, level: heading[1]!.length }, ...inside(heading[0].length)];
  const item = /^(\s*)([-*+]|\d{1,9}[.)])\s+/.exec(text);
  if (item) {
    const start = from + item[1]!.length;
    const mark = { from: start, to: start + item[2]!.length };
    const number = /\d/.test(item[2]!) ? item[2]! : null;
    return [{ is: "item", from, to, mark, number }, ...inside(item[0].length)];
  }
  const quote = /^\s{0,3}>\s?/.exec(text);
  if (quote) return [{ is: "quote", from, to, mark: { from, to: from + quote[0].length } }, ...inside(quote[0].length)];
  return inside(0);
}

function shifted(piece: Piece, by: number): Piece {
  const move = ({ from, to }: Range) => ({ from: from + by, to: to + by });
  const moved = { ...piece, ...move(piece) };
  return moved.is === "link" ? { ...moved, words: move(moved.words) } : moved;
}

const NAME = "[a-z][a-z0-9_]*";
const VALUE = new RegExp(`^\\{(${NAME}(?:\\.${NAME})?)\\}`);
const LINK = /^(!?)\[((?:\\.|[^[\]\\])*)\]\(\s*(?:([^()\s]+)\s*)?\)/s;
const ADDRESS = /^https?:\/\/[^\s<>()[\]{}"'`]+/;
const SIGN = /[!-/:-@[-`{-~]/;

/** More of them at once are no text for people. */
const MOST_OPEN = 100;

/** The stars or lines of bold and slanted words that did not end yet. */
type Open = { at: number; mark: string; size: number };

function wordsOf(text: string, start: number): Piece[] {
  const pieces: Piece[] = [];
  const open: Open[] = [];
  /** What has no end further on, so that nobody looks for it again and again. */
  const endless = new Set<string>();
  const once = (what: string, find: () => number | null) => {
    if (endless.has(what)) return null;
    const found = find();
    if (found === null) endless.add(what);
    return found;
  };
  const bare = text.trim();
  let at = start;
  while (at < text.length) {
    const rest = text.slice(at);
    const c = rest[0]!;
    if (c === "\\") {
      const isSign = SIGN.test(rest[1] ?? "");
      if (isSign) pieces.push({ is: "backslash", from: at, to: at + 1 });
      at += isSign ? 2 : 1;
    } else if (c === "`") {
      const marks = runOf(rest);
      const end = once("`".repeat(marks), () => codeUntil(rest, marks));
      if (end !== null) pieces.push({ is: "code", from: at, to: at + end, marks });
      at += end ?? marks;
    } else if (c === "$") {
      // A space behind it says nothing about the next one.
      const isNone = /^\$\s/.test(rest);
      const length = isNone ? null : once(rest.startsWith("$$") ? "$$" : "$", () => equationAt(rest));
      if (length !== null) {
        const marks = rest.startsWith("$$") ? 2 : 1;
        const isBlock = marks === 2 && bare.length === length && text.slice(0, at).trim() === "";
        const inner = rest.slice(marks, length - marks).trim();
        const whole = isBlock ? { from: 0, to: text.length } : { from: at, to: at + length };
        pieces.push({ is: "equation", ...whole, text: inner, isBlock });
      }
      at += length ?? 1;
    } else if (rest.startsWith("](")) {
      at += once(")", () => rest.indexOf(")") + 1 || null) ?? 1;
    } else if (c === "[" || rest.startsWith("![")) {
      const [all, isPicture, words, address] = LINK.exec(rest) ?? [];
      if (all && isPicture) {
        pieces.push({ is: "picture", from: at, to: at + all.length, words: words!, address: address ?? "" });
        at += all.length;
        continue;
      }
      if (all) {
        const inner = { from: at + 1, to: at + 1 + words!.length };
        pieces.push({ is: "link", from: at, to: at + all.length, words: inner, address: address ?? "" });
      }
      at += 1;
    } else if (c === "{") {
      const [all, name] = VALUE.exec(rest) ?? [];
      if (all) pieces.push({ is: "value", from: at, to: at + all.length, name: name! });
      at += all?.length ?? 1;
    } else if (c === "*" || c === "_") {
      const size = runOf(rest);
      emphasis(text, at, size, open, pieces);
      at += size;
    } else if (c === "h" && !/\w/.test(text[at - 1] ?? "") && ADDRESS.test(rest)) {
      // The end of a sentence does not belong to it.
      let address = ADDRESS.exec(rest)![0];
      let end = address.length;
      while (".,:;!?*_".includes(address[end - 1]!)) end -= 1;
      address = address.slice(0, end);
      const whole = { from: at, to: at + address.length };
      pieces.push({ is: "link", ...whole, words: whole, address });
      at += address.length;
    } else at += 1;
  }
  return pieces.sort((a, b) => a.from - b.from || b.to - a.to);
}

const runOf = (text: string) => /^(.)\1*/.exec(text)![0].length;

/** How long the code is that begins with so many marks. */
function codeUntil(text: string, marks: number): number | null {
  for (let at = marks; ; ) {
    at = text.indexOf("`", at);
    if (at < 0) return null;
    const run = runOf(text.slice(at));
    at += run;
    if (run === marks) return at;
  }
}

/** How long the equation is that begins here. The rules for one `$` are those of Pandoc, so
 * that amounts of money are none. */
function equationAt(text: string): number | null {
  if (text.startsWith("$$")) {
    const end = text.indexOf("$$", 2);
    return end < 0 ? null : end + 2;
  }
  for (let end = text.indexOf("$", 2); end >= 0; end = text.indexOf("$", end + 1)) {
    const [before, after] = [text[end - 1]!, text[end + 1] ?? ""];
    if (!/[\s\\]/.test(before) && !/\d/.test(after)) return end + 1;
  }
  return null;
}

/** Stars and lines can begin and end bold and slanted words at the same place. */
function emphasis(text: string, at: number, size: number, open: Open[], pieces: Piece[]): void {
  const mark = text[at]!;
  const [before, after] = [text[at - 1] ?? " ", text[at + size] ?? " "];
  // In `a_name` they are only a part of it.
  const isInWord = mark === "_" && /\w/.test(before) && /\w/.test(after);
  if (isInWord) return;
  let left = size;
  if (!/\s/.test(before)) {
    while (left > 0) {
      const place = open.findLastIndex((one) => one.mark === mark && one.size <= left);
      if (place < 0) break;
      const one = open[place]!;
      open.length = place;
      const to = at + size - left + one.size;
      pieces.push({ is: one.size === 2 ? "bold" : "italic", from: one.at, to, marks: one.size });
      left -= one.size;
    }
  }
  if (left === 0 || /\s/.test(after) || (mark === "_" && /\w/.test(before))) return;
  for (let from = at + size - left; left > 0; ) {
    const size = left >= 2 ? 2 : 1;
    if (open.length === MOST_OPEN) open.shift();
    open.push({ at: from, mark, size });
    from += size;
    left -= size;
  }
}
