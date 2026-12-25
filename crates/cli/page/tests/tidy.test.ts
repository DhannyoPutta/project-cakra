import assert from "node:assert/strict";
import { test } from "node:test";
import { inputPoint, resultPoint, sizeOf } from "../src/canvas/cards.ts";
import { areTooClose, SQUARE, type Box } from "../src/canvas/grid.ts";
import { tidy } from "../src/canvas/tidy.ts";
import { madeUp } from "../try/made-up.ts";
import { cafe } from "./cafe.ts";

test("tidied cards stand on the grid, apart, and after everything that feeds them", () => {
  for (const count of [1, 2, 5, 9, 30, 200]) {
    const { cards, wires } = madeUp(count);
    const places = tidy(cards, wires);
    const boxes = new Map<string, Box>(
      cards.map((card) => [card.name, { ...places.get(card.name)!, ...sizeOf(card) }]),
    );
    const all = [...boxes.values()];
    all.forEach((box, i) => {
      assert(box.x % SQUARE === 0 && box.y % SQUARE === 0 && box.y >= 0, JSON.stringify(box));
      assert(!all.slice(i + 1).some((other) => areTooClose(box, other)), `${count} cards`);
    });
    for (const { from, to } of wires) {
      const [start, end] = [boxes.get(from)!, boxes.get(to)!];
      assert(start.x + start.width < end.x, `${from} is not before ${to}`);
    }
  }
});

test("the café: what follows alone is level, and no wire runs behind a card", () => {
  const { cards, wires } = cafe();
  const places = tidy(cards, wires);
  const card = (name: string) => cards.find((card) => card.name === name)!;
  const ends = wires.map(({ from, result, to, input }) => ({
    from, to,
    start: resultPoint(card(from), places.get(from)!, result),
    end: inputPoint(card(to), places.get(to)!, input),
  }));
  const first = ends.find(({ to }) => to === "daily")!;
  assert.equal(first.start.y, first.end.y);
  for (const { from, to, start, end } of ends) {
    for (const { name } of cards) {
      if (name === from || name === to) continue;
      const { x, y } = places.get(name)!;
      const { width, height } = sizeOf(card(name));
      // Near enough: the wire goes almost straight between its two bends.
      for (let part = 0; part <= 1; part += 0.02) {
        const at = { x: start.x + part * (end.x - start.x), y: start.y + part * (end.y - start.y) };
        const isBehind = at.x > x && at.x < x + width && at.y > y && at.y < y + height;
        assert(!isBehind, `${from} to ${to} runs behind ${name}`);
      }
    }
  }
});

test("a circle by mistake does not hang the page", () => {
  const { cards } = madeUp(2);
  const [a, b] = cards.map(({ name }) => name) as [string, string];
  const wire = { result: null, input: null, label: null };
  assert.equal(tidy(cards, [{ from: a, to: b, ...wire }, { from: b, to: a, ...wire }]).size, 2);
});
