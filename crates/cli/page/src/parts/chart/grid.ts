// A chart of coloured cells: words on both sides instead of a scale.

import { amountOf } from "./colours.ts";
import type { Cell, Chart, Val } from "./figure.ts";
import { cut, LETTER, NOTHING, type Box, type Label, type Plot, type Shape } from "./plot.ts";
import { rowsOf, shortPercentWords, valueWords } from "./words.ts";

/** Between two cells. */
const ROOM = 2;
/** From one line of words to the next. */
const LINE = 15;

/** From one row to the next. Few rows get more room, so that their numbers are easy to read. */
const rowOf = (rows: number) => (rows <= 5 ? 42 : rows <= 9 ? 32 : 20);

const inCell = (value: Val) => (typeof value === "object" && "percent" in value ? shortPercentWords(value.percent) : valueWords(value));

export function gridOf({ across, up }: Chart, cells: Cell[], width: number): Plot | string {
  if (across.is !== "words" || up.is !== "words" || cells.length === 0) return NOTHING;
  const longest = Math.max(...up.words.map((word) => word.length)) * LETTER + 12;
  const left = Math.min(width * 0.35, Math.max(32, longest));
  const [wide, high] = [(width - left) / across.words.length, rowOf(up.words.length)];
  const top = across.name ? 41 : 20;
  const boxOf = ({ across, up }: Cell): Box => ({ x: left + across * wide, y: top + up * high, wide: wide - ROOM, high: high - ROOM });
  const bottom = top + up.words.length * high - ROOM;
  const shapes = cells.map((cell): Shape => {
    const { fill, ink } = amountOf(cell.tone, cell.tone === "main" ? 0.15 + 0.5 * cell.strength : 0.1 + 2.2 * cell.strength);
    // The first ones matter most. What does not fit is in the box beside the pointer.
    const lines = cell.words.map(inCell).slice(0, Math.floor((high - ROOM - 4) / LINE));
    const words = lines.filter((words) => words.length * LETTER < wide - 6);
    return { is: "cell", box: boxOf(cell), fill, ink, words: words.length === lines.length ? words : words.slice(0, 1) };
  });
  const name = (words: string, room: number) => cut(words, Math.max(1, Math.floor(room / LETTER)));
  const labels: Label[] = [
    ...(across.name ? [{ x: left, y: 12, words: across.name, anchor: "start" } as Label] : []),
    ...across.words.map((words, i): Label => ({
      x: left + (i + 0.5) * wide - ROOM / 2, y: top - 9, words: name(words, wide - 4), anchor: "middle", isClear: true,
    })),
    ...up.words.map((words, i): Label => ({
      x: 0, y: top + (i + 0.5) * high - ROOM / 2 + 4.5, words: name(words, left - 8), anchor: "start", isClear: true,
    })),
  ];
  return {
    width, height: bottom + 4, right: width, top, bottom, lines: [], labels, shapes,
    hits: () => cells.map((cell) => {
      const box = boxOf(cell);
      return {
        area: box,
        at: { x: box.x + box.wide / 2, y: box.y },
        chosen: { is: "box", box },
        tell: () => ({ head: cell.name, rows: cell.said.flatMap(rowsOf) }),
      };
    }),
    newest: () => [],
  };
}
