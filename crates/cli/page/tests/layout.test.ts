import assert from "node:assert/strict";
import { test } from "node:test";
import { endsOf, sizeOf, type Card, type Wire } from "../src/canvas/cards.ts";
import { detourOf, pointsOf } from "../src/canvas/detour.ts";
import { areTooClose, nearestPlace, SQUARE, type Box, type Point } from "../src/canvas/grid.ts";
import {
  isOnGrid, layoutOf, placing, snapping, type Changes, type Layout, type Place, type Saved,
} from "../src/canvas/layout.ts";
import { tidy } from "../src/canvas/tidy.ts";
import { chance } from "./chance.ts";
import { madeUp } from "../try/made-up.ts";
import { cafe } from "./cafe.ts";

const place = (part: Partial<Place>): Place => ({ after: null, before: null, by: [0, 0], ...part });

function lay(flow: { cards: readonly Card[]; wires: readonly Wire[] }, saved: Saved): Layout {
  return layoutOf(flow.cards, flow.wires, tidy(flow.cards, flow.wires), saved);
}

function apply(saved: Saved, changes: Changes): Saved {
  const next = new Map(saved);
  for (const [name, place] of changes) place ? next.set(name, place) : next.delete(name);
  return next;
}

const boxesOf = ({ cards, places }: Layout) =>
  new Map([...cards].map(([name, card]): [string, Box] => [name, { ...places.get(name)!, ...sizeOf(card) }]));

test("a card keeps its distance to the step before it, also with a new step in between", () => {
  const { cards, wires } = cafe();
  const layout = lay({ cards, wires }, new Map());
  const at = layout.places.get("chart")!;
  const changes = placing(layout, "chart", { x: at.x + 2 * SQUARE, y: at.y - 3 * SQUARE });
  assert.deepEqual([...changes.keys()], ["chart"]);
  const saved = apply(new Map(), changes);
  assert.equal(saved.get("chart")!.after, "daily");

  // A new step between the data and `daily`.
  const clean = { ...cards.find(({ name }) => name === "daily")!, name: "clean" };
  const more = wires.flatMap((wire) =>
    wire.to === "daily" ? [{ ...wire, to: "clean" }, { ...wire, from: "clean" }] : [wire]);
  const [before, after] = [lay({ cards, wires }, saved), lay({ cards: [...cards, clean], wires: more }, saved)];
  const between = ({ places }: Layout) => {
    const [daily, chart] = [places.get("daily")!, places.get("chart")!];
    return { x: chart.x - daily.x, y: chart.y - daily.y };
  };
  assert.deepEqual(between(after), between(before));
  assert(after.places.get("chart")!.x > before.places.get("chart")!.x);
});

test("whatever is moved, only that card moves, and it is there again after loading", () => {
  for (const count of [2, 5, 14, 40]) {
    const flow = madeUp(count);
    const random = chance(count + 3);
    let saved: Saved = new Map();
    for (let i = 0; i < 60; i += 1) {
      const isSnapping = random(3) > 0;
      const layout = lay(flow, saved);
      const card = flow.cards[random(count)]!;
      const wanted = { x: random(1500) - 200, y: random(1200) - 200, ...sizeOf(card) };
      const others = [...boxesOf(layout)].filter(([name]) => name !== card.name).map(([, box]) => box);
      const at = nearestPlace(wanted, others, isSnapping);
      saved = apply(saved, placing(layout, card.name, at));
      const next = lay(flow, saved);
      for (const [name, was] of layout.places) {
        const is = next.places.get(name)!;
        const should = name === card.name ? at : was;
        // Saved in hundredths of a square, each from the one before it.
        const far = Math.hypot(is.x - should.x, is.y - should.y);
        assert(far < 1, `${count} cards, move ${i} of ${card.name}: ${name} is ${far} off`);
      }
    }
    // Snapping again puts every card on the grid, and none on another.
    const snapped = apply(saved, snapping(lay(flow, saved)));
    assert(isOnGrid(snapped));
    const all = [...boxesOf(lay(flow, snapped)).values()];
    all.forEach((box, i) => {
      assert(box.x % SQUARE === 0 && box.y % SQUARE === 0, JSON.stringify(box));
      assert(!all.slice(i + 1).some((other) => areTooClose(box, other)));
    });
  }
});

test("a card that goes back to where it would be by itself is not saved any more", () => {
  const flow = cafe();
  const start = lay(flow, new Map());
  const saved = apply(new Map(), placing(start, "chart", { x: 2000, y: 0 }));
  assert.equal(saved.size, 1);
  assert.equal(apply(saved, placing(lay(flow, saved), "chart", start.places.get("chart")!)).size, 0);
});

test("strange places do no harm", () => {
  const flow = cafe();
  const home = lay(flow, new Map()).places;
  const at = (saved: [string, Place][]) => lay(flow, new Map(saved)).places;
  assert.deepEqual(at([["chart", place({ after: "nobody", by: [3, 3] })]]), home);
  assert.deepEqual(at([["nobody", place({ after: "chart", by: [3, 3] })]]), home);
  // Each next to the other, after two people moved them. Both are shown.
  const circle = at([["daily", place({ after: "sales" })], ["sales", place({ before: "daily" })]]);
  assert.equal(circle.size, home.size);
  assert.equal(at([["daily", place({ after: "daily" })]]).size, home.size);
  // Two cards at the same place.
  const same = lay(flow, new Map(["chart", "shopping"].map((name) => [name, place({ after: "forecast", by: [4, 0] })])));
  const [chart, shopping] = [boxesOf(same).get("chart")!, boxesOf(same).get("shopping")!];
  assert(!areTooClose(chart, shopping));
});

/** Looks at the wire as it is drawn, in finer steps than the code does. */
function isBehind(points: readonly Point[], box: Box): boolean {
  return points.slice(1).some((to, i) => {
    const from = points[i]!;
    return Array.from({ length: 301 }, (_, part) => part / 300).some((t) => {
      const u = 1 - t;
      const mix = (a: number, b: number, c: number, d: number) =>
        u ** 3 * a + 3 * u * u * t * b + 3 * u * t * t * c + t ** 3 * d;
      const x = mix(from.x, from.x + 30, to.x - 30, to.x);
      const y = mix(from.y, from.y, to.y, to.y);
      // A corner that is only touched is nothing that anybody sees.
      return x > box.x + 1 && x < box.x + box.width - 1 && y > box.y + 1 && y < box.y + box.height - 1;
    });
  });
}

/** How many wires run behind a card, and how many there are. */
function behind(layout: Layout, withDetours = true): [number, number] {
  const boxes = boxesOf(layout);
  let found = 0;
  for (const wire of layout.wires) {
    const [from, to] = endsOf(wire, layout.cards, (name) => boxes.get(name)!)!;
    const others = [...boxes].filter(([name]) => name !== wire.from && name !== wire.to).map(([, box]) => box);
    const points = pointsOf(from, to, withDetours ? detourOf(from, to, others) : null);
    if (others.some((box) => isBehind(points, box))) found += 1;
  }
  return [found, layout.wires.length];
}

test("after tidying, no wire runs behind a card", () => {
  const { cards, wires } = choice();
  assert.deepEqual(behind(lay({ cards, wires }, new Map()), false), [1, 6]);
  assert.deepEqual(behind(lay({ cards, wires }, new Map())), [0, 6]);
  assert.equal(behind(lay(cafe(), new Map()))[0], 0);
  for (const count of [5, 9, 14, 30, 60]) {
    assert.equal(behind(lay(madeUp(count), new Map()))[0], 0, `${count} cards`);
  }
  // Known limit: a wire goes around on one level only, which is not always enough.
  // How often depends on the widths of the cards, so on every word on them (0 to 7 of these).
  for (const count of [120, 200, 230]) {
    const [found, all] = behind(lay(madeUp(count), new Map()));
    assert(found / all < 0.03, `${found} of ${all} wires, ${count} cards`);
  }
});

/** A project with a yes/no choice, as in the tests in browsers. */
function choice() {
  const table = (name: string) => ({ name, shape: "table" as const });
  const card = (name: string, inputs: string[]): Card => ({
    name, kind: "sql", grade: null, growth: null, work: null, inputs: inputs.map(table),
    results: [table("output")], knobs: [], look: null, foot: { mark: "", tone: null, text: "not run yet" },
  });
  const wire = (from: string, to: string, label: string | null = null): Wire => ({
    from, to, label, result: "output", input: label === null ? from : null,
  });
  return {
    cards: [
      card("sales", []), card("numbered", ["sales"]), card("many", ["numbered"]),
      card("total", ["numbered"]), card("nothing", ["numbered"]),
    ],
    wires: [
      wire("sales", "numbered"), wire("numbered", "many"), wire("numbered", "total"),
      wire("numbered", "nothing"), wire("many", "total", "yes"), wire("many", "nothing", "no"),
    ],
  };
}
