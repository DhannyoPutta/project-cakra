// Makes one chart of the layers on a card, as the server read each of them.

import type { Axis, Figure, Hue, Mark } from "../parts/chart/figure.ts";
import type { Way } from "./views.ts";

type At = number | string;

/** One layer (`crates/engine/src/duck/draw.rs`). */
export type Drawn = {
  across: "day" | "time" | "number" | "word";
  points: [At, (number | null)[]][];
  all_rows: number;
  is_part: boolean;
};

export type Layered = { way: Way; name: string; colour: Hue; drawn: Drawn };

export function figureOf(layers: Layered[], across: string): Figure {
  const shown = { about: "", left_out: leftOut(layers), now: [] };
  const kinds = new Set(layers.map(({ drawn }) => (drawn.across === "day" ? "time" : drawn.across)));
  if (kinds.size > 1) {
    const why = "These do not fit into one chart, because one has dates or numbers from left to right, and another one has something else.";
    return { ...shown, is: "nothing", why };
  }
  const words = kinds.has("word") ? inOrder(layers.map(({ drawn }) => drawn.points.map(([at]) => at as string))) : [];
  const places = new Map(words.map((word, i) => [word, i]));
  const placeOf = (at: At) => (typeof at === "string" ? places.get(at)! : at);
  return {
    ...shown,
    is: "chart",
    across: { name: across, ...axisOf(kinds, layers, words) },
    up: { name: null, is: "number", from: null, to: null, is_whole: false },
    series: layers.map(({ name, colour }) => ({ name, colour })),
    marks: layers.map(({ way, drawn }, series): Mark => {
      const points = drawn.points.map(([at, [value, upper]]): [number, number | null, number | null] => [placeOf(at), value ?? null, upper ?? null]);
      // Two layers can have the same words in another order.
      if (words.length > 0) points.sort(([one], [other]) => one - other);
      if (way === "band") return { is: "area", series, points };
      const is = ({ line: "line", bars: "bars", points: "dots" } as const)[way];
      return { is, series, points: points.map(([at, value]) => [at, value]) };
    }),
  };
}

function axisOf(kinds: Set<string>, layers: Layered[], words: string[]) {
  type Own<T> = T extends unknown ? Omit<T, "name"> : never;
  const axis: Own<Axis> = kinds.has("word")
    ? { is: "words", words }
    : kinds.has("time")
      ? { is: "time", is_day: layers.every(({ drawn }) => drawn.across === "day") }
      : { is: "number", from: null, to: null, is_whole: false };
  return axis;
}

/** Nobody may take a part for all of it. */
function leftOut(layers: Layered[]): string[] {
  const part = layers.find(({ drawn }) => drawn.is_part)?.drawn;
  if (!part) return [];
  return [`${part.points.length.toLocaleString("en")} of ${part.all_rows.toLocaleString("en")} points shown`];
}

/** All words once, in an order that fits to that of every layer, if there is one. */
function inOrder(layers: string[][]): string[] {
  const all: string[] = [];
  for (const layer of layers) {
    const known = new Set(all);
    let waiting: string[] = [];
    for (const word of new Set(layer)) {
      if (!known.has(word)) waiting.push(word);
      else {
        all.splice(all.indexOf(word), 0, ...waiting);
        waiting = [];
      }
    }
    all.push(...waiting);
  }
  return all;
}
