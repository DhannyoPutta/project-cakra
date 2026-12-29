// Where cards are when the user moved some of them by hand. Such a card keeps its distance to
// a neighbour, and all others follow the wires. So a new step gets its place in the row, and
// what was placed by hand moves along. Knows nothing of the page.

import { heightOf, sizeOf, type Card, type Wire } from "./cards.ts";
import { freePlace, nearestPlace, SQUARE, type Box, type Point } from "./grid.ts";

/**
 * How far a card is from its neighbour, in squares: across from edge to edge, and down from
 * top to top. Without a neighbour, it is how far it is from where it would be by itself.
 */
export type Place = {
  /** It is to the right of this one. */
  after: string | null;
  /** It is to the left of this one. */
  before: string | null;
  by: readonly [number, number];
};

export type Saved = ReadonlyMap<string, Place>;
/** Nothing for a card means that it follows the wires again. */
export type Changes = ReadonlyMap<string, Place | null>;

export type Layout = {
  cards: ReadonlyMap<string, Card>;
  wires: readonly Wire[];
  /** Where all cards would be by themselves. */
  tidied: ReadonlyMap<string, Point>;
  saved: Saved;
  /** Where they are. */
  places: ReadonlyMap<string, Point>;
};

type Neighbour = { name: string; side: "after" | "before" };

const neighbourIn = ({ after, before }: Place): Neighbour | null =>
  after !== null ? { name: after, side: "after" }
  : before !== null ? { name: before, side: "before" }
  : null;

export function layoutOf(
  cards: readonly Card[],
  wires: readonly Wire[],
  tidied: ReadonlyMap<string, Point>,
  saved: Saved,
): Layout {
  const byName = new Map(cards.map((card) => [card.name, card]));
  const places = new Map<string, Point>();
  const taken: Box[] = [];
  const put = (card: Card, wanted: Point): Point => {
    // Another card may have grown, or be new. The one that was placed by hand gives way.
    const at = nearestPlace({ ...wanted, ...sizeOf(card) }, taken, false);
    taken.push({ ...at, ...sizeOf(card) });
    places.set(card.name, at);
    return at;
  };
  for (const card of cards) {
    if (!saved.has(card.name)) put(card, tidied.get(card.name)!);
  }
  const find = (card: Card, above: ReadonlySet<string>): Point => {
    const known = places.get(card.name);
    if (known) return known;
    const place = saved.get(card.name)!;
    const path = new Set(above).add(card.name);
    const next = neighbourIn(place);
    const own = tidied.get(card.name)!;
    if (next === null) return put(card, moved(own, place.by));
    const other = byName.get(next.name);
    // Two cards can each be next to the other, after two people moved them.
    if (!other || path.has(next.name)) return put(card, own);
    const start = startOf(next.side, find(other, path), other, card);
    const [across, down] = place.by;
    return put(card, moved(start, [next.side === "after" ? across : -across, down]));
  };
  for (const card of cards) find(card, new Set());
  return { cards: byName, wires, tidied, saved, places };
}

const moved = ({ x, y }: Point, [across, down]: readonly [number, number]): Point => ({
  x: x + across * SQUARE,
  y: y + down * SQUARE,
});

/** Where a card touches its neighbour, level with it. */
const startOf = (side: Neighbour["side"], at: Point, other: Card, card: Card): Point => ({
  x: side === "after" ? at.x + sizeOf(other).width : at.x - sizeOf(card).width,
  y: at.y,
});

/** What to save when a card goes to a place. Only this card moves. */
export function placing(layout: Layout, name: string, at: Point): Changes {
  const places = new Map(layout.places).set(name, at);
  const next = { ...layout, places };
  const own = layout.tidied.get(name)!;
  const isAtHome = own.x === at.x && own.y === at.y;
  const changes = new Map<string, Place | null>([
    [name, isAtHome ? null : describe(next, name, neighbourOf(layout, name))],
  ]);
  // Those that were placed next to it stay where they are.
  for (const [other, place] of layout.saved) {
    const beside = neighbourIn(place);
    if (other !== name && beside?.name === name && places.has(other)) {
      changes.set(other, describe(next, other, beside));
    }
  }
  return changes;
}

/** What to save for a new card that is fed by another one. Its first connection point, which is so
 * `low` on it, comes to this point. */
export function beside(layout: Layout, from: string, at: Point, isSnapping: boolean, low = heightOf(0)): Place {
  const other = layout.cards.get(from)!;
  const place = layout.places.get(from)!;
  const squares = (pixels: number) => {
    const far = pixels / SQUARE;
    return (isSnapping ? Math.round(far) : Math.round(100 * far) / 100) + 0;
  };
  const across = at.x - place.x - sizeOf(other).width;
  return { after: from, before: null, by: [squares(across), squares(at.y - low - place.y)] };
}

/** What to save so that every card stands on the grid again. */
export function snapping(layout: Layout): Changes {
  if (isOnGrid(layout.saved)) return new Map();
  const places = new Map(layout.places);
  const box = (name: string): Box => ({ ...places.get(name)!, ...sizeOf(layout.cards.get(name)!) });
  const names = [...layout.saved.keys()].filter((name) => places.has(name));
  for (const name of names) {
    const others = [...places.keys()].filter((other) => other !== name).map(box);
    places.set(name, freePlace(box(name), others));
  }
  const next = { ...layout, places };
  return new Map(
    names.map((name) => {
      const beside = neighbourIn(layout.saved.get(name)!);
      const isThere = beside === null || layout.cards.has(beside.name);
      return [name, describe(next, name, isThere ? beside : neighbourOf(layout, name))];
    }),
  );
}

/** Whether nobody placed a card between the lines. */
export const isOnGrid = (saved: Saved): boolean =>
  [...saved.values()].every(({ by }) => by.every(Number.isInteger));

function describe({ cards, places, tidied }: Layout, name: string, next: Neighbour | null): Place {
  const at = places.get(name)!;
  const start = next === null
    ? tidied.get(name)!
    : startOf(next.side, places.get(next.name)!, cards.get(next.name)!, cards.get(name)!);
  const squares = (pixels: number) => Math.round((100 * pixels) / SQUARE) / 100 + 0;
  const across = squares(at.x - start.x);
  return {
    after: next?.side === "after" ? next.name : null,
    before: next?.side === "before" ? next.name : null,
    by: [next?.side === "before" ? 0 - across + 0 : across, squares(at.y - start.y)],
  };
}

/** The first card that feeds this one, or else the first one that it feeds. */
function neighbourOf({ cards, wires, saved }: Layout, name: string): Neighbour | null {
  const all: Neighbour[] = [
    ...wires.filter(({ to }) => to === name).map(({ from }) => ({ name: from, side: "after" as const })),
    ...wires.filter(({ from }) => from === name).map(({ to }) => ({ name: to, side: "before" as const })),
  ];
  // One that is placed next to this card itself says nothing.
  const leadsBack = (start: string) => {
    const seen = new Set<string>();
    for (let at: string | undefined = start; at !== undefined && !seen.has(at); ) {
      if (at === name) return true;
      seen.add(at);
      const place = saved.get(at);
      at = place && neighbourIn(place)?.name;
    }
    return false;
  };
  // No step follows a chart, which can go at any time.
  return all.find((one) => cards.has(one.name) && !cards.get(one.name)!.chart && !leadsBack(one.name)) ?? null;
}
