// How the cards and the tabs of a step share the room: which tabs stand together, where, and
// how large. Knows nothing of the page.

const OF_STEP = ["Result", "Code", "Setup", "Output", "Why", "Story"] as const;
/** These belong to the project and not to the step. */
export const OF_PROJECT = ["Scratchpad", "Views", "History", "Proposals", "Terminal"] as const;
/** Always in this order, wherever they stand. */
export const TABS = [...OF_STEP, ...OF_PROJECT] as const;
export type Tab = (typeof TABS)[number];
export type OfStep = (typeof OF_STEP)[number];

export type OfProject = (typeof OF_PROJECT)[number];

export const isOfProject = (tab: Tab): tab is OfProject =>
  OF_PROJECT.some((one) => one === tab);

export type Side = "left" | "right" | "top" | "bottom";

type Cards = { is: "cards" };
/** Tabs in one row, of which one is open. */
type Area = { is: "tabs"; tabs: Tab[] };
/** The sizes only say how large the parts are next to each other. */
type Split = { is: "split"; way: "row" | "column"; parts: Part[]; sizes: number[] };
export type Part = Cards | Area | Split;

export type Arrangement = { is_hidden: boolean; areas: Part };

const cards: Cards = { is: "cards" };

/** The cards and what is next to them. */
const SHARES = [3, 2];

/** As it is at first. */
export const usual = (): Part => ({
  is: "split",
  way: "column",
  parts: [cards, { is: "tabs", tabs: [...TABS] }],
  sizes: SHARES,
});

/** All tabs of a part. */
export const tabsOf = (part: Part): Tab[] =>
  part.is === "split" ? part.parts.flatMap(tabsOf) : part.is === "tabs" ? part.tabs : [];

/** Those that stand in one row with it. */
export const tabsWith = (part: Part, tab: Tab): Tab[] =>
  part.is === "split"
    ? part.parts.map((one) => tabsWith(one, tab)).find((tabs) => tabs.length > 0) ?? []
    : tabsOf(part).includes(tab) ? tabsOf(part) : [];

const sorted = (tabs: Tab[]) => TABS.filter((tab) => tabs.includes(tab));
const sum = (numbers: number[]) => numbers.reduce((a, b) => a + b, 0);

/** With each part changed, and without what is empty then. */
function changed(part: Part, how: (leaf: Cards | Area) => Part): Part | null {
  if (part.is !== "split") {
    const now = how(part);
    return now.is === "tabs" && now.tabs.length === 0 ? null : now;
  }
  const { way } = part;
  const [parts, sizes]: [Part[], number[]] = [[], []];
  part.parts.forEach((one, i) => {
    const now = changed(one, how);
    const size = part.sizes[i]!;
    if (now === null) return;
    // Of the same way, so they can stand in one row, and each line between them moves alone.
    if (now.is === "split" && now.way === way) {
      parts.push(...now.parts);
      sizes.push(...now.sizes.map((its) => (its * size) / sum(now.sizes)));
    } else {
      parts.push(now);
      sizes.push(size);
    }
  });
  if (parts.length < 2) return parts[0] ?? null;
  return { is: "split", way, parts, sizes };
}

/** As it was kept, together with what came to the board since then. */
export function whole(part: Part): Part {
  const missing = TABS.filter((tab) => !tabsOf(part).includes(tab));
  if (missing.length === 0) return part;
  const last = tabsOf(part).at(-1);
  if (last === undefined) return usual();
  return changed(part, (leaf) =>
    leaf.is === "tabs" && leaf.tabs.includes(last) ? { ...leaf, tabs: sorted([...leaf.tabs, ...missing]) } : leaf,
  )!;
}

/** Where tabs can go: to the others in a row, or to a new area next to one. An area is named
 * by a tab that stands in it. */
export type Goal = { into: Tab } | { beside: Tab | "cards"; side: Side };

/** The tabs somewhere else. */
export function moved(part: Part, tabs: Tab[], goal: Goal): Part {
  const area: Area = { is: "tabs", tabs: sorted(tabs) };
  return changed(part, (leaf) => {
    const rest: Cards | Area =
      leaf.is === "tabs" ? { ...leaf, tabs: leaf.tabs.filter((tab) => !tabs.includes(tab)) } : leaf;
    const has = (what: Tab | "cards") => (rest.is === "tabs" ? rest.tabs.some((tab) => tab === what) : what === "cards");
    if ("into" in goal) {
      return rest.is === "tabs" && has(goal.into) ? { ...rest, tabs: sorted([...rest.tabs, ...tabs]) } : rest;
    }
    if (!has(goal.beside)) return rest;
    const { side } = goal;
    const isFirst = side === "left" || side === "top";
    return {
      is: "split",
      way: side === "left" || side === "right" ? "row" : "column",
      parts: isFirst ? [area, rest] : [rest, area],
      sizes: rest.is === "tabs" ? [1, 1] : isFirst ? SHARES.toReversed() : SHARES,
    };
  })!;
}

export type Size = { width: number; height: number };
export type Box = Size & { x: number; y: number };

/** Between two parts, with the line in the middle of it. */
export const GAP = 12;
/** The row with the tabs. */
export const ROW = 38;

/** Less would show nothing. */
const LEAST = { cards: { width: 260, height: 172 }, tabs: { width: 220, height: 110 } };

/** What a part needs. */
export function leastOf(part: Part): Size {
  if (part.is !== "split") return LEAST[part.is];
  const each = part.parts.map(leastOf);
  const along = (name: keyof Size) => sum(each.map((size) => size[name])) + GAP * (each.length - 1);
  const across = (name: keyof Size) => Math.max(...each.map((size) => size[name]));
  return part.way === "row"
    ? { width: along("width"), height: across("height") }
    : { width: across("width"), height: along("height") };
}

/** A line that can be moved. `path` says to which split it belongs, and `after` which part
 * comes before it. */
export type Edge = {
  box: Box;
  way: Split["way"];
  path: number[];
  after: number;
  /** The size of what comes before it, and how small and large that can be. */
  size: number;
  least: number;
  most: number;
};
export type Laid = {
  leaves: { box: Box; tabs: Tab[] | null }[];
  edges: Edge[];
};

/** Where everything is, in pixels. Nothing in `tabs` for the cards. */
export function laid(part: Part, box: Box, path: number[] = []): Laid {
  if (part.is !== "split") {
    return { leaves: [{ box, tabs: part.is === "tabs" ? part.tabs : null }], edges: [] };
  }
  const { way, parts } = part;
  const [size, place] = way === "row" ? (["width", "x"] as const) : (["height", "y"] as const);
  const leasts = parts.map((one) => leastOf(one)[size]);
  const sizes = shared(part.sizes, leasts, box[size] - GAP * (parts.length - 1));
  const all: Laid = { leaves: [], edges: [] };
  let at = box[place];
  parts.forEach((one, i) => {
    const mine = sizes[i]!;
    const { leaves, edges } = laid(one, { ...box, [place]: at, [size]: mine }, [...path, i]);
    all.leaves.push(...leaves);
    all.edges.push(...edges);
    at += mine;
    if (i === parts.length - 1) return;
    const both = mine + sizes[i + 1]!;
    all.edges.push({
      box: { ...box, [place]: at, [size]: GAP },
      way,
      path,
      after: i,
      size: mine,
      least: Math.min(mine, leasts[i]!),
      most: Math.max(mine, both - leasts[i + 1]!),
    });
    at += GAP;
  });
  return all;
}

/** Whole pixels for each, with the least first and the rest as wished. */
function shared(wishes: number[], leasts: number[], room: number): number[] {
  // Not even that much: then all of them are too small, and none is gone.
  if (sum(leasts) >= room) return rounded(leasts, room);
  const isAtLeast = new Set<number>();
  for (;;) {
    const free = wishes.map((_, i) => i).filter((i) => !isAtLeast.has(i));
    const left = room - sum([...isAtLeast].map((i) => leasts[i]!));
    const all = sum(free.map((i) => wishes[i]!));
    const sizes = wishes.map((wish, i) => (isAtLeast.has(i) ? leasts[i]! : (left * wish) / all));
    const small = free.filter((i) => sizes[i]! < leasts[i]!);
    if (small.length === 0) return rounded(sizes, room);
    small.forEach((i) => isAtLeast.add(i));
  }
}

/** Together they are exactly the room. */
function rounded(sizes: number[], room: number): number[] {
  const all = sum(sizes);
  let [before, end] = [0, 0];
  return sizes.map((size) => {
    end += (size * Math.max(room, 0)) / all;
    const mine = Math.round(end) - before;
    before += mine;
    return mine;
  });
}

/** With the line somewhere else: `size` is what comes before it then. */
export function resized(part: Part, edge: Edge, size: number, box: Box): Part {
  const { path, after } = edge;
  const mine = Math.round(Math.min(edge.most, Math.max(edge.least, size)));
  return atPath(part, box, path, (split, sizes) => {
    const both = sizes[after]! + sizes[after + 1]!;
    return { ...split, sizes: sizes.map((old, i) => (i === after ? mine : i === after + 1 ? both - mine : old)) };
  });
}

/** With the line where it would be at first. */
export function evened(part: Part, { path, after }: Edge, box: Box): Part {
  const share = (one: Part) => SHARES[one.is === "cards" ? 0 : 1]!;
  return atPath(part, box, path, (split, sizes) => {
    const both = sizes[after]! + sizes[after + 1]!;
    const [first, second] = [share(split.parts[after]!), share(split.parts[after + 1]!)];
    const mine = Math.round((both * first) / (first + second));
    return { ...split, sizes: sizes.map((old, i) => (i === after ? mine : i === after + 1 ? both - mine : old)) };
  });
}

/** Changes one split, and gives it the sizes that it has on the screen now. */
function atPath(part: Part, box: Box, path: number[], how: (split: Split, sizes: number[]) => Part): Part {
  if (part.is !== "split") return part;
  const { way, parts } = part;
  const [size, place] = way === "row" ? (["width", "x"] as const) : (["height", "y"] as const);
  const leasts = parts.map((one) => leastOf(one)[size]);
  const sizes = shared(part.sizes, leasts, box[size] - GAP * (parts.length - 1));
  const [first, ...rest] = path;
  if (first === undefined) return how(part, sizes);
  const at = box[place] + sum(sizes.slice(0, first)) + GAP * first;
  const inner = { ...box, [place]: at, [size]: sizes[first]! };
  return { ...part, parts: parts.map((one, i) => (i === first ? atPath(one, inner, rest, how) : one)) };
}

type Point = { x: number; y: number };

/** So near to an edge of an area, tabs go next to it and not into it. A part of its size. */
const NEAR = 0.28;

/** Where the tabs go if they are let go there, and the box that shows it. */
export function goalAt({ leaves }: Laid, tabs: Tab[], { x, y }: Point): { goal: Goal; box: Box } | null {
  const outside = ({ box }: { box: Box }) =>
    Math.hypot(Math.max(box.x - x, 0, x - box.x - box.width), Math.max(box.y - y, 0, y - box.y - box.height));
  const [leaf] = [...leaves].sort((a, b) => outside(a) - outside(b));
  if (!leaf) return null;
  const { box } = leaf;
  const far: Record<Side, number> = {
    left: (x - box.x) / box.width,
    right: (box.x + box.width - x) / box.width,
    top: (y - box.y) / box.height,
    bottom: (box.y + box.height - y) / box.height,
  };
  const side = (Object.keys(far) as Side[]).sort((a, b) => far[a] - far[b])[0]!;
  if (leaf.tabs === null) return { goal: { beside: "cards", side }, box: cutOf(box, side, SHARES[1]! / sum(SHARES)) };
  // Nothing would stay there.
  const other = leaf.tabs.find((tab) => !tabs.includes(tab));
  if (other === undefined) return null;
  if (y < box.y + ROW || far[side] > NEAR) {
    const isThere = tabs.every((tab) => leaf.tabs!.includes(tab));
    return isThere ? null : { goal: { into: other }, box };
  }
  return { goal: { beside: other, side }, box: cutOf(box, side, 1 / 2) };
}

/** A part of a box, on one side of it. */
function cutOf(box: Box, side: Side, part: number): Box {
  const [width, height] = [box.width * part, box.height * part];
  switch (side) {
    case "left":
      return { ...box, width };
    case "right":
      return { ...box, x: box.x + box.width - width, width };
    case "top":
      return { ...box, height };
    case "bottom":
      return { ...box, y: box.y + box.height - height, height };
  }
}

/** What is open. `picked` is what the user opened since the step is shown, one for each area,
 * and `before` what was open until then. */
export type Seen = { picked: Tab[]; before: Tab[] };

/** With another tab open in the area of `tabs`. */
export const picking = ({ picked, before }: Seen, tab: Tab, tabs: Tab[]): Seen => ({
  picked: [tab, ...picked.filter((other) => other !== tab && !tabs.includes(other))],
  before,
});

/** Another step is there, and `first` is what to open for it. The terminal and the scratchpad
 * are not about the step, so whoever works in one keeps it. */
export const nextStep = (seen: Seen, first: OfStep | null): Seen => ({
  picked: first ? [first] : seen.picked.filter(isOfProject),
  before: orderOf(seen, false),
});

/** The user wants to see a step, also if something of the project stands there now. */
export const onlyOfStep = (seen: Seen): Seen => ({
  ...seen,
  picked: seen.picked.filter((tab) => !isOfProject(tab)),
});

/** What one looks for first. If it failed, that is the reason. */
const bestOf = (isFailed: boolean): Tab[] => (isFailed ? ["Output", "Result"] : ["Result"]);

export const orderOf = ({ picked, before }: Seen, isFailed: boolean): Tab[] => [
  ...new Set([...picked, ...bestOf(isFailed), ...before]),
];

/** The one that is open in an area. Nothing if none of them is there. */
export const openIn = (tabs: Tab[], order: Tab[]): Tab | null =>
  order.find((tab) => tabs.includes(tab)) ?? tabs[0] ?? null;

/** An area that shows `open`. The page keeps what is in it for as long as `id` is the same. */
export type Named = { id: number; tabs: Tab[]; open: Tab };

/** The same areas as before get the same names, wherever they stand now. What shows is what
 * can have something half typed in it, so its name goes with it. */
export function named(before: Named[], now: Omit<Named, "id">[]): Named[] {
  const left = [...before];
  const take = (fits: (old: Named) => boolean) => {
    const place = left.findIndex(fits);
    return place < 0 ? undefined : left.splice(place, 1)[0]!.id;
  };
  const same = now.map(({ open }) => take((old) => old.open === open));
  let newest = Math.max(0, ...before.map(({ id }) => id));
  return now.map(({ tabs, open }, i) => {
    const id = same[i] ?? take((old) => old.tabs.some((tab) => tabs.includes(tab))) ?? (newest += 1);
    return { id, tabs, open };
  });
}
