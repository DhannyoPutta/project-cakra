// What the server says about the project (`crates/cli/src/board/state.rs`), and how it
// becomes cards and wires. Knows nothing of the page.

import type { Card, Foot, Look, Shape, Tone, Wire } from "./canvas/cards.ts";

export type Grade = "light" | "medium" | "heavy" | "extreme";

export type Standing = {
  is:
    | "data" | "asks_first" | "unknown" | "inside" | "up_to_date" | "would_run" | "may_run"
    | "waiting" | "running" | "failed" | "stopped" | "skipped" | "not_run" | "cannot_run";
  word: string;
  more: string;
  message?: string;
  ran_at?: number;
  seconds?: number;
};

export type Result = {
  name: string;
  type: string;
  shows: "rows" | "text" | "picture" | "page" | "file" | "nothing";
  is_there: boolean;
};

export type Place = { at: string; code: string };

export type Step = {
  name: string;
  /** `data`, or what it runs in. */
  kind: string;
  file: string | null;
  inputs: { name: string; from: string; result: string; type: string }[];
  results: Result[];
  rows: number | null;
  looks: { result: string; value?: string | null; picture?: string }[];
  weight: {
    words: string;
    grade: Grade;
    bytes: number;
    work: string;
    mostly: string | null;
    by: "plan" | "guess" | "learned";
  } | null;
  growth: string | null;
  unknown: { why: string; place: Place | null } | null;
  slow: { why: string; places: Place[] } | null;
  trouble: string | null;
  standing: Standing;
};

export type Mistake = { file: string; line: number | null; message: string };

export type Overall = {
  words: string;
  grade: Grade | null;
  growth: string | null;
  heaviest: { step: string; work: string; mostly: string | null } | null;
  fastest: { step: string; growth: string | null; more: string | null } | null;
  unknown: string[];
};

export type State = {
  name: string | null;
  folder: string;
  /** With these, there are no steps. */
  mistakes: Mistake[] | null;
  warnings: Mistake[];
  trouble: string | null;
  overall: Overall | null;
  steps: Step[] | null;
  wires:
    | { from: string; result: string | null; to: string; input: string | null; answer: string | null }[]
    | null;
};

export const count = (many: number, what: string) =>
  `${many.toLocaleString("en")} ${what}${many === 1 ? "" : "s"}`;

export const large = (text: string) => text.slice(0, 1).toUpperCase() + text.slice(1);

/** The address of a picture that is a result, once it is there. */
export type Pictures = (step: string, result: string) => string | null;

function shapeOf(steps: ReadonlyMap<string, Step>, from: string, result: string): Shape {
  const found = steps.get(from)?.results.find((one) => one.name === result);
  if (found?.shows === "rows") return "table";
  return found?.type === "value" || found?.type === "choice" ? "value" : "file";
}

export function gradeOf({ kind, weight }: Step): { word: string; tone: Tone } | null {
  if (kind === "data") return null;
  if (weight === null) return { word: "Not known", tone: "note" };
  return { word: large(weight.words), tone: weight.grade };
}

/** The step that is open at first: what failed, or else the heaviest, which the summary names. */
export function firstOf({ steps, overall }: State): string | null {
  const failed = steps?.find(({ standing: { is } }) => is === "failed" || is === "cannot_run");
  return failed?.name ?? overall?.heaviest?.step ?? steps?.[0]?.name ?? null;
}

/** The last line of a card: how it stands, in a few words. */
export function footOf({ standing, rows, results }: Step): Foot {
  const plain = (text: string): Foot => ({ mark: "", tone: null, text });
  switch (standing.is) {
    case "data":
      return plain(rows === null ? "data" : count(rows, "row"));
    case "asks_first":
      return plain("not run yet");
    case "waiting":
      return plain(standing.more ? `needs ${standing.more}` : "next");
    case "up_to_date": {
      const what = results.length === 1 && results[0]!.type;
      const text = rows !== null
        ? count(rows, "row")
        : results.some(({ shows }) => shows === "picture") ? "picture" : what || standing.word;
      return { mark: "✓", tone: "light", text };
    }
    case "failed":
    case "cannot_run":
      // One that failed earlier "would run", and `more` says what happened.
      return {
        mark: "✗", tone: "extreme",
        text: standing.word === "would run" ? standing.more : standing.word,
      };
    case "skipped":
    case "stopped":
    case "not_run":
      // Why is often too long for a card. The panel says it.
      return { mark: "", tone: "note", text: standing.word };
    default:
      return plain(standing.more || standing.word);
  }
}

function lookOf(step: Step, pictures: Pictures): Look | null {
  // The place for it is there before the first run, so that the card does not grow later.
  const picture = step.results.find(({ shows }) => shows === "picture");
  if (picture) return { picture: pictures(step.name, picture.name) };
  // A step with a table and a value shows the rows of the table instead.
  if (step.results.length !== 1) return null;
  const [look] = step.looks;
  if (look?.value !== undefined) return { value: look.value ?? "empty" };
  return step.results[0]!.type === "value" ? { value: "" } : null;
}

export function cardOf(step: Step, steps: ReadonlyMap<string, Step>, pictures: Pictures): Card {
  // An input can have several sources. It is still one connection point.
  const inputs = new Map(
    step.inputs.map(({ name, from, result }) => [name, shapeOf(steps, from, result)]),
  );
  return {
    name: step.name,
    kind: step.kind === "data" ? (step.file ?? "data") : step.kind,
    grade: gradeOf(step),
    growth: step.growth,
    work: step.weight && { text: step.weight.work, isGuess: step.weight.by === "guess" },
    inputs: [...inputs].map(([name, shape]) => ({ name, shape })),
    results: step.results.map(({ name }) => ({ name, shape: shapeOf(steps, step.name, name) })),
    look: lookOf(step, pictures),
    foot: footOf(step),
  };
}

export function wiresOf({ wires }: State): Wire[] {
  return (wires ?? []).map(({ from, result, to, input, answer }) => ({
    from, result, to, input, label: answer,
  }));
}
