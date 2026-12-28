// Which place cards have while some of them show their settings. The places that are saved are
// those of folded cards, because which cards are open is only how one person looks at them.
// Knows nothing of the page.

import { sizeOf, type Card } from "./cards.ts";
import { areTooClose, SQUARE, type Box, type Point } from "./grid.ts";

/** The same card without its settings. */
export function folded(card: Card): Card {
  if (!card.isOpen) return card;
  const { isOpen: _, ...rest } = card;
  return rest;
}

/** Where the cards go so that the open ones have room: only down, and only as far as they have
 * to. `places` is where they are when all are folded. */
export function roomFor(cards: readonly Card[], places: ReadonlyMap<string, Point>): ReadonlyMap<string, Point> {
  if (!cards.some(({ isOpen }) => isOpen)) return places;
  type Item = { name: string; box: Box; pushes: boolean };
  const all = cards.map((card): Item =>
    ({ name: card.name, box: { ...places.get(card.name)!, ...sizeOf(card) }, pushes: card.isOpen ?? false }));
  // The upper ones first, so that each keeps its place in the order.
  all.sort((a, b) => a.box.y - b.box.y);
  const done: Item[] = [];
  for (const item of all) {
    // One that nothing pushed is as far from the others as it always was.
    const isPushed = () => done.find(({ box, pushes }) => pushes && isReally(item.box, box));
    for (let above = isPushed(); above; above = isPushed()) {
      item.box = { ...item.box, y: above.box.y + above.box.height + SQUARE };
      item.pushes = true;
    }
    done.push(item);
  }
  return new Map(cards.map(({ name }) => {
    const { x, y } = all.find((item) => item.name === name)!.box;
    return [name, { x, y }];
  }));
}

/** Places are saved in hundredths of a square, so a touch too close is close enough. */
const isReally = ({ x, y, width, height }: Box, other: Box) =>
  areTooClose({ x: x + 0.2, y: y + 0.2, width: width - 0.4, height: height - 0.4 }, other);
