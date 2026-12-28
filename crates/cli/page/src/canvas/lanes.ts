// Several wires between the same two cards. Each gets a lane of its own, so that no wire and no
// arrow lies on another.

import { inputPoint, resultPoint, type Card, type Wire } from "./cards.ts";

export type Lane = {
  /** How far it is from the middle of all of them. The highest wire has the least. */
  aside: number;
  /** How much more than this wire all of them go down on average. The card where they end is
   * above or below for all of them, so they all bend to the same side. */
  more: number;
};

/** So that their steep parts are about 14 pixels apart. */
const APART = 18;
/** All lanes together are no wider than this, or a wire would bend before it starts. */
const MOST = 56;

const CORNER = { x: 0, y: 0 };

/** Only for the wires that need one. */
export function lanesOf(wires: readonly Wire[], cards: ReadonlyMap<string, Card>): Map<Wire, Lane> {
  const groups = new Map<string, { wire: Wire; start: number; end: number }[]>();
  for (const wire of wires) {
    const [from, to] = [cards.get(wire.from), cards.get(wire.to)];
    if (!from || !to) continue;
    const key = JSON.stringify([wire.from, wire.to]);
    const start = resultPoint(from, CORNER, wire.result).y;
    const end = inputPoint(to, CORNER, wire.input).y;
    groups.set(key, [...(groups.get(key) ?? []), { wire, start, end }]);
  }
  const lanes = new Map<Wire, Lane>();
  for (const group of groups.values()) {
    if (group.length < 2) continue;
    group.sort((a, b) => a.start - b.start || a.end - b.end);
    const apart = Math.min(APART, MOST / (group.length - 1));
    const mean = group.reduce((sum, { start, end }) => sum + end - start, 0) / group.length;
    group.forEach(({ wire, start, end }, i) => {
      lanes.set(wire, { aside: (i - (group.length - 1) / 2) * apart, more: mean - (end - start) });
    });
  }
  return lanes;
}
