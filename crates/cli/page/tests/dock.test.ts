// Where the panel goes and how large it gets.

import assert from "node:assert/strict";
import { test } from "node:test";
import { limits, sideAt, sized, type Place } from "../src/panel/dock.ts";

const room = { width: 1400, height: 700 };
const place: Place = { side: "bottom", is_hidden: false, height: 280, width: 420 };

test("the panel is never so small or so large that something is gone", () => {
  assert.equal(sized(place, 300.4, room).height, 300);
  assert.equal(sized(place, -50, room).height, 110);
  assert.equal(sized(place, 5000, room).height, 528);
  assert.equal(sized({ ...place, side: "right" }, 5000, room).width, 1140);
  // Each side keeps its own size.
  assert.deepEqual(sized({ ...place, side: "right" }, 500, room), { ...place, side: "right", width: 500 });
  // Without enough room for both, the smallest wins, or it could not be used at all.
  const [least, most] = limits("bottom", { width: 300, height: 100 });
  assert.equal(least, most);
});

test("the panel goes to the side that is closer", () => {
  assert.equal(sideAt({ x: 1350, y: 300 }, room), "right");
  assert.equal(sideAt({ x: 700, y: 650 }, room), "bottom");
  assert.equal(sideAt({ x: 100, y: 100 }, room), "bottom");
  // Also outside of the window.
  assert.equal(sideAt({ x: 1500, y: 600 }, room), "right");
  assert.equal(sideAt({ x: 700, y: 900 }, room), "bottom");
});
