// Two terminals that show at once need only one line to the server.

import assert from "node:assert/strict";
import { test } from "node:test";
import { Ears, type Wanted } from "../src/terminal/ears.ts";
import type { Said } from "../src/terminal/shell.ts";

const piece = (from: number, text: string): Said =>
  ({ shell: 1, from, text, is_start: false, is_past: false, is_over: false });
const soon = () => new Promise((done) => setTimeout(done));

/** Lines that say what the test wants. */
function lines() {
  const all: { wanted: Wanted[]; signal: AbortSignal; say: (at: number, said: Said) => void; end: (error?: Error) => void }[] = [];
  const ears = new Ears(async (wanted, signal) => {
    const waiting: (() => { at: number; said: Said })[] = [];
    let wake = () => {};
    let isOver = false;
    const add = (one: () => { at: number; said: Said }) => (waiting.push(one), wake());
    all.push({
      wanted,
      signal,
      say: (at, said) => add(() => ({ at, said })),
      end: (error) => {
        isOver = error === undefined;
        add(() => { throw error; });
      },
    });
    return (async function* () {
      for (;;) {
        while (waiting.length > 0) {
          if (isOver) return;
          yield waiting.shift()!();
        }
        await new Promise<void>((done) => (wake = done));
      }
    })();
  });
  const listen = (at: number) => {
    const stop = new AbortController();
    const heard: string[] = [];
    const over = ears.hear({ at, spot: null }, async ({ text }) => void heard.push(text), stop.signal);
    return { heard, stop, over };
  };
  return { all, listen };
}

test("all terminals of a window share one line, and nothing is lost or comes twice", async () => {
  const { all, listen } = lines();
  const one = listen(1);
  await soon();
  all[0]!.say(1, piece(3, "abc"));
  await soon();
  const two = listen(2);
  await soon();
  assert.equal(all[0]!.signal.aborted, true);
  assert.deepEqual(all[1]!.wanted, [{ at: 1, spot: { shell: 1, from: 3 } }, { at: 2, spot: null }]);
  // The old line still had something, which the new one says too.
  all[0]!.say(1, piece(4, "d"));
  all[1]!.say(1, piece(4, "d"));
  all[1]!.say(2, piece(1, "x"));
  await soon();
  assert.deepEqual([one.heard, two.heard], [["abc", "d"], ["x"]]);

  one.stop.abort();
  await one.over;
  await soon();
  assert.deepEqual(all[2]!.wanted, [{ at: 2, spot: { shell: 1, from: 1 } }]);
  two.stop.abort();
  await two.over;
  assert.deepEqual(all.map(({ signal }) => signal.aborted), [true, true, true]);
  assert.equal(all.length, 3);
});

test("when the line breaks, every terminal hears of it and can come again", async () => {
  const { all, listen } = lines();
  const [one, two] = [listen(1), listen(2)];
  await soon();
  all.at(-1)!.end(new Error("gone"));
  const why = ({ over }: typeof one) => over.then(() => "nothing", ({ message }: Error) => message);
  assert.deepEqual([await why(one), await why(two)], ["gone", "gone"]);
  const again = listen(1);
  await soon();
  all.at(-1)!.end();
  await again.over;
  assert.equal(all.length, 3);
});
