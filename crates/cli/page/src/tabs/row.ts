// The projects that are open, as the server says it (`crates/cli/src/board/tabs.rs`). Knows
// nothing of the page.

import type { Arrangement } from "../panel/areas.ts";
import type { Tone } from "../canvas/cards.ts";
import { count, titleOf } from "../state.ts";

export type Tab = {
  at: number;
  /** Nothing until it could be read. */
  name: string | null;
  folder: string;
  /** What goes on in it, if somebody should know. */
  is: "running" | "asks" | "failed" | "mistakes" | null;
  /** How many the project has. */
  mistakes: number;
};

export type Row = {
  tabs: Tab[];
  /** The one that somebody opened last, here or in a terminal, and how often that happened. */
  wanted: { at: number; times: number };
  /** How the user left the areas. */
  arrangement: Arrangement;
  /** Whether the board was started with terminals. */
  has_terminal: boolean;
};

export function markOf({ is, mistakes }: Tab): { word: string; tone: Tone } | null {
  switch (is) {
    case "running":
      return { word: "running", tone: "medium" };
    case "asks":
      return { word: "asks you", tone: "note" };
    case "failed":
      return { word: "failed", tone: "extreme" };
    case "mistakes":
      return { word: count(mistakes, "mistake"), tone: "extreme" };
    case null:
      return null;
  }
}

/** What tells the tabs with the same title apart: the end of the folder, as short as it can
 * be. The others need nothing. */
export function endsOf(tabs: Tab[]): Map<number, string> {
  const ends = new Map<number, string>();
  // Titles that only have other spaces look the same.
  const seen = (tab: Tab) => titleOf(tab).trim().replace(/\s+/g, " ");
  for (const tab of tabs) {
    const others = tabs.filter((other) => other !== tab && seen(other) === seen(tab));
    if (others.length === 0) continue;
    const parts = tab.folder.split(/[/\\]/).length;
    let count = 1;
    while (count < parts && others.some((other) => lastOf(other.folder, count) === lastOf(tab.folder, count))) count++;
    ends.set(tab.at, lastOf(tab.folder, count));
  }
  return ends;
}

/** The last parts of a path, as they are written there. */
function lastOf(folder: string, count: number): string {
  const cuts = [...folder.matchAll(/[/\\]/g)].map(({ index }) => index);
  return count > cuts.length ? folder : folder.slice(cuts[cuts.length - count]! + 1);
}
