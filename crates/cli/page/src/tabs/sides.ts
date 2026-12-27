// The projects that show at the same time: all tabs in one row, or two rows next to each other.
// Only this window of the browser knows it. Knows nothing of the page.

import type { Row } from "./row.ts";

/** Projects in one row of tabs, and which one shows. */
export type Side = { tabs: number[]; on: number };
/** The one or two that are there. `active` is where somebody did something last. */
export type Sides = { all: Side[]; active: number };

export const none: Sides = { all: [], active: 0 };

const opened = ({ tabs }: Row) => tabs.map(({ at }) => at);

/** After projects opened or closed. `before` is what the row was then. */
export function settled(sides: Sides, before: Row | null, now: Row): Sides {
  const { wanted } = now;
  const open = opened(now);
  const isIn = (at: number) => sides.all.some(({ tabs }) => tabs.includes(at));
  const all = sides.all.length > 0 ? sides.all : [{ tabs: [], on: wanted.at }];
  const isNew = before !== null && wanted.times > before.wanted.times;
  const next = all.map((side, i) => {
    const tabs = open.filter((at) => side.tabs.includes(at) || (i === sides.active && !isIn(at)));
    if (isNew && tabs.includes(wanted.at)) return { tabs, on: wanted.at };
    if (tabs.includes(side.on)) return { tabs, on: side.on };
    // It was closed, so the one that is now at its place.
    const place = before === null ? -1 : side.tabs.indexOf(side.on);
    if (place >= 0) return { tabs, on: tabs[Math.min(place, tabs.length - 1)]! };
    return { tabs, on: tabs.includes(wanted.at) ? wanted.at : tabs.at(-1)! };
  });
  const isWanted = isNew ? next.findIndex(({ on }) => on === wanted.at) : -1;
  return withoutEmpty({ all: next, active: isWanted >= 0 ? isWanted : sides.active });
}

function withoutEmpty({ all, active }: Sides): Sides {
  const left = all.filter(({ tabs }) => tabs.length > 0);
  return { all: left, active: Math.max(0, left.indexOf(all[active]!)) };
}

/** Shows a project in its row. */
export const showing = ({ all }: Sides, at: number): Sides => ({
  all: all.map((side) => (side.tabs.includes(at) ? { ...side, on: at } : side)),
  active: Math.max(0, all.findIndex(({ tabs }) => tabs.includes(at))),
});

export type To = "left" | "right";

/** Where else a project can go. With one row, that needs another project that stays there. */
export function waysOf({ all }: Sides, at: number): To[] {
  if (!all.some(({ tabs }) => tabs.includes(at))) return [];
  if (all.length > 1) return all[0]!.tabs.includes(at) ? ["right"] : ["left"];
  return (all[0]?.tabs.length ?? 0) > 1 ? ["left", "right"] : [];
}

/** A project in the row on that side. It can have closed since somebody was asked where. */
export function put(sides: Sides, at: number, to: To, row: Row): Sides {
  if (!waysOf(sides, at).includes(to)) return sides;
  const { all } = sides;
  const alone = { tabs: [at], on: at };
  const rest = all.map(({ tabs, on }) => {
    const left = tabs.filter((other) => other !== at);
    const place = tabs.indexOf(at);
    return { tabs: left, on: on === at ? left[Math.min(place, left.length - 1)]! : on };
  });
  const into = to === "left" ? 0 : 1;
  if (all.length < 2) {
    const next = to === "left" ? [alone, ...rest] : [...rest, alone];
    return withoutEmpty({ all: next, active: into });
  }
  const next = rest.map((side, i) =>
    i === into ? { tabs: opened(row).filter((one) => one === at || side.tabs.includes(one)), on: at } : side,
  );
  return withoutEmpty({ all: next, active: into });
}

/** As it was kept in the window, or nothing. */
export function read(text: string | null): Sides {
  try {
    const { all, active } = JSON.parse(text ?? "");
    const isSide = ({ tabs, on }: Side) => Array.isArray(tabs) && tabs.every(Number.isInteger) && Number.isInteger(on);
    if (Array.isArray(all) && all.length < 3 && all.every(isSide) && active in all) return { all, active };
  } catch {
    // From another version of the board.
  }
  return none;
}
