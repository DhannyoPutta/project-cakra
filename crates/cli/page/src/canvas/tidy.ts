// Puts all cards in order of work, each as level as possible with what feeds it (D15).
// Knows nothing of the page.

import { inputPoint, resultPoint, sizeOf, type Card, type Wire } from "./cards.ts";
import { SQUARE, type Point } from "./grid.ts";

/** Between two columns there is room for wires, and between two cards one square of air. */
const BETWEEN_COLUMNS = 4 * SQUARE;
const BETWEEN_CARDS = 2 * SQUARE;

/** Something in a column: a card, or the way of a wire past that column. */
type Item = {
  name: string | null;
  height: number;
  /** Where its top wants to be, and how high the wires come in that lead to it. */
  wants: number | null;
  level: number;
  y: number;
};

const HERE = { x: 0, y: 0 };

export function tidy(cards: readonly Card[], wires: readonly Wire[]): Map<string, Point> {
  const byName = new Map(cards.map((card) => [card.name, card]));
  const known = wires.filter(({ from, to }) => byName.has(from) && byName.has(to));
  const into = Map.groupBy(known, (wire) => wire.to);
  const outOf = Map.groupBy(known, (wire) => wire.from);

  // A card is one column after the last one that feeds it.
  const columnOf = new Map<string, number>();
  const find = (name: string, above: ReadonlySet<string>): number => {
    const before = columnOf.get(name);
    if (before !== undefined) return before;
    // The project has no circles, but a mistake must not hang the page.
    if (above.has(name)) return 0;
    const path = new Set(above).add(name);
    const feeds = (into.get(name) ?? []).map(({ from }) => find(from, path) + 1);
    const column = Math.max(0, ...feeds);
    columnOf.set(name, column);
    return column;
  };
  cards.forEach(({ name }) => find(name, new Set()));
  // Data that is only needed later stands next to the first card that needs it.
  for (const { name } of cards) {
    const needed = outOf.get(name)?.map(({ to }) => columnOf.get(to)!) ?? [];
    if (!into.has(name) && needed.length > 0) columnOf.set(name, Math.min(...needed) - 1);
  }

  const columns: Item[][] = [];
  const itemOf = new Map<string, Item>();
  /** Where each wire is in the column it passed last. */
  const levelOf = new Map<Wire, number>();
  const last = Math.max(-1, ...columnOf.values());
  for (let column = 0; column <= last; column += 1) {
    const items: Item[] = [];
    const passing: [Wire, Item][] = [];
    for (const card of cards) {
      if (columnOf.get(card.name) !== column) continue;
      // How far down the card would be if each wire into it were straight.
      const feeds = (into.get(card.name) ?? []).flatMap((wire) => {
        const level = levelOf.get(wire);
        return level === undefined ? [] : [{ level, below: inputPoint(card, HERE, wire.input).y }];
      });
      const item = {
        name: card.name,
        height: sizeOf(card).height,
        wants: middleOf(feeds.map(({ level, below }) => level - below)),
        level: middleOf(feeds.map(({ level }) => level)) ?? Infinity,
        y: 0,
      };
      items.push(item);
      itemOf.set(card.name, item);
    }
    for (const wire of known) {
      if (columnOf.get(wire.from)! < column && columnOf.get(wire.to)! > column) {
        const level = levelOf.get(wire)!;
        const item = { name: null, height: 0, wants: level, level, y: 0 };
        items.push(item);
        passing.push([wire, item]);
      }
    }
    place(items);
    columns.push(items);
    for (const [wire, item] of passing) levelOf.set(wire, item.y);
    for (const wire of known) {
      if (columnOf.get(wire.from) !== column) continue;
      const card = byName.get(wire.from)!;
      levelOf.set(wire, itemOf.get(card.name)!.y + resultPoint(card, HERE, wire.result).y);
    }
  }

  const places = new Map<string, Point>();
  const top = Math.min(0, ...[...itemOf.values()].map((item) => item.y));
  let x = 0;
  for (const items of columns) {
    let widest = 0;
    for (const { name, y } of items) {
      if (name === null) continue;
      places.set(name, { x, y: y - top });
      widest = Math.max(widest, sizeOf(byName.get(name)!).width);
    }
    x += widest + BETWEEN_COLUMNS;
  }
  return places;
}

const middleOf = (levels: number[]): number | null =>
  levels.length === 0 ? null : levels.reduce((sum, level) => sum + level, 0) / levels.length;

/**
 * Puts the items of a column below each other, each as near as possible to where it wants
 * to be. Items that would touch become a block, which goes where its items want on average.
 */
function place(items: Item[]): void {
  // Wires that only pass go over the cards that the same result leads to.
  const isCard = (item: Item) => Number(item.name !== null);
  items.sort((a, b) => (a.level === b.level ? isCard(a) - isCard(b) : a.level - b.level));
  // Without a wish, a card stays behind the one before it.
  let before = 0;
  const wishes = new Map(items.map((item) => [item, (before = item.wants ?? before)]));
  type Block = { items: Item[]; height: number; sum: number };
  const topOf = ({ sum, items }: Block) => sum / items.length;
  const blocks: Block[] = [];
  for (const item of items) {
    let block: Block = { items: [item], height: item.height, sum: wishes.get(item)! };
    for (let above = blocks.at(-1); above; above = blocks.at(-1)) {
      const next = above.height + BETWEEN_CARDS;
      if (topOf(above) + next <= topOf(block)) break;
      blocks.pop();
      block = {
        items: [...above.items, ...block.items],
        height: next + block.height,
        sum: above.sum + block.sum - next * block.items.length,
      };
    }
    blocks.push(block);
  }
  let free = -Infinity;
  for (const block of blocks) {
    let y = Math.max(free, Math.round(topOf(block) / SQUARE) * SQUARE);
    for (const item of block.items) {
      item.y = y;
      y += item.height + BETWEEN_CARDS;
    }
    free = y;
  }
}
