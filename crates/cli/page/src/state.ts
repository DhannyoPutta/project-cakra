// What the server says about the project (`crates/cli/src/board/state.rs`), and how it
// becomes cards and wires. Knows nothing of the page.

import type { Card, Foot, Look, Shape, Tone, Wire } from "./canvas/cards.ts";
import { coded, listed } from "./names.ts";
import { kindOf } from "./panel/kinds.ts";
import type { Knob } from "./knobs/knobs.ts";
import type { Place as CardPlace } from "./canvas/layout.ts";
import type { Proposals } from "./proposals/proposals.ts";
import type { Try } from "./scratch/tries.ts";
import type { View } from "./views/views.ts";

export type Grade = "light" | "medium" | "heavy" | "extreme";

export type Standing = {
  is:
    | "data" | "asks_first" | "unknown" | "inside" | "up_to_date" | "would_run" | "may_run"
    | "waiting" | "running" | "elsewhere" | "failed" | "stopped" | "skipped" | "not_run" | "cannot_run";
  word: string;
  more: string;
  /** The same in about three words, if it is long. */
  brief?: string | null;
  message?: string;
  ran_at?: number;
  seconds?: number;
  /** How far it is, from 0 to 1. Only while it runs, and only if that can be known. */
  progress?: { part: number; done: string; more: string } | null;
};

export type Result = {
  name: string;
  type: string;
  shows: "rows" | "text" | "picture" | "page" | "file" | "nothing";
  is_there: boolean;
  /** Whether there is only one from an earlier run. */
  is_old: boolean;
};

export type Place = { at: string; code: string };

/** What can be changed about a step. Nothing for what this kind of step does not have. */
export type Setup = {
  /** `value` is as somebody would type it. */
  settings: { name: string; value: string }[] | null;
  /** The last two can only be changed in the project file. */
  may: { network: boolean; gpu: boolean; everything: boolean; paths: string[] } | null;
  /** What its code or its command line says that it takes. */
  knobs: Knob[];
};

export type Step = {
  name: string;
  /** `data`, or what it runs in. */
  kind: string;
  file: string | null;
  inputs: { name: string; from: string; result: string; type: string }[];
  results: Result[];
  setup: Setup;
  /** Why the results are not what it would give now, if they are from an earlier run. */
  old: "changed" | "earlier" | "maybe" | null;
  rows: number | null;
  /** `type` is that of the column, if the value is from a table. */
  looks: { result: string; value?: string | null; type?: string; picture?: string }[];
  weight: {
    words: string;
    grade: Grade;
    bytes: number;
    work: string;
    mostly: string | null;
    by: "plan" | "guess" | "learned";
  } | null;
  growth: string | null;
  /** `until` is what has to run before it is known, if that is all: the step itself, or what it
   * needs. */
  unknown: { why: string; place: Place | null; until?: "run" | "inputs" | null } | null;
  /** What is wrong with its SQL. */
  mistake: { short: string; message: string } | null;
  slow: { why: string; places: Place[] } | null;
  trouble: string | null;
  standing: Standing;
};

/** `trouble` is why nothing of it can be shown. */
export type Beginning = { text: string; version: string; trouble: string | null };

export type Mistake = { file: string; line: number | null; message: string };

export type Overall = {
  words: string;
  grade: Grade | null;
  growth: string | null;
  heaviest: { step: string; work: string; mostly: string | null } | null;
  fastest: { step: string; growth: string | null; more: string | null } | null;
  unknown: string[];
  /** How many steps run when everything runs. */
  would_run: number;
};

export type Run = {
  step: string | null;
  /** It is light SQL that nobody clicked for. It is soon over, and a click does not wait for it. */
  is_light: boolean;
  seconds: number;
  is_stopping: boolean;
  /** Before that, it looks at the data and weighs. */
  has_started: boolean;
};

/** A part of the first question. `is` says which colour it has. */
export type Piece = { text: string; is: "plain" | "command" | "option" | "notice" | "soft" | "name" };

/** What the project asks before its first run (`crates/cli/src/board/question.rs`). */
export type FirstQuestion = {
  id: string;
  name: string;
  folder: string;
  rows: {
    step: string;
    /** Whether the words are those of a command, and not ours. */
    is_command: boolean;
    words: Piece[];
    below: string[];
    notes: Piece[][];
  }[];
  rest: Piece[][];
};

/** The question about heavy steps. */
export type Asks = {
  id: string;
  step: string | null;
  steps: string[];
  text: string;
  /** Whether something is left to run without them. */
  has_rest: boolean;
};

export type RunNow = { run: Run; steps: Record<string, Standing> };

export type State = {
  name: string | null;
  folder: string;
  /** With these, there are no steps. */
  mistakes: Mistake[] | null;
  warnings: Mistake[];
  trouble: string | null;
  overall: Overall | null;
  /** What the project asks before its first run. */
  question: FirstQuestion | null;
  /** Whether light SQL runs by itself, and what is in its way. */
  /** `next` are the steps that start without a click as soon as nothing else runs. */
  light: { is_on: boolean; trouble: string | null; hint: string | null; next: string[] };
  asks: Asks | null;
  run: Run | null;
  /** Whether another program runs steps of the project, such as one in a terminal. */
  is_running_elsewhere: boolean;
  last_run: { words: string; is_good: boolean; was_stopped: boolean; notice: string | null } | null;
  steps: Step[] | null;
  /** What somebody tries in the scratchpad. */
  tries: Try[];
  /** The pages of cards that explain the results. */
  views: View[];
  /** The charts that stand on the canvas. Each has one card. */
  charts: View[];
  /** How the story of each step begins, by its name. */
  stories: { [step: string]: Beginning };
  /** What agents want to change. */
  proposals: Proposals;
  /** The cards that were moved by hand. */
  places: { [card: string]: CardPlace };
  /** How often the page moved cards. */
  placed: number;
  /** The steps whose cards show their settings. */
  open_cards: string[];
  /** How often the project was looked at. What is shown of a step can be different then. */
  looks: number;
  wires:
    | { from: string; result: string | null; to: string; input: string | null; answer: string | null }[]
    | null;
};

/** Light SQL may be there soon by itself, so whoever waits for Python has to know better. */
export function noResultYet({ kind }: Pick<Step, "kind">): string {
  return kind === "python" ? "No result yet. Python steps start only when you click Run." : "No result yet.";
}

/** What to say about a result that is not from the step as it is now. Nothing after a failure,
 * because the words about that say it already. They are not there if a mistake is shown. */
export function ageOf({ old, mistake, standing }: Pick<Step, "old" | "mistake" | "standing">): { word: string; why: string } | null {
  if (!old || (standing.is === "failed" && !mistake)) return null;
  return {
    word: old === "maybe" ? "May be out of date." : "Out of date.",
    why: old === "changed" ? "This result is from before your last change." : "This result is from an earlier run.",
  };
}

/** What to say about a step without a result while something else runs. Nothing if nothing
 * else does. */
export function waitsForRun(state: State, { name, standing }: Step): string | null {
  const { run, light, is_running_elsewhere } = state;
  if (standing.is !== "would_run" && standing.is !== "may_run") return null;
  if (!is_running_elsewhere && (run === null || run.is_light)) return null;
  // It looks at the data first, and only then says which steps are in it.
  if (run && !run.has_started && (run.step === null || needsOf(state, run.step).has(name))) return SOON;
  const startsItself = light.next.includes(name);
  return `Another run is still going. ${startsItself ? "This step starts after it." : "You can run this step after it."}`;
}

export const SOON = "It runs in a moment. The result appears here.";

/** A step and all that it needs. */
function needsOf({ wires }: Pick<State, "wires">, step: string): Set<string> {
  const needs = new Set([step]);
  for (const need of needs) {
    for (const { from, to } of wires ?? []) if (to === need) needs.add(from);
  }
  return needs;
}

/** Where to look for what a warning is about. Not for a wire that nothing reads, because both of
 * its steps are named and it can be changed right on the board. */
export function placeOf({ file, line, message }: Mistake): string | null {
  if (/^warning: `[^`]+` gets `/.test(message)) return null;
  return line === null ? file : `${file}:${line}`;
}

/** The steps that need this one. `isRead` is whether they read a result, and do not only wait. */
export function readersOf({ wires }: Pick<State, "wires">, step: string): { name: string; isRead: boolean }[] {
  const readers = new Map<string, boolean>();
  for (const { from, to, input } of wires ?? []) {
    if (from === step) readers.set(to, (readers.get(to) ?? false) || input !== null);
  }
  return [...readers].map(([name, isRead]) => ({ name, isRead }));
}

/** What has to happen before a step can be deleted that others need. */
export function beforeDeleting(step: string, readers: ReturnType<typeof readersOf>): string {
  const list = (some: { name: string }[]) =>
    some.map(({ name }) => `\`${name}\``).join(", ").replace(/, ([^,]*)$/, " and $1");
  const isMany = readers.length > 1;
  // Something that only waits has nothing in its code.
  const inCode = readers.filter(({ isRead }) => isRead);
  const wires = isMany ? "the wires" : "the wire";
  return [
    `${list(readers)} still ${isMany ? "need" : "needs"} \`${step}\`.`,
    inCode.length > 0 ? `Take it out of the code of ${list(inCode)}, and remove ${wires}.` : `Remove ${wires}.`,
    "Then you can delete it.",
  ].join(" ");
}

/** What still has the old name of a step after it got a new one, or nothing. */
export function leftOf({ wires, steps }: Pick<State, "wires" | "steps">, old: string): string | null {
  const inputs = (wires ?? []).filter(({ from, input }) => from === old && input === old);
  const readers = [...new Set(inputs.map(({ to }) => `\`${to}\``))];
  const file = steps?.find(({ name, kind }) => name === old && kind !== "data")?.file ?? null;
  const isFileOld = file?.split("/").at(-1)?.split(".")[0] === old;
  const parts = [
    readers.length > 0 && `${readers.join(" and ")} still ${readers.length === 1 ? "calls" : "call"} it \`${old}\``,
    isFileOld && `its code is still in \`${file}\``,
  ].filter(Boolean);
  return parts.length === 0 ? null : `Renamed. ${large(parts.join(", and "))}.`;
}

/** The first step that can be heavier than what is known of it, and why. */
export function openOf(steps: Step[]): { name: string; why: string } | null {
  const open = steps.find(({ weight, unknown }) => weight !== null && unknown !== null);
  return open ? { name: open.name, why: open.unknown!.why } : null;
}

/** What the line at the top says after the grade, for `Named`. With `open`, a step can be heavier
 * than what is known of it. */
export type Said = { is: "wrong" | "unknown" | "open" | "aged" | "later"; text: string };

/** Mistakes are red and what nobody can know is yellow. That steps have to run again is
 * neither: whoever changes a setting did nothing wrong. */
export function notesOnTop(state: Pick<State, "steps" | "wires" | "overall">): Said[] {
  const steps = state.steps ?? [];
  const wrong = steps.filter(({ mistake }) => mistake !== null);
  const unknown = steps.filter(({ name, mistake }) => !mistake && state.overall?.unknown.includes(name));
  const later = unknown.filter((step) => step.unknown?.until);
  const never = unknown.filter((step) => !step.unknown?.until);
  const open = never.length === 0 ? openOf(steps) : null;
  const waits = steps.filter(({ standing }) => standing.is === "would_run" || standing.is === "may_run");
  const aged = waits.filter(({ old }) => old !== null);
  const names = (some: Step[]) => listed(some.map(({ name }) => name));
  const said: Said[] = [];
  if (wrong.length === 1) said.push({ is: "wrong", text: `Mistake in ${names(wrong)}: ${wrong[0]!.mistake!.short}.` });
  if (wrong.length > 1) said.push({ is: "wrong", text: `Mistakes in ${names(wrong)}.` });
  if (never.length > 0) {
    const why = never.length === 1 ? ` ${never[0]!.unknown?.why ?? ""}` : "";
    said.push({ is: "unknown", text: `${names(never)}.${why}`.trimEnd() });
  }
  if (open) said.push({ is: "open", text: `${coded(open.name)}: ${open.why}` });
  if (aged.length > 0) {
    const isSure = aged.some(({ old }) => old !== "maybe");
    said.push({ is: "aged", text: `${count(aged.length, "step")} ${isSure ? (aged.length === 1 ? "is" : "are") : "may be"} out of date.` });
  }
  if (later.length === 1) said.push({ is: "later", text: `The weight of ${names(later)} is known once ${whatFirst(state, later[0]!)} has run.` });
  if (later.length > 1) said.push({ is: "later", text: `The weights of ${names(later)} are known after the next run.` });
  return said;
}

/** What has to run before the weight of a step is known. */
function whatFirst({ steps, wires }: Pick<State, "steps" | "wires">, step: Step): string {
  if (step.unknown!.until === "run") return "it";
  const byName = new Map(steps!.map((step) => [step.name, step]));
  const missing = new Set<string>();
  const ways = new Set([step.name]);
  for (const way of ways) {
    for (const { from, to } of wires ?? []) {
      if (to !== way) continue;
      const before = byName.get(from)!;
      // One that is inside another never has a result, so what it needs counts.
      if (before.standing.is === "inside") ways.add(from);
      else if (before.kind !== "data" && before.results.some(({ is_there }) => !is_there)) missing.add(from);
    }
  }
  return missing.size === 1 ? coded([...missing][0]!) : "what it needs";
}

/** Another program does not tell what it runs. It can be only what is out of date and has all
 * that it needs. */
export function withElsewhere(state: State): State {
  if (!state.is_running_elsewhere || !state.steps) return state;
  const is = new Map(state.steps.map(({ name, standing }) => [name, standing.is]));
  const isMissing = (name: string): boolean => {
    // SQL that runs inside another step has no result of its own.
    const inner = is.get(name) === "inside" ? sourcesOf(state, name) : [];
    return inner.some(isMissing) || !DONE.has(is.get(name)!);
  };
  // Of several that can give the same input, those that were left out give nothing.
  const lacksOne = (name: string): boolean => {
    const wires = (state.wires ?? []).filter(({ to }) => to === name);
    const isGiven = (input: string) => {
      const from = wires.filter((wire) => wire.input === input).map(({ from }) => from);
      const left = from.filter((source) => is.get(source) !== "skipped");
      return left.length > 0 && !left.some(isMissing);
    };
    return wires.some(({ from, input }) => (input === null ? isMissing(from) : !isGiven(input)));
  };
  // What failed is tried again.
  const canRun = (step: Step) => step.standing.is === "would_run" || step.standing.is === "failed";
  return {
    ...state,
    steps: state.steps.map((step) =>
      canRun(step) && !lacksOne(step.name)
        ? { ...step, standing: { is: "elsewhere", word: "may be running", more: "" } }
        : step,
    ),
  };
}

const DONE: ReadonlySet<Standing["is"]> = new Set(["data", "inside", "up_to_date"]);

const sourcesOf = ({ wires }: State, name: string): string[] =>
  (wires ?? []).filter(({ to }) => to === name).map(({ from }) => from);

/** Whether light SQL waits for the yes of the user, which nobody would guess. */
export const needsYes = ({ question, light, steps }: State): boolean =>
  question !== null && light.is_on && (steps ?? []).some(({ kind }) => kind === "sql");

/** What stands on top. A project with mistakes may have no name to read. */
export function titleOf({ name, folder }: Pick<State, "name" | "folder">): string {
  return name ?? folder.split(/[/\\]/).filter(Boolean).at(-1) ?? folder;
}

/** The state with what is new about its run. */
export function withRun(state: State, { run, steps }: RunNow): State {
  return {
    ...state,
    run,
    steps: state.steps && state.steps.map((step) => {
      const standing = steps[step.name];
      return standing ? { ...step, standing } : step;
    }),
  };
}

const OPEN: ReadonlySet<Standing["is"]> = new Set([
  "asks_first", "would_run", "may_run", "failed", "stopped", "skipped", "not_run", "unknown",
  "waiting",
]);

/** What the button at the top says, and whether it can be used. */
export function runAllWords(state: State): { words: string; isOff: boolean } {
  const { overall, run, steps, is_running_elsewhere } = state;
  if (is_running_elsewhere || (run && !run.is_light)) return { words: "Running", isOff: true };
  const many = overall?.would_run ?? 0;
  if (many > 0) return { words: `Run ${count(many, "step")}`, isOff: false };
  const cannot = steps?.some(({ standing }) => standing.is === "cannot_run");
  return { words: cannot ? "Cannot run" : "Up to date", isOff: true };
}

/** What the button of a step says. Nothing if there is nothing to run. */
export function runWords({ steps, wires }: State, name: string): string | null {
  const isOpen = new Set(
    steps?.filter(({ standing }) => OPEN.has(standing.is)).map((step) => step.name),
  );
  if (!isOpen.has(name)) return null;
  const needs = new Set([name]);
  // A set also goes through what is added on the way.
  for (const step of needs) {
    for (const { from, to } of wires ?? []) if (to === step) needs.add(from);
  }
  needs.delete(name);
  return `Run ${name}${[...needs].some((step) => isOpen.has(step)) ? " and what it needs" : ""}`;
}

/** Such as 1,284,003. Shorter ones stay as they are, because they can be a year. */
export const separated = (number: string): string =>
  /^-?[1-9]\d{4,}(\.\d+)?$/.test(number)
    ? number.replace(/^-?\d+/, (whole) => whole.replace(/\B(?=(\d{3})+$)/g, ","))
    : number;

/** A single value as somebody reads it. A text can look like a number, such as a postcode, and
 * what a program gives is always one. So only a value from a table has separators. */
export const valueWords = ({ value, type }: Step["looks"][number]): string | null =>
  value == null ? null : type !== undefined && kindOf(type).isNumber ? separated(value) : value;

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

/** Stands before the heaviest step, as in the terminal. */
export const HEAVIEST = "▲";

export function gradeOf(
  { name, kind, weight, mistake }: Step,
  heaviest: string | null = null,
): { word: string; tone: Tone } | null {
  if (kind === "data") return null;
  if (mistake) return { word: "Mistake", tone: "extreme" };
  if (weight === null) return { word: "Unknown", tone: "note" };
  const word = large(weight.words);
  return { word: name === heaviest ? `${HEAVIEST} ${word}` : word, tone: weight.grade };
}

/** The step that is open at first: what failed, or else the heaviest, which the summary names. */
export function firstOf({ steps, overall }: State): string | null {
  const failed = steps?.find(
    ({ mistake, standing: { is } }) => mistake || is === "failed" || is === "cannot_run",
  );
  return failed?.name ?? overall?.heaviest?.step ?? steps?.[0]?.name ?? null;
}

const NEW = "not run yet";

/** The last line of a card: how it stands, in a few words. */
export function footOf({ standing, rows, results, mistake, old }: Step): Foot {
  const plain = (text: string): Foot => ({ mark: "", tone: null, text });
  if (mistake) return { mark: "", tone: "extreme", text: mistake.short };
  // Its result is there, and is not what it would give now.
  const isOld = old === "changed" && standing.is === "would_run";
  if (standing.brief) return isOld ? { mark: "", tone: "note", text: standing.brief } : plain(standing.brief);
  switch (standing.is) {
    case "data":
      return plain(rows === null ? "data" : count(rows, "row"));
    case "asks_first":
      return plain(NEW);
    case "would_run":
      return plain(standing.more === "has not run yet" ? NEW : standing.more || standing.word);
    case "waiting":
      return plain(standing.more ? `needs ${standing.more}` : "next");
    case "up_to_date": {
      const what = results.length === 1 && results[0]!.type;
      const text = rows !== null
        ? count(rows, "row")
        : results.some(({ shows }) => shows === "picture") ? "picture" : what || standing.word;
      return { mark: "✓", tone: "light", text };
    }
    case "running": {
      const { progress, seconds, word } = standing;
      // The panel has room for all of it.
      const short = word === "getting Python packages" ? "packages" : word;
      const text = progress ? `${Math.floor(100 * progress.part)}%` : short;
      return { mark: "", tone: "medium", text, seconds: seconds ?? 0 };
    }
    case "elsewhere":
      return { mark: "", tone: "medium", text: standing.word };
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
  const isOld = step.old !== null;
  if (picture) return { picture: pictures(step.name, picture.name), isOld };
  // A step with a table and a value shows the rows of the table instead.
  if (step.results.length !== 1) return null;
  const [look] = step.looks;
  if (look?.value !== undefined) return { value: valueWords(look) ?? "empty", isOld };
  return step.results[0]!.type === "value" ? { value: "", isOld } : null;
}

export function cardOf(
  step: Step,
  steps: ReadonlyMap<string, Step>,
  heaviest: string | null,
  pictures: Pictures,
): Card {
  // An input can have several sources. It is still one connection point.
  const inputs = new Map(
    step.inputs.map(({ name, from, result }) => [name, shapeOf(steps, from, result)]),
  );
  return {
    name: step.name,
    kind: step.kind === "data" ? (step.file ?? "data") : step.kind,
    grade: gradeOf(step, heaviest),
    growth: step.growth,
    work: step.weight && { text: step.weight.work, isGuess: step.weight.by === "guess" },
    inputs: [...inputs].map(([name, shape]) => ({ name, shape })),
    results: step.results.map(({ name }) => ({ name, shape: shapeOf(steps, step.name, name) })),
    knobs: step.setup.knobs,
    look: lookOf(step, pictures),
    foot: footOf(step),
    ...(step.kind === "data" && { isData: true }),
    ...(step.mistake && { isWrong: true }),
  };
}

export function wiresOf({ wires }: State): Wire[] {
  return (wires ?? []).map(({ from, result, to, input, answer }) => ({
    from, result, to, input, label: answer,
  }));
}
