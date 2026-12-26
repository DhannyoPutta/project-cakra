// What the page and the shell of a project say to each other. Knows nothing of the page.

export type Size = { columns: number; rows: number };

/** How much of a shell was heard: the first `from` bytes of the one with this number. */
export type Spot = { shell: number; from: number };

export type Said = Spot & {
  /** Each byte as one character, because a piece can end inside of a letter. */
  text: string;
  /** Whether what was there before has to go. */
  is_start: boolean;
  /** Whether the shell has ended, and this was the last of it. */
  is_over: boolean;
};

export const bytesOf = (text: string): Uint8Array =>
  Uint8Array.from(text, (one) => one.charCodeAt(0));

/** The server takes no longer questions than 64 kB, and a letter can need 4 bytes. */
export const MOST = 12_000;

/** Sends what is typed in the right order. While one part is on its way, the rest waits. */
export class Typist {
  #waiting = "";
  #isSending = false;
  readonly #send: (text: string) => Promise<unknown>;
  readonly #fail: (error: Error) => void;

  constructor(send: (text: string) => Promise<unknown>, fail: (error: Error) => void) {
    this.#send = send;
    this.#fail = fail;
  }

  async type(text: string): Promise<void> {
    this.#waiting += text;
    if (this.#isSending) return;
    this.#isSending = true;
    try {
      while (this.#waiting !== "") {
        const part = this.#waiting.slice(0, endOf(this.#waiting));
        this.#waiting = this.#waiting.slice(part.length);
        await this.#send(part);
      }
    } catch (error) {
      // What comes after a gap could be another command than the one that was meant.
      this.#waiting = "";
      this.#fail(error as Error);
    } finally {
      this.#isSending = false;
    }
  }
}

/** Not between the two halves of a sign such as 😀. */
function endOf(text: string): number {
  if (text.length <= MOST) return text.length;
  const last = text.charCodeAt(MOST - 1);
  return last >= 0xd800 && last < 0xdc00 ? MOST - 1 : MOST;
}
