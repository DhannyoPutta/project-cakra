import assert from "node:assert/strict";
import { test } from "node:test";
import {
  isSimple, LARGEST, revealing, shiftOfMost, showingAll, showsEach, SMALLEST, toBoard, toWindow, zoomed,
} from "../src/canvas/view.ts";
import { turned, type Turn } from "../src/canvas/wheel.ts";
import { chance } from "./chance.ts";

const START = { x: 0, y: 0, zoom: 1 };
const AT = { x: 300, y: 200 };

const turn = (part: Partial<Turn>): Turn => ({
  deltaMode: 0, deltaX: 0, deltaY: 0, ctrlKey: false, metaKey: false, shiftKey: false, ...part,
});

test("zooming keeps the point under the pointer in place", () => {
  const random = chance(7);
  let view = START;
  for (let i = 0; i < 2000; i += 1) {
    const at = { x: random(1440), y: random(900) };
    const before = toBoard(view, at);
    view = zoomed(view, 0.7 + random(700) / 1000, at);
    const after = toWindow(view, before);
    assert(Math.hypot(after.x - at.x, after.y - at.y) < 0.5);
    assert(view.zoom >= SMALLEST && view.zoom <= LARGEST);
  }
});

test("all cards can be seen, and few cards are not made larger", () => {
  const size = { width: 1000, height: 600 };
  const far = [
    { x: -3000, y: 0, width: 100, height: 100 },
    { x: 2000, y: 900, width: 100, height: 100 },
  ];
  const view = showingAll(far, size);
  for (const box of far) {
    const start = toWindow(view, box);
    const end = toWindow(view, { x: box.x + box.width, y: box.y + box.height });
    assert(start.x >= 0 && start.y >= 0 && end.x <= size.width && end.y <= size.height);
  }
  assert.equal(showingAll([{ x: 0, y: 0, width: 100, height: 100 }], size).zoom, 1);
  assert.deepEqual(showingAll([], size), START);
});

test("a card outside the window is brought into it, and one inside moves nothing", () => {
  const size = { width: 1000, height: 600 };
  const inside = { x: 100, y: 100, width: 100, height: 100 };
  assert.equal(revealing(START, inside, size), START);
  assert.deepEqual(revealing(START, { ...inside, x: 1500 }, size), { x: -620, y: 0, zoom: 1 });
  assert.deepEqual(revealing(START, { ...inside, y: -80 }, size), { x: 0, y: 100, zoom: 1 });
});

test("most cards stay where they are when others come, go or are moved", () => {
  const at = (...all: [string, number, number][]) => new Map(all.map(([name, x, y]) => [name, { x, y }]));
  const before = at(["a", 0, 0], ["b", 200, 0], ["c", 400, 0], ["d", 400, 90]);
  assert.deepEqual(shiftOfMost(before, at(["a", 0, 60], ["b", 200, 60], ["c", 400, 60], ["new", 400, 0])), { x: 0, y: -60 });
  assert.deepEqual(shiftOfMost(before, at(["a", 30, 0], ["b", 200, 0], ["c", 400, 0], ["d", 400, 90])), { x: 0, y: 0 });
  // Nobody knows which ones matter if each goes somewhere else, as with "Tidy up".
  assert.deepEqual(shiftOfMost(before, at(["a", 30, 0], ["b", 200, 10], ["c", 400, 0], ["d", 400, 70])), { x: 0, y: 0 });
  assert.deepEqual(shiftOfMost(before, new Map()), { x: 0, y: 0 });
});

test("each card is seen as a whole or not", () => {
  const box = { x: 10, y: 10, width: 100, height: 50 };
  const size = { width: 120, height: 60 };
  assert.equal(showsEach(START, [box], size), true);
  assert.equal(showsEach({ ...START, y: 1 }, [box], size), false);
  assert.equal(showsEach({ ...START, x: -11 }, [box], size), false);
});

test("the wheel of a mouse zooms", () => {
  const chrome = turn({ deltaY: -100, wheelDeltaY: 120 });
  const firefox = turn({ deltaMode: 1, deltaY: -3, wheelDeltaY: 120 });
  for (const one of [chrome, firefox]) {
    const view = turned(START, one, AT);
    assert.equal(view.zoom, 1.2);
    assert.deepEqual(toWindow(view, AT), AT);
  }
});

test("shift and the wheel of a mouse go sideways", () => {
  const view = turned(START, turn({ deltaY: 100, wheelDeltaY: -120, shiftKey: true }), AT);
  assert.deepEqual(view, { x: -100, y: 0, zoom: 1 });
});

test("two fingers on a touchpad move the board", () => {
  const slow = turn({ deltaX: 3, deltaY: 12, wheelDeltaY: -36 });
  assert.deepEqual(turned(START, slow, AT), { x: -3, y: -12, zoom: 1 });
  // Chrome gives three units for a pixel, so 40 pixels look like a notch.
  const quick = turn({ deltaY: 40, wheelDeltaY: -120 });
  assert.deepEqual(turned(START, quick, AT), { x: 0, y: -40, zoom: 1 });
});

test("pinching zooms smoothly", () => {
  const view = turned(START, turn({ deltaY: -10, wheelDeltaY: 30, ctrlKey: true }), AT);
  assert(view.zoom > 1.05 && view.zoom < 1.15);
  assert.deepEqual(toWindow(view, toBoard(START, AT)), AT);
});

test("cards are simple only below half of the real size", () => {
  assert.deepEqual([0.1, 0.49, 0.5, 1, 2].map((zoom) => isSimple({ x: 0, y: 0, zoom })), [true, true, false, false, false]);
});
