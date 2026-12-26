// What is typed in the terminal reaches the shell whole and in order.

import assert from "node:assert/strict";
import { test } from "node:test";
import { bytesOf, MOST, Typist } from "../src/terminal/shell.ts";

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
