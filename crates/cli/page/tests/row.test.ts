// Which project the page shows when others open and close.

import assert from "node:assert/strict";
import { test } from "node:test";
import { endsOf, markOf, type Row } from "../src/tabs/row.ts";
import { none, put, read, settled, showing, waysOf, type Sides } from "../src/tabs/sides.ts";

const row = (tabs: number[], at: number, times: number): Row => ({
  tabs: tabs.map((at) => ({ at, name: `p${at}`, folder: `/p${at}`, is: null, mistakes: 0 })),
  wanted: { at, times },
  arrangement: { is_hidden: false, areas: { is: "cards" } },
  has_terminal: false,
});

/** One row with these, of which `on` shows. */
const one = (tabs: number[], on: number): Sides => ({ all: [{ tabs, on }], active: 0 });
const two = (left: number[], on: number, right: number[], other: number, active = 0): Sides =>
  ({ all: [{ tabs: left, on }, { tabs: right, on: other }], active });

test("the page starts where it was, or at the project that was opened last", () => {
  const now = row([1, 2, 3], 2, 5);
  assert.deepEqual(settled(none, null, now), one([1, 2, 3], 2));
  assert.deepEqual(settled(one([1, 2, 3], 3), null, now), one([1, 2, 3], 3));
  // That one is not there any more.
  assert.deepEqual(settled(one([9], 9), null, now), one([1, 2, 3], 2));
  assert.deepEqual(settled(none, null, row([1, 3], 2, 5)), one([1, 3], 3));
  assert.deepEqual(settled(one([2], 2), null, row([], 2, 5)), none);
  // In the window it is kept as a text.
  assert.deepEqual(read(JSON.stringify(two([1], 1, [2, 3], 3, 1))), two([1], 1, [2, 3], 3, 1));
  for (const text of [null, "", "2", "{}", '{"all":[{"tabs":[1]}],"active":0}', '{"all":[{"tabs":[1],"on":1}],"active":1}']) assert.deepEqual(read(text), none);
});

test("the page goes to a project that somebody opens, and only once", () => {
  const before = row([1], 1, 1);
  const now = row([1, 2], 2, 2);
  assert.deepEqual(settled(one([1], 1), before, now), one([1, 2], 2));
  assert.deepEqual(settled(one([1, 2], 1), now, now), one([1, 2], 1));
  // It was open already.
  assert.deepEqual(settled(one([1, 2], 2), now, row([1, 2], 1, 3)), one([1, 2], 1));
  // It opens where somebody did something last.
  assert.deepEqual(settled(two([1], 1, [2], 2, 1), now, row([1, 2, 3], 3, 3)), two([1], 1, [2, 3], 3, 1));
  assert.deepEqual(settled(two([1], 1, [2, 3], 3, 1), row([1, 2, 3], 3, 3), row([1, 2, 3], 1, 4)), two([1], 1, [2, 3], 3, 0));
});

test("a project that closes gives its place to the next one", () => {
  const before = row([1, 2, 3], 3, 3);
  const after = (tabs: number[], on: number) => settled(one([1, 2, 3], on), before, row(tabs, 3, 3));
  assert.deepEqual(after([1, 3], 2), one([1, 3], 3));
  assert.deepEqual(after([1, 2], 3), one([1, 2], 2));
  assert.deepEqual(after([2, 3], 3), one([2, 3], 3));
  assert.deepEqual(after([], 3), none);
  // Without any project, a row is gone.
  assert.deepEqual(settled(two([1, 2], 1, [3], 3, 1), before, row([1, 2], 3, 3)), one([1, 2], 1));
});

test("two projects stand next to each other", () => {
  const now = row([1, 2, 3], 3, 3);
  const single = one([1, 2, 3], 3);
  assert.deepEqual(waysOf(single, 3), ["left", "right"]);
  assert.deepEqual(waysOf(one([1], 1), 1), []);
  const next = put(single, 3, "right", now);
  assert.deepEqual(next, two([1, 2], 2, [3], 3, 1));
  assert.deepEqual(put(single, 1, "left", now), two([1], 1, [2, 3], 3, 0));
  assert.deepEqual([waysOf(next, 1), waysOf(next, 3)], [["right"], ["left"]]);
  // In the order in which they opened.
  assert.deepEqual(put(next, 1, "right", now), two([2], 2, [1, 3], 1, 1));
  // The last one takes its row along.
  assert.deepEqual(put(next, 3, "left", now), one([1, 2, 3], 3));
  assert.deepEqual(showing(next, 1), two([1, 2], 1, [3], 3, 0));
  // It closed while its menu was open.
  for (const sides of [single, next]) {
    assert.deepEqual(waysOf(sides, 9), []);
    assert.equal(put(sides, 9, "left", now), sides);
    assert.equal(put(sides, 9, "right", now), sides);
  }
});

test("a tab says in words what goes on", () => {
  const tab = row([1], 1, 1).tabs[0]!;
  assert.equal(markOf(tab), null);
  const words = (["running", "asks", "failed", "mistakes"] as const).map((is) => markOf({ ...tab, is, mistakes: 1 })!.word);
  assert.deepEqual(words, ["running", "asks you", "failed", "1 mistake"]);
  assert.equal(markOf({ ...tab, is: "mistakes", mistakes: 3 })!.word, "3 mistakes");
});

test("projects with the same name show the end of their folder, as much as tells them apart", () => {
  const ends = (...tabs: [string | null, string][]) => {
    const row = tabs.map(([name, folder], at) => ({ at, name, folder, is: null, mistakes: 0 }));
    const found = endsOf(row);
    return row.map(({ at }) => found.get(at) ?? null);
  };
  assert.deepEqual(ends(["cafe", "/home/you/work/cafe"], ["cafe", "/home/you/downloads/cafe"], ["restock", "/home/you/work/restock"]), [
    "work/cafe",
    "downloads/cafe",
    null,
  ]);
  // The folders have other names already.
  assert.deepEqual(ends(["cafe", "/you/old"], ["cafe", "/you/new"]), ["old", "new"]);
  assert.deepEqual(ends(["cafe", "/a/x/cafe"], ["cafe", "/b/x/cafe"], ["cafe", "/b/y/cafe"]), ["a/x/cafe", "b/x/cafe", "y/cafe"]);
  assert.deepEqual(ends(["cafe", "/cafe"], ["cafe", "/you/cafe"]), ["/cafe", "you/cafe"]);
  assert.deepEqual(ends(["cafe", "C:\\work\\cafe"], ["cafe", "D:\\work\\cafe"]), ["C:\\work\\cafe", "D:\\work\\cafe"]);
  // Nobody sees how many spaces there are.
  assert.deepEqual(ends(["my cafe", "/a/one"], ["my  cafe ", "/a/two"]), ["one", "two"]);
  // One that cannot be read is called by its folder.
  assert.deepEqual(ends([null, "/a/cafe"], ["cafe", "/b/cafe"]), ["a/cafe", "b/cafe"]);
});
