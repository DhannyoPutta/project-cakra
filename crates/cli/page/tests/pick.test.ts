import assert from "node:assert/strict";
import { test } from "node:test";
import { lineWith, nextLine, putBeside } from "../src/parts/pick.ts";

test("keys move within a list and never past its ends", () => {
  assert.equal(nextLine("ArrowDown", 0, 3), 1);
  assert.equal(nextLine("ArrowDown", 2, 3), 2);
  assert.equal(nextLine("ArrowUp", 0, 3), 0);
  assert.equal(nextLine("PageDown", 1, 30), 9);
  assert.equal(nextLine("End", 0, 30), 29);
  assert.equal(nextLine("Home", 7, 30), 0);
  assert.equal(nextLine("x", 0, 3), null);
});

test("letters find the line that begins with them", () => {
  const cities = ["Milan", "Oslo", "Osaka", "Rome"];
  assert.equal(lineWith("o", cities, 0), 1);
  // The same letter once more goes on to the next, and round again.
  assert.equal(lineWith("oo", cities, 1), 2);
  assert.equal(lineWith("o", cities, 2), 1);
  assert.equal(lineWith("os", cities, 1), 1);
  assert.equal(lineWith("osa", cities, 1), 2);
  assert.equal(lineWith("x", cities, 0), null);
  assert.equal(lineWith("x", [], 0), null);
});

test("a list opens where there is room for it", () => {
  const room = { width: 800, height: 600 };
  const own = { width: 200, height: 300 };
  assert.deepEqual(putBeside({ left: 100, top: 50, bottom: 80, width: 90 }, own, room), { left: 100, top: 84, most: 508 });
  // Above, if it does not fit below.
  assert.deepEqual(putBeside({ left: 100, top: 500, bottom: 530, width: 90 }, own, room), { left: 100, top: 196, most: 488 });
  // Never over the right edge.
  assert.equal(putBeside({ left: 750, top: 50, bottom: 80, width: 40 }, own, room).left, 592);
  // A long one gets as much as there is.
  assert.equal(putBeside({ left: 0, top: 290, bottom: 320, width: 90 }, { width: 200, height: 2000 }, room).top, 8);
});
