// All terminals of this window listen through one line, because a browser has only a few lines
// to the server for all windows together. Knows nothing of the page or the server.

import type { Said, Spot } from "./shell.ts";

/** The shell of the project with this tab, and how much of it was heard. */
export type Wanted = { at: number; spot: Spot | null };

/** Opens a line that says what these shells say from there on, until the signal. */
export type Listen = (all: Wanted[], signal: AbortSignal) => Promise<AsyncIterable<{ at: number; said: Said }>>;

type Ear = Wanted & {
  hear: (said: Said) => Promise<void>;
  done: () => void;
  fail: (error: unknown) => void;
};

export class Ears {
  #all: Ear[] = [];
  #line: AbortController | null = null;
  readonly #listen: Listen;

  constructor(listen: Listen) {
    this.#listen = listen;
  }

  /** Until the signal, or until the line ends. The next piece waits until `hear` is done. */
  hear(wanted: Wanted, hear: Ear["hear"], signal: AbortSignal): Promise<void> {
    return new Promise((done, fail) => {
      const ear = { ...wanted, hear, done, fail };
      signal.addEventListener("abort", () => {
        done();
        if (!this.#all.includes(ear)) return;
        this.#all = this.#all.filter((other) => other !== ear);
        void this.#open();
      });
      this.#all.push(ear);
      void this.#open();
    });
  }

  /** A new line for those who listen now. It goes on where the old one was. */
  async #open() {
    const old = this.#line;
    const line = this.#all.length > 0 ? new AbortController() : null;
    this.#line = line;
    if (line === null) return old?.abort();
    try {
      const said = await this.#listen(this.#all.map(({ at, spot }) => ({ at, spot })), line.signal);
      // Only now, because without anybody who listens, no program gets an answer.
      old?.abort();
      for await (const { at, said: one } of said) {
        if (this.#line !== line) return;
        const ear = this.#all.find((ear) => ear.at === at);
        if (!ear) continue;
        ear.spot = { shell: one.shell, from: one.from };
        await ear.hear(one);
      }
      this.#end(line, ({ done }) => done());
    } catch (error) {
      old?.abort();
      this.#end(line, ({ fail }) => fail(error));
    }
  }

  /** Each of them decides whether to try again. */
  #end(line: AbortController, tell: (ear: Ear) => void) {
    if (this.#line !== line) return;
    const all = this.#all;
    this.#all = [];
    this.#line = null;
    all.forEach(tell);
  }
}
