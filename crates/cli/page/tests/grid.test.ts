import assert from "node:assert/strict";
import { test } from "node:test";
import {
  areTooClose, freePlace, levelWith, snap, SQUARE, step, type Box, type Direction,
} from "../src/canvas/grid.ts";
import { chance } from "./chance.ts";

const isOnGrid = (value: number) => Number.isInteger(value / SQUARE);

function randomBoard(random: (below: number) => number, cards: number): Box[] {
  const placed: Box[] = [];
  for (let i = 0; i < cards; i += 1) {
    const box = {
      x: random(1200) - 600,
      y: random(900) - 450,
      width: (6 + random(8)) * SQUARE,
      height: (4 + random(9)) * SQUARE,
    };
    placed.push({ ...box, ...freePlace(box, placed) });
  }
  return placed;
}

test("a card goes to the nearest crossing", () => {
  assert.deepEqual(snap({ x: 31, y: -9 }), { x: 40, y: 0 });
});

test("wherever cards are dropped, they are on the grid and none covers another", () => {
  for (let seed = 1; seed <= 40; seed += 1) {
    const cards = randomBoard(chance(seed), 40);
    cards.forEach((card, i) => {
      assert(isOnGrid(card.x) && isOnGrid(card.y), `seed ${seed}: ${card.x} ${card.y}`);
      const others = cards.slice(i + 1);
      assert(!others.some((other) => areTooClose(card, other)), `seed ${seed}, card ${i}`);
    });
  }
});

test("no free place is nearer than the one that was found", () => {
  for (let seed = 1; seed <= 40; seed += 1) {
    const random = chance(seed);
    const others = randomBoard(random, 12);
    const box = { x: random(800) - 400, y: random(600) - 300, width: 140, height: 120 };
    const found = freePlace(box, others);
    const wanted = snap(box);
    const far = Math.hypot(found.x - wanted.x, found.y - wanted.y);
    // Every crossing that is nearer, one by one.
    const reach = Math.ceil(far / SQUARE) * SQUARE;
    for (let x = wanted.x - reach; x <= wanted.x + reach; x += SQUARE) {
      for (let y = wanted.y - reach; y <= wanted.y + reach; y += SQUARE) {
        if (Math.hypot(x - wanted.x, y - wanted.y) >= far) continue;
        const isTaken = others.some((other) => areTooClose({ ...box, x, y }, other));
        assert(isTaken, `seed ${seed}: ${x} ${y} is free and nearer`);
      }
    }
  }
});

test("a step goes past a card that is in the way", () => {
  const box = { x: 0, y: 0, width: 100, height: 100 };
  const wall = { x: 120, y: 0, width: 100, height: 100 };
  assert.deepEqual(step(box, "right", 1, [wall]), { x: 240, y: 0 });
  assert.deepEqual(step(box, "left", 1, [wall]), { x: -20, y: 0 });
  assert.deepEqual(step(box, "down", 5, [wall]), { x: 0, y: 100 });
});

test("steps in every direction end on a free place", () => {
  const directions: Direction[] = ["left", "right", "up", "down"];
  for (let seed = 1; seed <= 20; seed += 1) {
    const [box, ...others] = randomBoard(chance(seed), 30);
    assert(box);
    for (const direction of directions) {
      const at = step(box, direction, 1, others);
      assert(!others.some((other) => areTooClose({ ...box, ...at }, other)));
    }
  }
});

test("lines show which cards are level", () => {
  const box = { x: 0, y: 0, width: 100, height: 100 };
  const beside = { x: 200, y: 0, width: 140, height: 60 };
  const below = { x: 0, y: 300, width: 40, height: 60 };
  const apart = { x: 500, y: 500, width: 40, height: 60 };
  assert.deepEqual(levelWith(box, [beside, below, apart]), [
    { from: { x: 0, y: 0 }, to: { x: 0, y: 360 } },
    { from: { x: 0, y: 0 }, to: { x: 340, y: 0 } },
  ]);
  assert.deepEqual(levelWith(box, [apart]), []);
});
