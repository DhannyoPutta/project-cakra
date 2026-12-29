// Cards and wires that nobody wrote, for trying the canvas. The same number always gives the
// same board. The first ones look like the café example.

import { sizeOf, type Card, type Port, type Tone, type Wire } from "../src/canvas/cards.ts";
import { SQUARE, type Point } from "../src/canvas/grid.ts";
import type { Knob } from "../src/knobs/knobs.ts";
import { chance } from "../tests/chance.ts";

const NAMES = ["orders", "daily", "forecast", "clean", "join_customers", "report", "weekly"];
const GRADES: { word: string; tone: Tone }[] = [
  { word: "Light", tone: "light" },
  { word: "Light", tone: "light" },
  { word: "Medium", tone: "medium" },
  { word: "Heavy", tone: "heavy" },
  { word: "Extreme", tone: "extreme" },
  { word: "Unknown", tone: "note" },
];
const PORTS: Port[] = [
  { name: "output", shape: "table" },
  { name: "busiest", shape: "value" },
  { name: "picture", shape: "file" },
];

const KNOBS: Knob[] = ([
  ["days", "whole", "7"], ["share", "number", "0.25"], ["with_weekends", "switch", "true"],
  ["method", "one_of", "mean"], ["title", "text", "Sales of the week"], ["lowest", "number", "1.5"],
] as const).map(([name, takes, value], i) => ({
  name, takes, value, usual: value, options: takes === "one_of" ? ["mean", "median"] : null,
  is_set: i % 2 === 0, can_go_back: true, is_extra: false,
}));

/** Cards in one column, from top to bottom. */
const PER_COLUMN = 10;
const AIR = 3 * SQUARE;

export function madeUp(count: number, hasKnobs = false, hasCharts = false): {
  cards: Card[];
  wires: Wire[];
  places: Map<string, Point>;
} {
  const random = chance(count);
  const pick = <T>(from: readonly T[]): T => from[random(from.length)]!;
  const cards: Card[] = [];
  const wires: Wire[] = [];
  const places = new Map<string, Point>();
  const perColumn = Math.min(PER_COLUMN, Math.ceil(Math.sqrt(count)));

  let [x, y, widest] = [0, 0, 0];
  let before: Card[] = [];
  let column: Card[] = [];
  for (let i = 0; i < count; i += 1) {
    if (column.length === perColumn) {
      x += widest + 2 * AIR;
      [y, widest, before, column] = [0, 0, column, []];
    }
    const name = `${NAMES[i % NAMES.length]}_${i + 1}`;
    const inputs: Port[] = [];
    // About three wires for two cards.
    for (let n = before.length === 0 ? 0 : 1 + random(3); n > 0; n -= 1) {
      const from = pick(before.filter(({ chart }) => !chart));
      const result = pick(from.results);
      const input = `${result.name}_${n}`;
      inputs.push({ name: input, shape: result.shape });
      wires.push({ from: from.name, result: result.name, to: name, input, label: null });
    }
    const isData = inputs.length === 0;
    const card: Card = {
      name,
      kind: isData ? "data/orders.csv" : pick(["sql", "python"]),
      grade: isData ? null : pick(GRADES),
      growth: isData ? null : pick(["O(n)", "O(n log n)"]),
      work: isData ? null : { text: `${1 + random(900)} MB`, isGuess: random(3) === 0 },
      inputs,
      results: isData ? PORTS.slice(0, 1) : PORTS.slice(0, 1 + random(3)),
      knobs: hasKnobs && !isData ? KNOBS : [],
      look: !isData && random(5) === 0 ? { value: String(random(100)), isOld: false } : null,
      foot: { mark: "✓", tone: "light", text: `${random(9000)} rows` },
      ...(hasCharts && !isData && i % 3 === 2 && { results: [], chart: { width: 300, height: 200 } }),
    };
    const { width, height } = sizeOf(card);
    places.set(name, { x, y });
    cards.push(card);
    column.push(card);
    y += height + AIR;
    widest = Math.max(widest, width);
  }
  return { cards, wires, places };
}
