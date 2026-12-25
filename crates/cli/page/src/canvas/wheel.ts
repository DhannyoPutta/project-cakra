// What turning the wheel or two fingers on a touchpad mean. Browsers report both as the same
// event and do not say which device it was.
//
// - Pinching comes with Ctrl in every browser, also if nobody holds that key: zoom.
// - The wheel of a mouse turns in notches, straight up or down: zoom.
// - Everything else is two fingers on a touchpad: move the board.

import type { Point } from "./grid.ts";
import { moved, zoomed, type View } from "./view.ts";

export type Turn = {
  /** 0 for pixels, 1 for lines, 2 for pages. */
  deltaMode: number;
  deltaX: number;
  deltaY: number;
  /** Not in the standard, but every browser has it: 120 for a notch, up is positive. */
  wheelDeltaY?: number;
  ctrlKey: boolean;
  metaKey: boolean;
  shiftKey: boolean;
};

const NOTCH = 120;

/** The fewest pixels that a notch moves. Two slow fingers give less. */
const FEWEST = 50;

/** How much larger one notch makes the board. */
const PER_NOTCH = 1.2;

/** A line, for browsers that count in lines. */
const LINE = 20;

function isNotch(turn: Turn): boolean {
  if (turn.deltaX !== 0 || turn.deltaY === 0) return false;
  if (turn.deltaMode !== 0) return true;
  const units = Math.abs(turn.wheelDeltaY ?? 0);
  return units >= NOTCH && units % NOTCH === 0 && Math.abs(turn.deltaY) >= FEWEST;
}

export function turned(view: View, turn: Turn, at: Point): View {
  const isMouse = isNotch(turn);
  if (isMouse && !turn.shiftKey) {
    // Some mice report several notches at once.
    const notches = Math.max(1, Math.round(Math.abs(turn.wheelDeltaY ?? NOTCH) / NOTCH));
    return zoomed(view, PER_NOTCH ** (-Math.sign(turn.deltaY) * Math.min(notches, 3)), at);
  }
  const unit = turn.deltaMode === 0 ? 1 : LINE;
  const by = { x: -turn.deltaX * unit, y: -turn.deltaY * unit };
  if (turn.ctrlKey || turn.metaKey) return zoomed(view, Math.exp(by.y / 100), at);
  // Shift makes the wheel of a mouse go sideways. Some systems do that themselves.
  return moved(view, isMouse ? { x: by.y, y: 0 } : by);
}
