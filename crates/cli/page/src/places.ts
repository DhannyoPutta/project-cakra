// Where the cards are, and what the user did about it. A card moves at once, and the server
// is told afterwards. It keeps the places in small files of the project.

import { CHART_POINT, type Card, type Wire } from "./canvas/cards.ts";
import type { Point } from "./canvas/grid.ts";
import {
  beside, isOnGrid, layoutOf, placing, snapping, type Changes, type Place, type Saved,
} from "./canvas/layout.ts";
import { folded, roomFor } from "./canvas/room.ts";
import { tidy } from "./canvas/tidy.ts";
import { useEffect, useMemo, useRef, useState } from "./react.ts";
import { useServer } from "./at.ts";
import type { State } from "./state.ts";

export type Placing = {
  places: ReadonlyMap<string, Point>;
  put: (name: string, at: Point) => void;
  /** Where a new card goes that this one feeds, with its connection point here. */
  beside: (from: string, at: Point, isChart?: boolean) => Place;
  isSnapping: boolean;
  snap: (isSnapping: boolean) => void;
  /** Whether tidying was the last thing, so that it can be taken back. */
  isTidied: boolean;
  tidy: () => void;
  /** Why the places could not be saved. */
  trouble: string | null;
};

const changed = (saved: Saved, changes: Changes): Saved => {
  const next = new Map(saved);
  for (const [name, place] of changes) {
    if (place) next.set(name, place);
    else next.delete(name);
  }
  return next;
};

const textOf = (saved: Saved) => JSON.stringify([...saved].sort(([a], [b]) => (a < b ? -1 : 1)));

const savedIn = ({ places }: State): Saved => new Map(Object.entries(places));

/** Where the cards are that nobody can move. */
export function placesOf(state: State, cards: Card[], wires: Wire[]): ReadonlyMap<string, Point> {
  const flat = cards.map(folded);
  return roomFor(cards, layoutOf(flat, wires, tidy(flat, wires), savedIn(state)).places);
}

export function usePlaces(state: State, cards: Card[], wires: Wire[]): Placing {
  const { post } = useServer();
  // The state is new with every message, and mostly says the same about this.
  const text = textOf(savedIn(state));
  const theirs = useMemo<Saved>(() => new Map(JSON.parse(text)), [text]);
  /** What is not known to be saved yet. */
  const [mine, setMine] = useState<Saved | null>(null);
  const [trouble, setTrouble] = useState<string | null>(null);
  const saved = mine ?? theirs;
  const flat = useMemo(() => cards.map(folded), [cards]);
  const tidied = useMemo(() => tidy(flat, wires), [flat, wires]);
  const layout = useMemo(() => layoutOf(flat, wires, tidied, saved), [flat, wires, tidied, saved]);
  const places = useMemo(() => roomFor(cards, layout.places), [cards, layout]);
  // It is not saved. A card between the lines says enough.
  const [wantsSnap, setWantsSnap] = useState<boolean | null>(null);
  const isSnapping = wantsSnap ?? isOnGrid(saved);
  /** What was there before tidying. */
  const [before, setBefore] = useState<Saved | null>(null);

  const waiting = useRef(new Map<string, Place | null>());
  const isSending = useRef(false);
  /** The first state that has all of it. */
  const known = useRef(0);
  const [sent, setSent] = useState(0);
  const send = async () => {
    if (isSending.current) return;
    isSending.current = true;
    try {
      while (waiting.current.size > 0) {
        const cards = Object.fromEntries(waiting.current);
        waiting.current = new Map();
        known.current = (await post<{ placed: number }>("/places", { cards })).placed;
      }
      setTrouble(null);
    } catch (error) {
      waiting.current = new Map();
      setMine(null);
      setTrouble(error instanceof Error ? error.message : String(error));
    } finally {
      isSending.current = false;
      setSent((times) => times + 1);
    }
  };
  const change = (changes: Changes) => {
    if (changes.size === 0) return;
    setMine(changed(saved, changes));
    for (const [name, place] of changes) waiting.current.set(name, place);
    void send();
  };

  // An older state can still be on its way. It would make the cards jump back for a moment.
  useEffect(() => {
    if (!isSending.current && state.placed >= known.current) setMine(null);
  }, [state.placed, sent]);

  return {
    places,
    put: (name, at) => {
      setBefore(null);
      change(placing(layout, name, at));
    },
    beside: (from, at, isChart = false) => beside(layout, from, at, isSnapping, isChart ? CHART_POINT : undefined),
    isSnapping,
    snap: (isSnapping) => {
      setWantsSnap(isSnapping);
      if (!isSnapping) return;
      setBefore(null);
      change(snapping(layout));
    },
    isTidied: before !== null,
    tidy: () => {
      setBefore(before === null && saved.size > 0 ? saved : null);
      // Also those with a file that nobody can read.
      const all = cards.map(({ name }): [string, Place | null] => [name, before?.get(name) ?? null]);
      change(new Map(all));
    },
    trouble,
  };
}
