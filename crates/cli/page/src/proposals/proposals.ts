// What agents propose, as the server says it (`crates/cli/src/board/proposals.rs`), and what
// stands about it on the page. Knows nothing of the page.

import type { Line, Other } from "../compare/different.ts";
import { whenOf } from "../history/history.ts";
import { coded, listed } from "../names.ts";
import type { FirstQuestion, Grade } from "../state.ts";
import { count, large } from "../state.ts";
import { differing, type View } from "../views/views.ts";

/** One that waits for an answer. */
export type Waiting = {
  name: string;
  /** Another one as soon as the agent proposes something else under this name. */
  id: string;
  at: number | null;
  /** The steps that would change, and then the views and stories, by their files. */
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

/** A step, or a view or a story, which has its file as the name. */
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
  /** Only of a view. */
  view: { before: View | null; now: View } | null;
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
  /** Programs that the user knows, and that would run other code than now. `notice` says what
   * they can do if nothing holds them back. */
  code?: { steps: string[]; notice: string | null } | null;
};

export type Rights = Pick<FirstQuestion, "rows" | "rest">;

/** What taking some steps of a proposal would do. */
export type Shown = Start | About;

export const isWhole = (shown: Shown): shown is About => "steps" in shown;

/** What was changed already when taking a proposal did not get to its end. */
export type Earlier = {
  files: string[];
  /** Those of them that were not there before. */
  new: string[];
  place: string | null;
  /** Nothing if a shell could take it for something else. */
  command: string | null;
};

export type Taken = {
  files: string[];
  new: string[];
  before: { place: string; command: string | null; files: number } | null;
  earlier: Earlier[];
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

type Kind = "step" | "view" | "chart" | "story";

/** What it is, and its name for people. No step has a slash in its name. */
export function kindOf(name: string): { kind: Kind; title: string } {
  const [folder, file] = name.split("/");
  if (file === undefined) return { kind: "step", title: name };
  if (folder === "views") return { kind: "view", title: file.replace(/\.toml$/, "") };
  if (folder === "charts") return { kind: "chart", title: file.replace(/\.toml$/, "") };
  // The dash is there where Windows does not take the name of the step alone.
  return { kind: "story", title: file.replace(/-?\.md$/, "") };
}

/** What views, stories and charts do, or nothing if there are only steps. */
export function quietWords(names: string[]): string | null {
  const kinds = names.map((name) => kindOf(name).kind);
  const said = [
    kinds.some((kind) => kind === "view" || kind === "story") ? "A view and a story run nothing, so they add no weight and no rights." : "",
    // Without it, the step could run inside another one, or in the database.
    kinds.includes("chart") ? "A chart runs nothing by itself, but its step then keeps its result on this computer, also if it comes from a database. The weight above counts that." : "",
  ].filter((one) => one !== "");
  return said.length === 0 ? null : [...said, "Without the tick, they stay as they are."].join(" ");
}

/** Such as `2 steps and 1 view`. */
export function counted(names: string[]): string {
  const many = (kind: Kind) => names.filter((name) => kindOf(name).kind === kind).length;
  const [steps, views, charts, stories] = [many("step"), many("view"), many("chart"), many("story")];
  const all = [
    ...(steps > 0 ? [count(steps, "step")] : []),
    ...(views > 0 ? [count(views, "view")] : []),
    ...(charts > 0 ? [count(charts, "chart")] : []),
    ...(stories > 0 ? [stories === 1 ? "1 story" : `${stories.toLocaleString("en")} stories`] : []),
  ];
  return all.join(", ").replace(/, ([^,]*)$/, " and $1");
}

/** How one names it in a sentence. */
function calledOf(name: string): string {
  const { kind, title } = kindOf(name);
  return kind === "step" ? coded(name) : kind === "view" ? `the view ${coded(title)}` : kind === "chart" ? `the chart ${coded(title)}` : `the story of ${coded(title)}`;
}

function viewWords({ before, now }: { before: View | null; now: View }): string {
  if (before === null) return `a new view with ${count(now.cards.length, "card")}`;
  const pairs = differing(before.cards, now.cards);
  const many = (is: string, what: (pair: (typeof pairs)[number]) => boolean) => {
    const found = pairs.filter(what).length;
    return found === 0 ? [] : [is === "new" ? `${found} new ${found === 1 ? "card" : "cards"}` : `${count(found, "card")} ${is}`];
  };
  const parts = [
    ...many("new", (pair) => pair.before === null),
    ...many("changed", (pair) => pair.before !== null && pair.now !== null),
    ...many("gone", (pair) => pair.now === null),
  ];
  return parts.length === 0 ? "view changed" : `view, ${parts.join(", ")}`;
}

/** What happens to a step, behind its name. */
export function stepWords({ name, is, files, used_by, view }: StepOf): string {
  if (kindOf(name).kind === "chart") return is === "new" ? "a new chart on the canvas" : is === "gone" ? "goes away" : "chart changed";
  if (view) return viewWords(view);
  if (kindOf(name).kind === "story") return is === "new" ? "a new story" : "story changed";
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
  const by = needed_by.map(calledOf).join(", ").replace(/, ([^,]*)$/, " and $1");
  return `It comes along, because ${by} ${needed_by.length === 1 ? "needs" : "need"} it.`;
}

/** The two values, if the result is a single one. A table without a key has the row of then and
 * the row of now below each other. */
function valuesOf({ is, before, now, columns = [], rows = [], all = [0, 0] }: ResultOf): [string, string] | null {
  if (is === "values") return [before!, now!];
  if (is !== "table" || columns.length !== 1 || rows.length !== 2 || all.some((many) => many !== 1)) return null;
  const [then, next] = [rows.find((row) => row.now === null), rows.find((row) => row.before === null)];
  const [one, other] = [then?.before?.[0], next?.now?.[0]];
  const hasKey = rows.some(({ key }) => key !== null && key.length > 0);
  return hasKey || one == null || other == null ? null : [one, other];
}

/** What to say about a result behind its name, in one line. */
export function resultWords(result: ResultOf): string {
  const { is, words } = result;
  const small = `${words.slice(0, 1).toLowerCase()}${words.slice(1)}`;
  const values = valuesOf(result);
  if (values) return values.join(" → ");
  switch (is) {
    case "same":
      return "is the same";
    case "other":
      return `is ${small}`;
    case "not_compared":
      // These go on with the name in front of them.
      return /^(new|gone)\b/.test(words) ? `is ${words}` : words;
    default:
      return `: ${small}`;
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

/** The steps that somebody left out, after a click on one of them. */
export const toggled = (off: string[], name: string): string[] =>
  off.includes(name) ? off.filter((one) => one !== name) : [...off, name];

/** What there is to say about new rights if nobody knows them. */
export function noRightsWords(steps: StepOf[]): string {
  if (steps.some(({ is_picked }) => is_picked)) return "Nobody knows, because these steps do not fit together.";
  return steps.some(({ is_free }) => is_free) ? "Tick a step to see them." : "No step can be taken now.";
}

/** Programs with other code, which nobody is asked about again. */
export const codeWords = (steps: string[]): string =>
  `The code of ${listed(steps)} is different. ${steps.length === 1 ? "It runs" : "They run"} without another question.`;

/** What there is to say after some were taken. */
export function takenWords({ files, new: added, before }: Taken): string[] {
  const are = (many: number) => (many === 1 ? "is" : "are");
  return [
    `${listed(files)} changed.`,
    ...(before ? [`Your ${before.files === 1 ? "version" : "versions"} from before ${are(before.files)} in ${coded(before.place)}.`] : []),
    ...undoWords("To undo this", added, before && before.command, before ? before.files : 0),
  ];
}

/** Ends with a colon if there is a command to show. */
function undoWords(start: string, added: string[], command: string | null, files: number): string[] {
  const end = command === null ? "." : ":";
  if (added.length > 0) return [`${start}, delete ${listed(added)}${files > 0 ? `, and copy the rest back${end}` : "."}`];
  if (files === 0) return [];
  return [`${start}, copy ${files === 1 ? "it" : "them"} back${command === null ? "." : " in a terminal:"}`];
}

export function earlierWords({ files, new: added, place, command }: Earlier, isRefused: boolean): string[] {
  const isOne = files.length === 1;
  const what = isRefused
    ? `${listed(files)} ${isOne ? "is still the one" : "are still those"} of your agent, because taking it did not get to its end.`
    : `${listed(files)} changed already when taking it did not get to its end.`;
  const left = files.length - added.length;
  return [
    what,
    ...(place === null ? [] : [`Your ${left === 1 ? "version" : "versions"} from before that ${left === 1 ? "is" : "are"} in ${coded(place)}.`]),
    ...undoWords("To undo that too".replace(isRefused ? " too" : "", ""), added, command, left),
  ];
}

export function stayWords(stay: string[]): string | null {
  if (stay.length === 0) return null;
  const MOST = 5;
  const more = stay.length > MOST ? ` and ${stay.length - MOST} more` : "";
  const names = more ? stay.slice(0, MOST).map(coded).join(", ") : listed(stay);
  const [are, stays] = stay.length === 1 ? ["is", "stays"] : ["are", "stay"];
  return `${names}${more} ${are} not in the proposal, but ${stays} in your project, so results can be different.`;
}
