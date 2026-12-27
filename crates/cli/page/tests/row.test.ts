// Which project the page shows when others open and close.

import assert from "node:assert/strict";
import { test } from "node:test";
import { endsOf, markOf, tabOf, type Row } from "../src/tabs/row.ts";

const row = (tabs: number[], at: number, times: number): Row => ({
  tabs: tabs.map((at) => ({ at, name: `p${at}`, folder: `/p${at}`, is: null })),
  wanted: { at, times },
  panel: { side: "bottom", is_hidden: false, height: 280, width: 420 },
  has_terminal: false,
});

test("the page starts where it was, or at the project that was opened last", () => {
  assert.equal(tabOf(null, row([1, 2, 3], 2, 5), null), 2);
  assert.equal(tabOf(null, row([1, 2, 3], 2, 5), 3), 3);
  // That one is not there any more.
  assert.equal(tabOf(null, row([1, 2, 3], 2, 5), 9), 2);
  assert.equal(tabOf(null, row([1, 3], 2, 5), null), 3);
  assert.equal(tabOf(null, row([], 2, 5), 2), null);
});

test("the page goes to a project that somebody opens, and only once", () => {
  const before = row([1], 1, 1);
  const now = row([1, 2], 2, 2);
  assert.equal(tabOf(before, now, 1), 2);
  assert.equal(tabOf(now, now, 1), 1);
  // It was open already.
  assert.equal(tabOf(now, row([1, 2], 1, 3), 2), 1);
});

test("a project that closes gives its place to the next one", () => {
  const before = row([1, 2, 3], 3, 3);
  assert.equal(tabOf(before, row([1, 3], 3, 3), 2), 3);
  assert.equal(tabOf(before, row([1, 2], 3, 3), 3), 2);
  assert.equal(tabOf(before, row([2, 3], 3, 3), 3), 3);
  assert.equal(tabOf(before, row([], 3, 3), 3), null);
});

test("a tab says in words what goes on", () => {
  const tab = row([1], 1, 1).tabs[0]!;
  assert.equal(markOf(tab), null);
  const words = (["running", "asks", "failed", "mistakes"] as const).map((is) => markOf({ ...tab, is })!.word);
  assert.deepEqual(words, ["running", "asks you", "failed", "has mistakes"]);
});

test("projects with the same name show the end of their folder, as much as tells them apart", () => {
  const ends = (...tabs: [string | null, string][]) => {
    const row = tabs.map(([name, folder], at) => ({ at, name, folder, is: null }));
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
