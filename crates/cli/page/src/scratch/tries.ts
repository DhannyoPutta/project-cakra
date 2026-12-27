// The tries of the scratchpad: what is typed in one, until the server has it, and what to say
// about it. Knows nothing of the page.

import type { Tone } from "../canvas/cards.ts";
import { count, large, type Asks, type FirstQuestion, type Step } from "../state.ts";

export type Language = "sql" | "python";

/** A line of what was typed, counted from 1. */
type Wrong = { line: number | null; message: string };

/** What came out of the last run (`crates/cli/src/board/tries.rs`). */
export type Ran = {
  id: number;
  /** Whether a run now would be the same one. */
  is_current: boolean;
  seconds: number;
  has_rows: boolean;
  /** Nothing if there is no table, or if nobody counted. */
  rows: number | null;
  pictures: number;
  text: string | null;
  printed: string;
  mistake: Wrong | null;
};

export type Try = {
  id: number;
  language: Language;
  text: string;
  /** Goes up with each change of the text. */
  edit: number;
  /** Whether what follows is about this text, and not about the one before. */
  is_known: boolean;
  reads: string[];
  weight: Step["weight"];
  unknown: Step["unknown"];
  mistake: Wrong | null;
  /** The step that has to run first. */
  needs: string | null;
  question: FirstQuestion | null;
  asks: Asks | null;
  /** Whether it starts without a click, if light SQL does. */
  is_light: boolean;
  /** Somebody started it. */
  is_running: boolean;
  /** For how long, also if nobody clicked. */
  seconds: number | null;
  ran: Ran | null;
};

export type Text = { language: Language; text: string };

/** So long nobody types before it is sent, in milliseconds. */
const PAUSE = 400;

/** What somebody types in one try. It stays while the panel shows something else. */
export class Typed {
  text: string;
  language: Language;
  /** Brings back the cursor and Ctrl-Z. */
  memory: unknown = null;
  /** Why it is not saved. */
  trouble: string | null = null;
  readonly #save: (text: Text) => Promise<{ edit: number }>;
  /** What the server had last, from here or from another window. */
  #edit: number;
  #isNew = false;
  #sending: Promise<boolean> | null = null;
  #timer: ReturnType<typeof setTimeout> | undefined;
  readonly #ears = new Set<() => void>();

  constructor({ text, language, edit }: Try, save: (text: Text) => Promise<{ edit: number }>) {
    this.text = text;
    this.language = language;
    this.#edit = edit;
    this.#save = save;
  }

  listen(ear: () => void): () => void {
    this.#ears.add(ear);
    return () => void this.#ears.delete(ear);
  }

  #tell(): void {
    for (const ear of this.#ears) ear();
  }

  type(text: string): void {
    if (text === this.text) return;
    this.text = text;
    this.#isNew = true;
    clearTimeout(this.#timer);
    this.#timer = setTimeout(() => void this.flush(), PAUSE);
    this.#tell();
  }

  speak(language: Language): void {
    if (language === this.language) return;
    this.language = language;
    this.#isNew = true;
    void this.flush();
  }

  /** Whether the server does not have it yet. */
  get isUnsaved(): boolean {
    return this.#isNew || this.#sending !== null;
  }

  /** Whether what the server says is about what stands here. */
  isMeant({ edit, is_known }: Try): boolean {
    return !this.isUnsaved && edit >= this.#edit && is_known;
  }

  /** Takes what somebody typed in another window, unless something newer stands here. Says
   * whether it did. */
  meet({ text, language, edit }: Try): boolean {
    if (this.isUnsaved || edit <= this.#edit) return false;
    this.#edit = edit;
    if (text === this.text && language === this.language) return false;
    this.text = text;
    this.language = language;
    return true;
  }

  /** Sends what is new. Says whether the server has all of it. */
  flush(): Promise<boolean> {
    clearTimeout(this.#timer);
    this.#sending ??= this.#send().finally(() => {
      this.#sending = null;
      this.#tell();
    });
    return this.#sending;
  }

  async #send(): Promise<boolean> {
    // More can come while it is on its way.
    while (this.#isNew) {
      this.#isNew = false;
      try {
        const { text, language } = this;
        this.#edit = (await this.#save({ text, language })).edit;
        this.trouble = null;
      } catch (error) {
        this.#isNew = true;
        this.trouble = error instanceof Error ? error.message : String(error);
        return false;
      }
    }
    return true;
  }
}

/** Whether only a click starts it. `isOn` is whether light SQL runs by itself. */
export function needsClick(one: Try, isOn: boolean): boolean {
  if (one.text.trim() === "" || one.needs !== null) return false;
  // It was found without a run, and a run would only say it again.
  if (one.language === "sql" && one.mistake !== null && one.weight === null) return false;
  if (one.language === "python" || !isOn) return true;
  if (!one.is_known) return false;
  // Light SQL that somebody stopped starts again with a click.
  const isDone = one.ran?.is_current || one.mistake !== null;
  return !one.is_light || !(isDone || one.seconds !== null);
}

/** How heavy it is. Nothing as long as nobody knows what is typed. */
export function weightOf({ text, weight, unknown, mistake, needs, is_known, language }: Try): { word: string; tone: Tone; rest: string } | null {
  if (text.trim() === "" || needs !== null) return null;
  if (weight) return { word: large(weight.words), tone: weight.grade, rest: `, ${weight.work} of work` };
  // The mistake says why.
  if (mistake !== null && language === "sql") return null;
  return is_known || unknown ? { word: "weight unknown", tone: "note", rest: "" } : null;
}

const listed = (names: string[]) =>
  names.map((name) => `\`${name}\``).join(", ").replace(/, ([^,]*)$/, " and $1");

export const readsOf = ({ reads }: Pick<Try, "reads">): string => (reads.length > 0 ? `Reads ${listed(reads)}. ` : "");

/** Below it: what it reads and what became of it. `isMeant` is whether that is about what
 * stands there now. */
export function footOf(one: Try, isMeant: boolean): string {
  const { text, language, needs, ran, mistake } = one;
  if (text.trim() === "") {
    return language === "sql" ? "Write SQL, and use any step by its name." : "Write Python. Every result is there under its name.";
  }
  if (needs !== null) return `Run \`${needs}\` first. It has no result yet.`;
  const reads = readsOf(one);
  if (ran === null) return mistake ? reads.trim() : `${reads}Has not run yet.`;
  if (isMeant && !ran.is_current) return `${reads}This result is from before your last change.`;
  if (ran.mistake) return `${reads}It stopped at the mistake.`;
  return `${reads}${ran.rows === null ? "Not saved." : `${count(ran.rows, "row")}, not saved.`}`;
}

/** With its line, if the message does not have that. */
export const wrongOf = ({ line, message }: Wrong): string =>
  line === null || message.startsWith("Line ") ? message : `Line ${line}: ${message}`;
