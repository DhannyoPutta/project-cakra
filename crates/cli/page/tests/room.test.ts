// Which place cards have while some of them show their settings.

import assert from "node:assert/strict";
import { test } from "node:test";
import { sizeOf, type Card } from "../src/canvas/cards.ts";
import { areTooClose, SQUARE, type Box, type Point } from "../src/canvas/grid.ts";
import { folded, roomFor } from "../src/canvas/room.ts";
import { chance } from "./chance.ts";
import { madeUp } from "../try/made-up.ts";

const boxOf = (card: Card, places: ReadonlyMap<string, Point>): Box => ({ ...places.get(card.name)!, ...sizeOf(card) });

test("what is below an open card goes down, and is back when that is folded", () => {
  const [one, below, beside] = madeUp(14, true).cards.filter(({ knobs }) => knobs.length > 0);
  const cards = [one!, below!, beside!];
  const { width, height } = sizeOf(one!);
  const places = new Map([
    [one!.name, { x: 0, y: 0 }],
    [below!.name, { x: 5, y: height + SQUARE }],
    [beside!.name, { x: width + SQUARE, y: 40 }],
  ]);
  assert.equal(roomFor(cards, places), places);
  const open = { ...one!, isOpen: true };
  const now = roomFor([open, below!, beside!], places);
  assert.deepEqual(now.get(one!.name), { x: 0, y: 0 });
  assert.deepEqual(now.get(below!.name), { x: 5, y: sizeOf(open).height + SQUARE });
  assert.deepEqual(now.get(beside!.name), { x: width + SQUARE, y: 40 });
  assert.deepEqual(folded(open), one);
});

test("whatever is open, no card is on another, and all of them only went down", () => {
  for (const count of [5, 14, 60, 200]) {
    const { cards, places } = madeUp(count, true);
    const random = chance(count);
    for (let round = 0; round < 12; round += 1) {
      const some = cards.map((card) => (random(3) === 0 && card.knobs.length > 0 ? { ...card, isOpen: true } : card));
      const now = roomFor(some, places);
      const boxes = some.map((card) => boxOf(card, now));
      for (const [i, box] of boxes.entries()) {
        const was = places.get(some[i]!.name)!;
        assert(box.x === was.x && box.y >= was.y);
        assert(!boxes.some((other, j) => j > i && areTooClose(box, other)), `${count} cards, round ${round}`);
      }
      // The order from top to bottom stays, wherever one is above another.
      for (const [i, a] of boxes.entries()) for (const [j, b] of boxes.entries()) {
        const [before, after] = [places.get(some[i]!.name)!, places.get(some[j]!.name)!];
        if (a.x === b.x && before.y < after.y) assert(a.y < b.y);
      }
    }
  }
});
