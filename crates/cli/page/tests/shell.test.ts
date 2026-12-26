// What is typed in the terminal reaches the shell whole and in order.

import assert from "node:assert/strict";
import { test } from "node:test";
import { bytesOf, handOf, isAnswer, MOST, Typist } from "../src/terminal/shell.ts";

const never = (error: Error) => {
  throw error;
};

test("while one part is on its way, the rest waits and goes together", async () => {
  const sent: string[] = [];
  const doors: (() => void)[] = [];
  const typist = new Typist(
    (text) => {
      sent.push(text);
      return new Promise<void>((done) => doors.push(done));
    },
    never,
  );
  const all = typist.type("l");
  void typist.type("s");
  void typist.type("\r");
  assert.deepEqual(sent, ["l"]);
  doors[0]!();
  await new Promise((done) => setTimeout(done));
  assert.deepEqual(sent, ["l", "s\r"]);
  doors[1]!();
  await all;
  assert.equal(sent.length, 2);
});

test("a long text goes in parts, and none ends inside of a sign", async () => {
  const sent: string[] = [];
  const typist = new Typist(async (text) => void sent.push(text), never);
  const text = `x${"😀".repeat(MOST)}`;
  await typist.type(text);
  assert(sent.length > 1);
  assert.equal(sent.join(""), text);
  for (const part of sent) {
    assert(part.length <= MOST);
    assert(part.isWellFormed());
  }
});

test("after a mistake, nothing of the rest is sent", async () => {
  const sent: string[] = [];
  const problems: string[] = [];
  let isBroken = true;
  const typist = new Typist(
    async (text) => {
      sent.push(text);
      if (isBroken) throw new Error("no");
    },
    (error) => problems.push(error.message),
  );
  const first = typist.type("rm ");
  void typist.type("-r x");
  await first;
  assert.deepEqual([sent, problems], [["rm "], ["no"]]);
  isBroken = false;
  await typist.type("ls");
  assert.deepEqual(sent, ["rm ", "ls"]);
});

test("each character is one byte", () => {
  assert.equal(new TextDecoder().decode(bytesOf("\u00c3\u00a9")), "é");
});

test("Ctrl-C and Ctrl-V copy and paste, but not on a Mac, and with every keyboard", () => {
  const press = (key: string, code: string, more = {}) =>
    ({ key, code, ctrlKey: true, shiftKey: false, altKey: false, metaKey: false, ...more });
  assert.equal(handOf(press("c", "KeyC"), false), "copy");
  assert.equal(handOf(press("v", "KeyV"), false), "paste");
  assert.equal(handOf(press("c", "KeyC"), true), null);
  assert.equal(handOf(press("v", "KeyV"), true), null);
  // Dvorak has a J on the key of the C, and its C on that of the I.
  assert.equal(handOf(press("j", "KeyC"), false), null);
  assert.equal(handOf(press("c", "KeyI"), false), "copy");
  assert.equal(handOf(press("с", "KeyC"), false), "copy");
  assert.equal(handOf(press("C", "KeyC", { shiftKey: true }), false), null);
  assert.equal(handOf(press("c", "KeyC", { ctrlKey: false }), false), null);
});

test("answers of the terminal are told from keys", () => {
  for (const answer of [
    "\x1b[24;80R", "\x1b[?24;80R", "\x1b[?1;2c", "\x1b[>0;276;0c", "\x1b[0n", "\x1b[?2004;1$y",
    "\x1b]10;rgb:aaaa/bbbb/cccc\x07", "\x1bP1$r0m\x1b\\", "\x1b[?0u",
  ]) assert.equal(isAnswer(answer), true, JSON.stringify(answer));
  for (const keys of [
    "e", "é", "\r", "\x03", "\x1b", "\x1b[A", "\x1bOP", "\x1b[1;5C", "\x1b[3~", "\x1bb",
    "\x1b[200~pasted\x1b[201~", "\x1b[<0;10;5M", "\x1b[I",
  ]) assert.equal(isAnswer(keys), false, JSON.stringify(keys));
});
