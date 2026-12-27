// What agents propose, as the server says it (`crates/cli/src/board/proposals.rs`), and what
// stands about it on the page. Knows nothing of the page.

import type { Line, Other } from "../compare/different.ts";
import { listed, whenOf } from "../history/history.ts";
import type { FirstQuestion, Grade } from "../state.ts";
import { count, large } from "../state.ts";

/** One that waits for an answer. */
export type Waiting = {
  name: string;
  /** Another one as soon as the agent proposes something else under this name. */
  id: string;
  at: number | null;
  /** The steps that would change. */
  steps: string[];
  is_damaged: boolean;
};

/** Files that were written only in part, because the computer went off. */
export type Half = {
  name: string;
  /** The number of an earlier run, if that was to come back. */
  run: string | null;
  changed: string[];
  same: string[];
  new: string[];
  before: string;
};

export type Proposals = { all: Waiting[]; halves: Half[]; trouble: string | null };

export type Weight = {
  grade: Grade | null;
  /** How the work grows with the data, such as O(n). */
  growth: string | null;
  at_least: boolean;
  work: string | null;
  mostly: string | null;
};

export type StepOf = {
  name: string;
  is: "changed" | "new" | "gone";
  is_picked: boolean;
  is_free: boolean;
  /** The other steps that it has to come along with. */
  needed_by: string[];
  used_by: string[];
  files: string[];
  work: [before: string | null, now: string | null];
  columns_gone: string[] | null;
  columns_new: string[] | null;
};

export type FileOf = {
  file: string;
  /** The file that says which steps there are. */
  is_project: boolean;
  is_new: boolean;
  lines: Line[] | null;
  notes: string[];
};

export type ResultOf = Other & { tone: "same" | "soft" | "note" };

/** What there is to say about a proposal in any case. */
type Start = {
  name: string;
  proposal: string;
  at: number;
  /** The only words here that are from the agent. */
  why: string;
  /** What exactly is shown. Without it, nothing can be taken. */
  id: string | null;
  trouble: string | null;
};

/** What there is without trouble. */
export type About = Start & {
  mistakes: { step: string; why: string }[];
  is_all: boolean;
  before: Weight;
  now: Weight;
  steps: StepOf[];
  reasons: string[];
  since: { text: string; is_notice: boolean }[];
  results: ResultOf[];
  /** Results that nobody compared, because other steps go on from them. */
  between: string[];
  /** What the project would do newly. This and the rest is not there if no step is picked. */
  rights?: Rights | null;
  files?: FileOf[];
  /** Steps of the user with a file that would change. */
  others?: { step: string; file: string }[];
  stay?: string[];
};

export type Rights = Pick<FirstQuestion, "rows" | "rest">;

/** What taking some steps of a proposal would do. */
export type Shown = Start | About;

export const isWhole = (shown: Shown): shown is About => "steps" in shown;

export type Taken = {
  files: string[];
  new: string[];
  before: { place: string; command: string; files: number } | null;
  /** The agent proposed something else in the meantime. */
  is_other: boolean;
};

/** The line at the top. Nothing if no proposal waits. */
export function topWords(all: Waiting[]): { words: string; button: string } | null {
  const names = all.filter((one) => !one.is_damaged).map(({ name }) => name);
  if (names.length === 0) return null;
  const isOne = names.length === 1;
  const what = isOne ? "a change" : `${names.length} changes`;
  return {
    words: `Your agent proposes ${what}: ${names.join(", ").replace(/, ([^,]*)$/, " and $1")}.`,
    button: `Look at ${isOne ? "it" : "them"}`,
  };
}

/** What stands above the cards that a proposal would change. */
export function marksOf(all: Waiting[]): ReadonlyMap<string, string> {
  const by = new Map<string, string[]>();
  for (const { name, steps } of all) for (const step of steps) by.set(step, [...(by.get(step) ?? []), name]);
  return new Map([...by].map(([step, names]) =>
    [step, `changed by ${names.length === 1 ? names[0] : count(names.length, "proposal")}`]));
}

export function halfWords({ name, run, changed, same, new: added }: Half): string {
  const [what, again] = run === null
    ? [`Taking \`${name}\``, "Take it"]
    : [`Bringing back run ${run}`, "Bring it back"];
  const but = same.length > 0 ? `, but not ${listed(same)}` : "";
  const gone = added.length > 0 ? ` Delete ${listed(added)} then.` : "";
  return `${what} did not get to its end: ${listed(changed)} changed${but}. ${again} again, or copy your versions from before back.${gone} They are here:`;
}

/** Such as `5 minutes ago`. */
export function agoOf(at: number, now = new Date()): string {
  const minutes = Math.floor((now.getTime() / 1000 - at) / 60);
  if (minutes < 1) return "just now";
  if (minutes < 60) return `${count(minutes, "minute")} ago`;
  const { day, whole } = whenOf(at, now);
  return day === "today" ? `${count(Math.floor(minutes / 60), "hour")} ago` : `at ${whole}`;
}

const isSame = (one: Weight, other: Weight) =>
  one.work === other.work && one.at_least === other.at_least;

/** How much there is to go through, before and after. */
export function workWords(before: Weight, now: Weight): string | null {
  const least = (weight: Weight) => (weight.at_least ? `at least ${weight.work}` : weight.work);
  if (before.work === null && now.work === null) return null;
  const words = isSame(before, now)
    ? `${least(now)} of work in both`
    : before.work === null ? `${least(now)} of work after`
    : now.work === null ? `${least(before)} of work before`
    : `${least(before)} of work before, ${least(now)} after`;
  return large(words);
}

/** What happens to a step, behind its name. */
export function stepWords({ is, files, used_by }: StepOf): string {
  const what = is === "new" ? "a new step"
    : is === "gone" ? "goes away"
    : files.length > 0 ? "code changed" : "setup changed";
  if (used_by.length === 0) return what;
  return `${what}. ${listed(used_by)} ${used_by.length === 1 ? "uses" : "use"} it`;
}

/** What is different in the columns and the work of a step. */
export function changesOf({ work: [before, now], columns_gone, columns_new }: StepOf): string[] {
  const gone = columns_gone ?? [];
  const added = columns_new ?? [];
  return [
    ...(before !== null && now !== null && before !== now ? [`${large(before)} of work before, ${now} after.`] : []),
    ...(gone.length > 0 ? [`Without the ${gone.length === 1 ? "column" : "columns"} ${listed(gone)}.`] : []),
    ...(added.length > 0 ? [`With the new ${added.length === 1 ? "column" : "columns"} ${listed(added)}.`] : []),
  ];
}

/** Why a step cannot be left out. Nothing if somebody picked it. */
export function alongWords({ needed_by, is_picked }: StepOf): string | null {
  if (!is_picked || needed_by.length === 0) return null;
  return `It comes along, because ${listed(needed_by)} ${needed_by.length === 1 ? "needs" : "need"} it.`;
}

/** The two values, if the result is a single one. A table without a key has the row of then and
 * the row of now below each other. */
function valuesOf({ is, before, now, columns = [], rows = [], more = 0 }: ResultOf): [string, string] | null {
  if (is === "values") return [before!, now!];
  if (is !== "table" || columns.length !== 1 || rows.length !== 2 || more > 0) return null;
  const [then, next] = [rows.find((row) => row.now === null), rows.find((row) => row.before === null)];
  const [one, other] = [then?.before?.[0], next?.now?.[0]];
  const hasKey = rows.some(({ key }) => key !== null && key.length > 0);
  return hasKey || one == null || other == null ? null : [one, other];
}

/** What to say about a result behind its name, in one line. */
export function resultWords(result: ResultOf): string {
  const { is, words, shows } = result;
  const values = valuesOf(result);
  if (values) return values.join(" → ");
  switch (is) {
    case "same":
      return "is the same";
    case "other":
      return shows === "picture" ? "is a different picture" : "is not the same";
    case "not_compared":
      // These go on with the name in front of them.
      return /^(new|gone)\b/.test(words) ? `is ${words}` : words;
    default:
      return `: ${words.slice(0, 1).toLowerCase()}${words.slice(1)}`;
  }
}

/** Whether there is more to see of a result than its line. */
export const hasMore = (result: ResultOf): boolean =>
  result.notes.length > 0 || (valuesOf(result) === null && (result.is === "table" || result.is === "lines"));

/** The files that stand below their step, and those that stand alone. A file that two steps
 * bring is below the first one. */
export function filesOf(steps: StepOf[], files: FileOf[]): { of: Map<string, FileOf[]>; rest: FileOf[] } {
  const left = new Set(files);
  const of = new Map<string, FileOf[]>();
  for (const { name, is_picked, files: its } of steps) {
    if (!is_picked) continue;
    const mine = [...left].filter(({ file, is_project }) => !is_project && its.includes(file));
    mine.forEach((file) => left.delete(file));
    of.set(name, mine);
  }
  return { of, rest: [...left] };
}

/** The steps that somebody wants after a click on one of them. */
export function toggled(steps: StepOf[], wanted: string[] | null, name: string): string[] {
  const now = wanted ?? steps.filter(({ is_free }) => is_free).map(({ name }) => name);
  return now.includes(name) ? now.filter((one) => one !== name) : [...now, name];
}

/** What there is to say after some were taken. */
export function takenWords({ files, new: added, before }: Taken): string[] {
  const are = (many: number) => (many === 1 ? "is" : "are");
  return [
    `${listed(files)} changed.`,
    ...(before ? [`Your ${before.files === 1 ? "version" : "versions"} from before ${are(before.files)} in \`${before.place}\`.`] : []),
    ...(added.length > 0 ? [`To undo this, delete ${listed(added)}${before ? ", and copy the rest back:" : "."}`]
      : before ? [`To undo this, copy ${before.files === 1 ? "it" : "them"} back in a terminal:`] : []),
  ];
}

export function stayWords(stay: string[]): string | null {
  if (stay.length === 0) return null;
  const MOST = 5;
  const more = stay.length > MOST ? ` and ${stay.length - MOST} more` : "";
  const names = more ? stay.slice(0, MOST).map((name) => `\`${name}\``).join(", ") : listed(stay);
  const [are, stays] = stay.length === 1 ? ["is", "stays"] : ["are", "stay"];
  return `${names}${more} ${are} not in the proposal, but ${stays} in your project, so results can be different.`;
}
