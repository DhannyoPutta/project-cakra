// What the Setup tab offers: which results can feed a step, and what a step can give. Knows
// nothing of the page.

import type { From } from "../change.ts";
import { needsOf } from "../canvas/pull.ts";
import type { State, Step } from "../state.ts";

/** A result that can feed a step. Of a choice, the step only runs after this answer. */
export type Source = From & { words: string; isAnswer: boolean };

export const isChoice = ({ results }: Pick<Step, "results">): boolean =>
  results.length === 1 && results[0]!.type === "choice";

/** Everything that can feed this step without leading in a circle. */
export function sourcesOf({ steps, wires }: Pick<State, "steps" | "wires">, name: string): Source[] {
  return (steps ?? []).flatMap((step): Source[] => {
    if (needsOf(wires ?? [], step.name).has(name)) return [];
    if (isChoice(step)) {
      return ["yes", "no"].map((answer) => ({
        step: step.name, result: answer, words: `${step.name}: ${answer}`, isAnswer: true,
      }));
    }
    return step.results.map(({ name: result }) => ({
      step: step.name,
      result,
      words: step.results.length === 1 ? step.name : `${step.name}.${result}`,
      isAnswer: false,
    }));
  });
}

/** What the result of a program can be, in the words of the project file and in those of the page. */
const OF_PROGRAMS: [string, string][] = [
  ["parquet", "table"],
  ["csv", "table (csv)"],
  ["value", "value"],
  ["choice", "yes or no"],
  ["png", "picture (png)"],
  ["svg", "picture (svg)"],
  ["html", "page (html)"],
  ["txt", "text (txt)"],
  ["json", "json"],
  ["folder", "folder"],
];
const OF_SQL: [string, string][] = [["table", "table"], ["choice", "yes or no"]];

/** The types to choose from. Any other file ending that is there now stays. */
export function typesFor(isSql: boolean, now: string | null): [string, string][] {
  const types = isSql ? OF_SQL : OF_PROGRAMS;
  return now === null || types.some(([type]) => type === now) ? types : [...types, [now, now]];
}

const NAME = /[^a-z0-9]+/g;

/** A name for data, from the name of its file. */
export function nameFor(file: string): string {
  const last = file.split(/[/\\]/).at(-1) ?? "";
  const plain = last.replace(/\.[^.]*$/, "").toLowerCase().replace(NAME, "_").replace(/^[_0-9]+|_+$/g, "");
  return plain;
}

/** Where the code of a new step goes. The server is on this computer, so its folder says which
 * system that is. */
export function codeFor(name: string, kind: "sql" | "python" | "program", folder: string): string {
  const isWindows = /^([a-z]:|\\\\)/i.test(folder);
  const ending = { sql: "sql", python: "py", program: isWindows ? "ps1" : "sh" }[kind];
  return `nodes/${name || "NAME"}.${ending}`;
}
