// What was typed in the code of a step, and how it gets into its file. The file can change
// from outside at any time, so nothing here is ever thrown away without a question.

import type { NewCode, Read, Written } from "../server.ts";

/** What is in the file, as far as this page knows. */
type OnDisk = { text: string; version: string };

export type Standing =
  /** The file has everything that was typed. */
  | { is: "saved" }
  | { is: "saving" }
  /** The file has something else now, and the user decides. `why` is there if that could not
   * be done. */
  | { is: "changed"; theirs: OnDisk; why?: string }
  | { is: "trouble"; why: string };

/** How long nobody has to type before it is saved, in milliseconds. */
export const QUIET = 600;

/** How long to wait before trying again when the board did not answer. */
const AGAIN = 3000;

type Hands = {
  save: (code: NewCode) => Promise<Written>;
  /** Whether this error is an answer. Then another try gives the same one. */
  isAnswer: (error: unknown) => boolean;
};

export class Edit {
  text = "";
  /** How it was when it could last be changed here. */
  last: Read | null = null;
  standing: Standing = { is: "saved" };
  /** What the user just decided, until somebody types again. `other` is the text that went. */
  kept: { which: "mine" | "theirs"; other: string } | null = null;
  /** What the editor wants to have back when it is shown again, such as what Ctrl-Z needs. */
  memory: unknown = null;
  /** What somebody began in a form next to the text, and did not put into it yet. */
  draft: unknown = null;
  #listeners = new Set<() => void>();
  #disk: OnDisk | null = null;
  #hands: Hands;
  #timer: ReturnType<typeof setTimeout> | null = null;
  #saving: Promise<void> | null = null;
  /** A version that the user decided against, and that did not get into the history yet. */
  #owed: string | null = null;
  /** Goes up with each save, before and after it. */
  #saves = 0;

  constructor(hands: Hands) {
    this.#hands = hands;
  }

  /** Tells whenever `standing` changed, or the text from outside. Gives what ends that. */
  listen(hear: () => void): () => void {
    this.#listeners.add(hear);
    return () => void this.#listeners.delete(hear);
  }

  get isUnsaved(): boolean {
    return this.#disk !== null && this.text !== this.#disk.text;
  }

  type(text: string): void {
    this.text = text;
    this.kept = null;
    if (this.standing.is === "changed") return;
    if (!this.isUnsaved && !this.#saving) return this.#stand({ is: "saved" });
    this.#stand({ is: "saving" });
    this.#wait(QUIET);
  }

  /** Before the file is read. Gives what to do with what was in it. */
  reading(): (code: Read) => void {
    const saves = this.#saves;
    return (code) => {
      const { text, version } = code;
      // From before something of ours got into the file, or just then. A newer one follows.
      if (saves !== this.#saves || text === null || version === null) return;
      this.last = code;
      const isNew = this.#disk?.version !== version;
      if (this.standing.is === "changed") {
        if (isNew) this.#meet({ text, version });
      } else if (!this.isUnsaved) {
        this.#disk = { text, version };
        this.text = text;
        if (isNew) {
          this.kept = null;
          this.#stand({ is: "saved" });
        }
      } else if (isNew) {
        this.#meet({ text, version });
      } else if (this.standing.is === "trouble") {
        this.#wait(0);
      }
    };
  }

  /** Saves what is not saved yet. Gives whether the file has everything now. */
  async flush(): Promise<boolean> {
    while (this.isUnsaved || this.#saving) {
      if (this.standing.is === "changed") return false;
      await (this.#saving ?? this.#save());
      if (this.standing.is === "trouble") return false;
    }
    return true;
  }

  /** The answer of the user. The other one goes into the history. */
  async keep(which: "mine" | "theirs"): Promise<void> {
    if (this.standing.is !== "changed" || this.#saving) return;
    const { theirs } = this.standing;
    const [mine, disk] = [this.text, this.#disk];
    this.#disk = theirs;
    if (which === "theirs") this.text = theirs.text;
    const other = which === "mine" ? theirs.text : mine;
    this.kept = { which, other };
    await this.#save(other, (why) => {
      // Then the question is still open, and nothing is lost.
      [this.text, this.#disk] = [mine, disk];
      this.kept = null;
      this.standing = { is: "changed", theirs, why };
    });
  }

  /** The other answer, right after the first one. The text that goes now is kept as well. */
  async takeOther(): Promise<void> {
    const { kept } = this;
    if (!kept || this.isUnsaved || this.standing.is === "changed" || this.#saving) return;
    const { which, other } = kept;
    const now = this.text;
    this.text = other;
    this.kept = { which: which === "mine" ? "theirs" : "mine", other: now };
    await this.#save(now, (why) => {
      this.standing = { is: "trouble", why };
      if (this.text === other) [this.text, this.kept] = [now, kept];
      // Somebody typed in the meantime, so it goes along with that.
      else this.#owed = now;
      if (this.isUnsaved) this.#wait(AGAIN);
    });
  }

  #stand(standing: Standing): void {
    this.standing = standing;
    this.#tell();
  }

  #tell(): void {
    for (const hear of this.#listeners) hear();
  }

  #meet(theirs: OnDisk): void {
    this.#stopWaiting();
    this.kept = null;
    if (theirs.text === this.text) {
      this.#disk = theirs;
      this.#stand({ is: "saved" });
    } else this.#stand({ is: "changed", theirs });
  }

  #wait(time: number): void {
    this.#stopWaiting();
    this.#timer = setTimeout(() => void this.flush(), time);
  }

  #stopWaiting(): void {
    if (this.#timer !== null) clearTimeout(this.#timer);
    this.#timer = null;
  }

  #save(other = this.#owed, undo?: (why: string) => void): Promise<void> {
    this.#stopWaiting();
    const { text } = this;
    this.#saves += 1;
    this.#stand({ is: "saving" });
    const send = async () => {
      try {
        const written = await this.#hands.save({ text, before: this.#disk!.version, other });
        if (written.version !== null) {
          this.#owed = null;
          this.#disk = { text, version: written.version };
          this.standing = this.isUnsaved ? { is: "saving" } : { is: "saved" };
          if (this.isUnsaved) this.#wait(QUIET);
        } else {
          undo?.("");
          this.#meet(written.now);
        }
      } catch (error) {
        const isAnswer = this.#hands.isAnswer(error);
        const why = isAnswer ? (error as Error).message : "`cakrawala board` does not answer.";
        if (undo) return undo(why);
        this.standing = { is: "trouble", why };
        if (!isAnswer) this.#wait(AGAIN);
      }
    };
    this.#saving = send().finally(() => {
      this.#saving = null;
      this.#saves += 1;
      this.#tell();
    });
    return this.#saving;
  }
}

/** More than this is not compared line by line, only from both ends. */
const MOST = 4_000_000;

/** Which lines of each text the other one does not have, counted from 0. */
export function differing(one: string, two: string): [Set<number>, Set<number>] {
  const [a, b] = [one.split("\n"), two.split("\n")];
  let start = 0;
  while (start < a.length && start < b.length && a[start] === b[start]) start += 1;
  let [endA, endB] = [a.length, b.length];
  while (endA > start && endB > start && a[endA - 1] === b[endB - 1]) {
    endA -= 1;
    endB -= 1;
  }
  const [rows, columns] = [endA - start, endB - start];
  const [onlyA, onlyB] = [new Set<number>(), new Set<number>()];
  const canCompare = rows * columns <= MOST;
  // How many lines are the same from here to the end, for each pair of places.
  const same = new Uint32Array(canCompare ? (rows + 1) * (columns + 1) : 0);
  const at = (i: number, j: number) => i * (columns + 1) + j;
  if (canCompare) {
    for (let i = rows - 1; i >= 0; i -= 1) {
      for (let j = columns - 1; j >= 0; j -= 1) {
        same[at(i, j)] = a[start + i] === b[start + j]
          ? same[at(i + 1, j + 1)]! + 1
          : Math.max(same[at(i + 1, j)]!, same[at(i, j + 1)]!);
      }
    }
  }
  let [i, j] = [0, 0];
  while (i < rows || j < columns) {
    if (canCompare && i < rows && j < columns && a[start + i] === b[start + j]) {
      i += 1;
      j += 1;
    } else if (j >= columns || (i < rows && (!canCompare || same[at(i + 1, j)]! >= same[at(i, j + 1)]!))) {
      onlyA.add(start + i);
      i += 1;
    } else {
      onlyB.add(start + j);
      j += 1;
    }
  }
  return [onlyA, onlyB];
}
