// A treemap: a box for each group, as large as its share.

import { amountOf, cssOf, inkOn } from "./colours.ts";
import type { Chart, MarkOf, Tile } from "./figure.ts";
import { numberFormat } from "./format.ts";
import { cutTo, wideOf } from "./letters.ts";
import { block } from "./paths.ts";
import { NOTHING, REACH, type Box, type Label, type Plot, type Shape } from "./plot.ts";
import { numberWords, rowsOf } from "./words.ts";

/** How much wider strong letters are. */
const BOLD = 1.2;
/** Between two boxes. */
const ROOM = 2;
/** How far the lightest one is from the main colour, on the way to the lightest there is. */
const LIGHTER = 0.4;

export function tilesOf({ up, series, finish = {} }: Chart, { series: index, tiles }: MarkOf<"tiles">, width: number, height: number): Plot | string {
  const there = tiles.filter(({ value }) => value > 0);
  if (up.is !== "words" || there.length === 0) return NOTHING;
  const written = finish.format ? numberFormat(finish.format) : numberWords;
  const own = series[index]?.colour ?? "blue";
  const paintOf = (tile: Tile) => {
    const tint = finish.tints?.get(tile.up);
    if (tint ?? tile.is_rest) return { fill: cssOf(tint ?? "grey"), ink: inkOn(tint ?? "grey") };
    return amountOf("main", 1 - LIGHTER * tile.strength, own === "blue" ? undefined : own);
  };
  // The rest is last, also if it is large.
  const sorted = there.toSorted((a, b) => Number(a.is_rest) - Number(b.is_rest) || b.value - a.value);
  const all = placed(sorted, { x: 0, y: 0, wide: width + ROOM, high: height + ROOM })
    .map(({ tile, box }) => ({ tile, box: { ...box, wide: Math.max(1, box.wide - ROOM), high: Math.max(1, box.high - ROOM) }, ...paintOf(tile) }));
  const labels = all.flatMap(({ tile, box, ink }): Label[] => {
    const room = (box.wide - 16) / BOLD;
    const [name, amount] = [up.words[tile.up] ?? "", written(tile.value)];
    // Fewer letters say nothing. The box beside the pointer has the whole name.
    if (box.high < 22 || room < wideOf(name.length <= 4 ? name : `${name.slice(0, 3)}…`)) return [];
    const x = box.x + 8;
    return [
      { x, y: box.y + 18, words: cutTo(name, room), anchor: "start", ink },
      ...(box.high >= 40 && wideOf(amount) <= room ? [{ x, y: box.y + 34, words: amount, anchor: "start", ink, isCalm: true } as const] : []),
    ];
  });
  return {
    width, height, right: width, top: 0, bottom: height, lines: [], labels, reach: REACH.dot, newest: () => [],
    shapes: all.map(({ box, fill }): Shape => ({ is: "bars", colour: fill, path: block(box) })),
    hits: () => all.map(({ tile, box }) => ({
      area: box,
      at: { x: box.x + box.wide / 2, y: box.y + Math.min(box.high / 2, 40) },
      chosen: { is: "box", box },
      tell: () => ({ head: up.words[tile.up] ?? "", rows: tile.said.flatMap((said) => rowsOf(said, written)) }),
    })),
  };
}

/** Puts them into rows along the shorter side of what is still free, so that no box is much longer
 * than it is wide (Bruls, Huizing and van Wijk, "Squarified Treemaps"). */
function placed(tiles: Tile[], free: Box): { tile: Tile; box: Box }[] {
  const done: { tile: Tile; box: Box }[] = [];
  let left = tiles;
  while (left.length > 0) {
    const all = left.reduce((sum, { value }) => sum + value, 0);
    const [side, other] = [Math.min(free.wide, free.high), Math.max(free.wide, free.high)];
    /** The worst of the first few: how much longer than wide it is. */
    const worst = (count: number) => {
      const own = left.slice(0, count);
      const sum = own.reduce((sum, { value }) => sum + value, 0);
      const thick = (sum / all) * other;
      return Math.max(...own.map(({ value }) => {
        const long = (value / sum) * side;
        return Math.max(long / thick, thick / long);
      }));
    };
    let count = 1;
    while (count < left.length && worst(count + 1) <= worst(count)) count += 1;
    const own = left.slice(0, count);
    const sum = own.reduce((sum, { value }) => sum + value, 0);
    const thick = (sum / all) * other;
    const isColumn = free.wide >= free.high;
    let at = isColumn ? free.y : free.x;
    for (const tile of own) {
      const long = (tile.value / sum) * side;
      done.push({ tile, box: isColumn ? { x: free.x, y: at, wide: thick, high: long } : { x: at, y: free.y, wide: long, high: thick } });
      at += long;
    }
    free = isColumn ? { ...free, x: free.x + thick, wide: free.wide - thick } : { ...free, y: free.y + thick, high: free.high - thick };
    left = left.slice(count);
  }
  return done;
}
