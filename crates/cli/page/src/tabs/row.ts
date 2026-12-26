// The projects that are open, as the server says it (`crates/cli/src/board/tabs.rs`), and
// which of them the page shows. Knows nothing of the page.

import type { Place } from "../panel/dock.ts";
import type { Tone } from "../canvas/cards.ts";

export type Tab = {
  at: number;
  /** Nothing until it could be read. */
  name: string | null;
  folder: string;
  /** What goes on in it, if somebody should know. */
  is: "running" | "asks" | "failed" | "mistakes" | null;
};

export type Row = {
  tabs: Tab[];
  /** The one that somebody opened last, here or in a terminal, and how often that happened. */
  wanted: { at: number; times: number };
  /** Where the user left the panel. */
  panel: Place;
  /** Whether the board was started with terminals. */
  has_terminal: boolean;
};

const has = ({ tabs }: Row, at: number | null) => tabs.some((tab) => tab.at === at);

/** The tab to show now. `at` is the one before, and `before` what the row was then. */
export function tabOf(before: Row | null, now: Row, at: number | null): number | null {
  const { wanted, tabs } = now;
  const isNew = before !== null && wanted.times > before.wanted.times;
  if (isNew && has(now, wanted.at)) return wanted.at;
  if (has(now, at)) return at;
  // It was closed, so the one that is now at its place.
  const place = before?.tabs.findIndex((tab) => tab.at === at) ?? -1;
  if (place >= 0) return tabs[Math.min(place, tabs.length - 1)]?.at ?? null;
  return has(now, wanted.at) ? wanted.at : (tabs.at(-1)?.at ?? null);
}

export function markOf({ is }: Tab): { word: string; tone: Tone } | null {
  switch (is) {
    case "running":
      return { word: "running", tone: "medium" };
    case "asks":
      return { word: "asks you", tone: "note" };
    case "failed":
      return { word: "failed", tone: "extreme" };
    case "mistakes":
      return { word: "has mistakes", tone: "extreme" };
    case null:
      return null;
  }
}
