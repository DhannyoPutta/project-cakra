// Wires between the same two cards. They are looked at as they are drawn.

import assert from "node:assert/strict";
import { test } from "node:test";
import { endsOf, wayOf, type Card, type Wire } from "../src/canvas/cards.ts";
import { detourOf, pointsOf } from "../src/canvas/detour.ts";
import type { Box, Point } from "../src/canvas/grid.ts";
import { lanesOf } from "../src/canvas/lanes.ts";
import { wireAt } from "../src/canvas/pull.ts";

const ARROW = { length: 6, width: 10 };

const card = (name: string, inputs: string[], results: string[]): Card => {
  const ports = (names: string[]) => names.map((name) => ({ name, shape: "table" as const }));
  return {
    name, kind: "python", grade: null, growth: null, work: null, inputs: ports(inputs),
    results: ports(results), knobs: [], look: null, foot: { mark: "", tone: null, text: "" },
  };
};

const NAMES = ["a", "b", "c", "d"];
const wire = (result: string, input = result): Wire => ({ from: "one", result, to: "two", input, label: null });

/** The points along each wire and the three corners of its arrow, from the `d` of its path. */
function draw(wires: Wire[], down: number, others: Box[] = [], right = 300) {
  const cards = new Map([["one", card("one", [], NAMES)], ["two", card("two", NAMES, [])]]);
  const places: Record<string, Point> = { one: { x: 0, y: 0 }, two: { x: right, y: down } };
  const lanes = lanesOf(wires, cards);
  return wires.map((wire) => {
    const [from, to] = endsOf(wire, cards, (name) => places[name]!)!;
    const lane = lanes.get(wire);
    const points = pointsOf(from, to, detourOf(from, to, others, lane), lane);
    const [, line, arrow] = wayOf(points, ARROW).split("M") as [string, string, string];
    const [start, ...bends] = line.split("C").map((text) => pointsIn(text));
    let before = start![0]!;
    const along = bends.flatMap(([b, c, d]) => {
      const a = before;
      before = d!;
      return Array.from({ length: 200 }, (_, i) => i / 199).map((t) => {
        const u = 1 - t;
        const mix = (of: "x" | "y") =>
          u ** 3 * a[of] + 3 * u * u * t * b![of] + 3 * u * t * t * c![of] + t ** 3 * d![of];
        return { x: mix("x"), y: mix("y") };
      });
    });
    return { wire, points, along, arrow: pointsIn(arrow) };
  });
}

const pointsIn = (text: string): Point[] => {
  const numbers = text.split(/[ L]/).map(Number);
  return numbers.flatMap((x, i) => (i % 2 === 0 ? [{ x, y: numbers[i + 1]! }] : []));
};

const between = (some: Point[], others: Point[]) =>
  Math.min(...some.map((a) => Math.min(...others.map((b) => Math.hypot(a.x - b.x, a.y - b.y)))));

test("wires between the same two cards never touch, wherever the cards are", () => {
  for (const names of [["a", "b"], ["b", "d"], NAMES]) {
    for (const down of [-600, -200, -40, -20, 0, 20, 40, 200, 600]) {
      const drawn = draw(names.map((name) => wire(name)), down);
      drawn.forEach((one, i) => drawn.slice(i + 1).forEach((two) => {
        const what = `${one.wire.result} and ${two.wire.result}, ${down} down`;
        assert(between(one.along, two.along) > 8, `${what}: ${between(one.along, two.along)}`);
        assert(between(one.arrow, two.along) > 3 && between(two.arrow, one.along) > 3, what);
      }));
    }
  }
});

test("the arrows of wires that have to cross keep apart", () => {
  for (const down of [-200, 0, 200]) {
    const [one, two] = draw([wire("a", "b"), wire("b", "a")], down);
    assert(between(one!.arrow, two!.arrow) > 4, `${down}: ${between(one!.arrow, two!.arrow)}`);
  }
});

test("wires that go around the same card do not lie on each other", () => {
  const drawn = draw([wire("a"), wire("b")], 0, [{ x: 280, y: 0, width: 140, height: 200 }], 600);
  assert(drawn.every(({ points }) => points.length === 4));
  assert(between(drawn[0]!.along, drawn[1]!.along) > 4);
  assert(between(drawn[0]!.arrow, drawn[1]!.arrow) > 4);
});

test("a wire alone is drawn as before, and a click finds the one that is drawn there", () => {
  const cards = new Map([["one", card("one", [], NAMES)], ["two", card("two", NAMES, [])]]);
  assert.equal(lanesOf([wire("a")], cards).size, 0);
  const drawn = draw([wire("a"), wire("b")], 400);
  for (const { wire, along } of drawn) {
    const ways = drawn.map(({ wire, points }) => [wire, points] as const);
    assert.equal(wireAt(along[100]!, ways, 3), wire);
  }
});
