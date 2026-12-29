// Which part of the board can be seen, and how large. A point of the board is at
// `point * zoom + view` in the window. Knows nothing of the page.

import type { Box, Point, Size } from "./grid.ts";

export type View = Point & { zoom: number };

export const SMALLEST = 0.1;
export const LARGEST = 2;

/** Below this, the small words on a card cannot be read, and it shows only a few large ones. */
const WHOLE = 0.5;
export const isSimple = ({ zoom }: View): boolean => zoom < WHOLE;

/** Air around the cards if all are shown, in pixels of the window. */
const EDGE = 20;

export const toBoard = (view: View, at: Point): Point => ({
  x: (at.x - view.x) / view.zoom,
  y: (at.y - view.y) / view.zoom,
});

export const toWindow = (view: View, at: Point): Point => ({
  x: at.x * view.zoom + view.x,
  y: at.y * view.zoom + view.y,
});

export const moved = (view: View, by: Point): View => ({
  x: view.x + by.x,
  y: view.y + by.y,
  zoom: view.zoom,
});

/** Makes the board larger or smaller, and keeps the given point of the window in place. */
export function zoomed(view: View, factor: number, at: Point): View {
  const zoom = Math.min(LARGEST, Math.max(SMALLEST, view.zoom * factor));
  const still = toBoard(view, at);
  return { x: at.x - still.x * zoom, y: at.y - still.y * zoom, zoom };
}

/** Shows all boxes in the middle, never larger than 100%. */
export function showingAll(boxes: readonly Box[], size: Size): View {
  if (boxes.length === 0) return { x: 0, y: 0, zoom: 1 };
  const left = Math.min(...boxes.map((box) => box.x));
  const top = Math.min(...boxes.map((box) => box.y));
  const width = Math.max(...boxes.map((box) => box.x + box.width)) - left;
  const height = Math.max(...boxes.map((box) => box.y + box.height)) - top;
  const fits = Math.min((size.width - 2 * EDGE) / width, (size.height - 2 * EDGE) / height);
  const zoom = Math.min(1, Math.max(SMALLEST, fits));
  return {
    x: Math.round((size.width - width * zoom) / 2 - left * zoom),
    y: Math.round((size.height - height * zoom) / 2 - top * zoom),
    zoom,
  };
}

/** Moves as little as possible until the box can be seen. */
export function revealing(view: View, box: Box, size: Size): View {
  const start = toWindow(view, box);
  const by = (from: number, length: number, space: number) => {
    const before = EDGE - from;
    const after = from + length - (space - EDGE);
    // If it is larger than the window, its start counts.
    if (before > 0 || length > space - 2 * EDGE) return before;
    return after > 0 ? -after : 0;
  };
  const x = by(start.x, box.width * view.zoom, size.width);
  const y = by(start.y, box.height * view.zoom, size.height);
  return x === 0 && y === 0 ? view : moved(view, { x, y });
}

/** How far the board moves so that most cards stay where they are in the window. One that is
 * new or goes can move all others, because their places follow from each other. */
export function shiftOfMost(before: ReadonlyMap<string, Point>, now: ReadonlyMap<string, Point>): Point {
  const counts = new Map<string, { by: Point; times: number }>();
  let all = 0;
  for (const [name, { x, y }] of now) {
    const old = before.get(name);
    if (!old) continue;
    all += 1;
    const by = { x: old.x - x, y: old.y - y };
    const key = `${by.x} ${by.y}`;
    const found = counts.get(key) ?? { by, times: 0 };
    found.times += 1;
    counts.set(key, found);
  }
  const most = [...counts.values()].find(({ times }) => times > all / 2);
  return most?.by ?? { x: 0, y: 0 };
}

/** Whether every box can be seen as a whole. */
export const showsEach = (view: View, boxes: readonly Box[], size: Size): boolean =>
  boxes.every((box) => {
    const { x, y } = toWindow(view, box);
    return x >= 0 && y >= 0 && x + box.width * view.zoom <= size.width && y + box.height * view.zoom <= size.height;
  });
