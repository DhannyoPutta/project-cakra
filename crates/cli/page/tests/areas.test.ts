// Which tabs stand together, where they go and how large each area gets.

import assert from "node:assert/strict";
import { test } from "node:test";
import {
  evened, goalAt, laid, moved, named, nextStep, openIn, orderOf, picking, resized, tabsOf, TABS, usual, whole,
  onlyOfStep, type Part, type Seen, type Tab,
} from "../src/panel/areas.ts";

const room = { x: 0, y: 0, width: 1400, height: 712 };

/** Short, to compare: the cards are `#`, a row is `[a | b]` and a column `[a / b]`. */
const drawn = (part: Part): string =>
  part.is === "cards" ? "#"
  : part.is === "tabs" ? part.tabs.join(" ")
  : `[${part.parts.map(drawn).join(part.way === "row" ? " | " : " / ")}]`;

test("a tab goes next to an area or into its row, and what is empty goes away", () => {
  const next = moved(usual(), ["Code"], { beside: "Result", side: "left" });
  assert.equal(drawn(next), "[# / [Code | Result Setup Output Why Story Scratchpad Views History Proposals Terminal]]");
  // It joins the row at its usual place.
  const both = moved(next, ["Setup"], { into: "Code" });
  assert.equal(drawn(both), "[# / [Code Setup | Result Output Why Story Scratchpad Views History Proposals Terminal]]");
  assert.equal(drawn(moved(both, ["Code", "Setup"], { into: "Why" })), drawn(usual()));
  // Of the same way as the split around it, so it is one split.
  const below = moved(both, ["Terminal"], { beside: "cards", side: "top" });
  assert.equal(drawn(below), "[Terminal / # / [Code Setup | Result Output Why Story Scratchpad Views History Proposals]]");
  assert.deepEqual(below.is === "split" && below.sizes, [1.2, 1.8, 2]);
  // All of them at once, as when the whole row is dragged.
  assert.equal(drawn(moved(usual(), [...TABS], { beside: "cards", side: "right" })), `[# | ${TABS.join(" ")}]`);
  // Nothing got lost in any of them.
  for (const part of [next, both, below]) assert.deepEqual([...tabsOf(part)].sort(), [...TABS].sort());
});

test("a tab that came to the board later has a place in what was kept before", () => {
  const old: Part = { is: "split", way: "row", parts: [{ is: "tabs", tabs: ["Code"] }, { is: "cards" }, { is: "tabs", tabs: ["Result", "Why"] }], sizes: [1, 1, 1] };
  assert.equal(drawn(whole(old)), "[Code | # | Result Setup Output Why Story Scratchpad Views History Proposals Terminal]");
  assert.equal(drawn(whole({ is: "cards" })), drawn(usual()));
  const now = usual();
  assert.equal(whole(now), now);
});

test("everything fills the room and nothing is too small to use", () => {
  const part = moved(usual(), ["Code"], { beside: "Result", side: "left" });
  const { leaves, edges } = laid(part, room);
  assert.deepEqual(leaves.map(({ box }) => box), [
    { x: 0, y: 0, width: 1400, height: 420 },
    { x: 0, y: 432, width: 694, height: 280 },
    { x: 706, y: 432, width: 694, height: 280 },
  ]);
  assert.deepEqual(edges.map(({ box }) => box), [
    { x: 0, y: 420, width: 1400, height: 12 },
    { x: 694, y: 432, width: 12, height: 280 },
  ]);
  // Where there is little room, the least comes first.
  const small = laid(usual(), { ...room, height: 296 });
  assert.deepEqual(small.leaves.map(({ box }) => box.height), [172, 112]);
  const tiny = laid(part, { x: 0, y: 0, width: 300, height: 200 });
  assert(tiny.leaves.every(({ box }) => box.width > 100 && box.height > 60 && box.x + box.width <= 300));
  assert(tiny.edges.every(({ size, least, most }) => least <= size && size <= most));
});

test("a line moves only what is on both sides of it", () => {
  const part = moved(moved(usual(), ["Code"], { beside: "Result", side: "left" }), ["Terminal"], { beside: "Result", side: "right" });
  assert.equal(drawn(part), "[# / [Code | Result Setup Output Why Story Scratchpad Views History Proposals | Terminal]]");
  const widths = (part: Part) => laid(part, room).leaves.slice(1).map(({ box }) => box.width);
  assert.deepEqual(widths(part), [688, 344, 344]);
  const first = laid(part, room).edges[1];
  const other = resized(part, first!, 500.4, room);
  assert.deepEqual(widths(other), [500, 532, 344]);
  assert.deepEqual(widths(resized(part, first!, -50, room)), [220, 812, 344]);
  assert.deepEqual(widths(resized(part, first!, 5000, room)), [812, 220, 344]);
  // And back, the way it was at first.
  assert.deepEqual(widths(evened(other, laid(other, room).edges[1]!, room)), [516, 516, 344]);
  const low = resized(usual(), laid(usual(), room).edges[0]!, 200, room);
  assert.equal(laid(low, room).leaves[0]!.box.height, 200);
  const again = evened(low, laid(low, room).edges[0]!, room);
  assert.equal(laid(again, room).leaves[0]!.box.height, 420);
});

test("where the pointer is decides where a tab goes", () => {
  const now = laid(moved(usual(), ["Code", "Setup"], { beside: "Result", side: "left" }), room);
  const goal = (x: number, y: number, tabs = ["Code"] as ("Code" | "Setup")[]) => goalAt(now, tabs, { x, y });
  // Into the row, and into the middle of an area.
  assert.deepEqual(goal(720, 440)!.goal, { into: "Result" });
  assert.deepEqual(goal(1050, 570), { goal: { into: "Result" }, box: now.leaves[2]!.box });
  assert.deepEqual(goal(1390, 570), { goal: { beside: "Result", side: "right" }, box: { x: 1053, y: 432, width: 347, height: 280 } });
  assert.deepEqual(goal(1050, 710)!.goal, { beside: "Result", side: "bottom" });
  // Next to its own row, as long as something stays there.
  assert.deepEqual(goal(10, 600)!.goal, { beside: "Setup", side: "left" });
  assert.equal(goal(10, 600, ["Code", "Setup"]), null);
  // It is in this row already.
  assert.equal(goal(300, 440), null);
  // Never onto the cards, only next to them.
  assert.deepEqual(goal(700, 260), { goal: { beside: "cards", side: "bottom" }, box: { x: 0, y: 252, width: 1400, height: 168 } });
  assert.deepEqual(goal(30, 200)!.goal, { beside: "cards", side: "left" });
  // Also outside of the window.
  assert.deepEqual(goal(1500, 200)!.goal, { beside: "cards", side: "right" });
});

test("each area shows what was open there last", () => {
  const seen = { picked: [], before: [] };
  assert.equal(openIn([...TABS], orderOf(seen, false)), "Result");
  // If it failed, the reason is what one looks for, unless the user picked something.
  assert.equal(openIn([...TABS], orderOf(seen, true)), "Output");
  assert.equal(openIn([...TABS], orderOf({ ...seen, picked: ["Why"] }, true)), "Why");
  // What was picked in another area is no reason against it.
  assert.equal(openIn(["Result", "Output"], orderOf({ ...seen, picked: ["Code"] }, true)), "Output");
  // The next card: the result again, and next to it what was there.
  const left: Tab[] = ["Code", "Setup"];
  const right: Tab[] = ["Result", "Output", "Terminal"];
  const open = (seen: Seen) => [left, right].map((tabs) => openIn(tabs, orderOf(seen, false)));
  let now = picking(picking(picking(seen, "Code", left), "Setup", left), "Terminal", right);
  assert.deepEqual(open(now), ["Setup", "Terminal"]);
  assert.deepEqual(open(nextStep(onlyOfStep(now), null)), ["Setup", "Result"]);
  // Whoever is in the terminal stays there when another step shows without a click.
  assert.deepEqual(open(nextStep(now, null)), ["Setup", "Terminal"]);
  assert.deepEqual(open(nextStep(now, "Code")), ["Code", "Result"]);
  now = picking(now, "Output", right);
  assert.deepEqual(open(nextStep(now, null)), ["Setup", "Result"]);
  assert.equal(openIn(["Terminal"], orderOf(nextStep(now, null), false)), "Terminal");
  assert.equal(openIn([], orderOf(now, false)), null);
});

test("an area stays the same one as long as it shows the same", () => {
  const of = (...all: [Tab[], Tab][]) => all.map(([tabs, open]) => ({ tabs, open }));
  const start = named([], of([["Result", "Code", "Setup"], "Setup"]));
  const [first] = start.map(({ id }) => id);
  const idsOf = (areas: ReturnType<typeof named>) => areas.map(({ id }) => id);
  // Another tab of it is open, or one that was not open left.
  assert.deepEqual(idsOf(named(start, of([["Result", "Code", "Setup"], "Code"]))), [first]);
  const apart = named(start, of([["Result"], "Result"], [["Code", "Setup"], "Setup"]));
  assert.equal(apart[1]!.id, first);
  assert.notEqual(apart[0]!.id, first);
  // What is open takes everything along that was typed there.
  const moved = named(start, of([["Setup"], "Setup"], [["Result", "Code"], "Result"]));
  assert.equal(moved[0]!.id, first);
  assert.notEqual(moved[1]!.id, first);
  // Together again.
  const [left, right] = idsOf(moved);
  assert.deepEqual(idsOf(named(moved, of([["Result", "Code", "Setup"], "Setup"]))), [left]);
  assert.deepEqual(idsOf(named(moved, of([["Result", "Code", "Setup"], "Result"]))), [right]);
  assert.equal(new Set(idsOf(named(moved, of([["Setup"], "Setup"], [["Code"], "Code"], [["Result"], "Result"])))).size, 3);
});
