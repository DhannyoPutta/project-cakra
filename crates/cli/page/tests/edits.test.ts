import assert from "node:assert/strict";
import { mock, test } from "node:test";
import { differing, Edit, QUIET } from "../src/code/edits.ts";
import type { NewCode, Read, Written } from "../src/server.ts";

const read = (text: string): Read => ({ run: null, file: "a.sql", text, version: `v ${text}`, why: null });

/** A file that other programs change too. */
function file(text: string) {
  const disk = {
    text,
    sent: [] as NewCode[],
    /** Holds back the answer, if it is there. */
    gate: null as Promise<void> | null,
    error: null as Error | null,
  };
  const save = async (code: NewCode): Promise<Written> => {
    disk.sent.push(code);
    await disk.gate;
    if (disk.error) throw disk.error;
    if (code.before !== `v ${disk.text}` && code.text !== disk.text)
      return { version: null, now: { text: disk.text, version: `v ${disk.text}` } };
    disk.text = code.text;
    return { version: `v ${code.text}`, now: null };
  };
  const edit = new Edit({ save, isAnswer: (error) => (error as Error).message !== "gone" });
  edit.reading()(read(text));
  return { disk, edit };
}

test("it is saved once, a moment after the last key", async () => {
  mock.timers.enable({ apis: ["setTimeout"] });
  try {
    const { disk, edit } = file("a");
    edit.type("ab");
    mock.timers.tick(QUIET - 1);
    edit.type("abc");
    mock.timers.tick(QUIET - 1);
    assert.equal(disk.sent.length, 0);
    assert.equal(edit.standing.is, "saving");
    mock.timers.tick(1);
    assert(await edit.flush());
    assert.deepEqual(disk.sent, [{ text: "abc", before: "v a", other: null }]);
    assert.equal(edit.standing.is, "saved");
    // Taken back before it was saved, so there is nothing to save.
    edit.type("abcd");
    edit.type("abc");
    assert.equal(edit.standing.is, "saved");
    mock.timers.tick(QUIET);
    assert.equal(disk.sent.length, 1);
  } finally {
    mock.timers.reset();
  }
});

test("what is typed while it saves is saved after that", async () => {
  const { disk, edit } = file("a");
  let open = () => {};
  disk.gate = new Promise((done) => (open = done));
  edit.type("ab");
  const flushed = edit.flush();
  edit.type("abc");
  open();
  assert(await flushed);
  assert.deepEqual(disk.sent.map(({ text, before }) => [text, before]), [["ab", "v a"], ["abc", "v ab"]]);
  assert.equal(disk.text, "abc");
});

test("an old answer does not take back what was typed", async () => {
  const { disk, edit } = file("a");
  const early = edit.reading();
  edit.type("ab");
  await edit.flush();
  early(read("a"));
  assert.equal(edit.text, "ab");
  // One that began while it was saving is no better.
  let open = () => {};
  disk.gate = new Promise((done) => (open = done));
  edit.type("abc");
  const flushed = edit.flush();
  const during = edit.reading();
  open();
  await flushed;
  during(read("ab"));
  assert.equal(edit.text, "abc");
  assert.equal(edit.standing.is, "saved");
});

test("a change from outside shows if nothing was typed", () => {
  const { edit } = file("a");
  let news = 0;
  edit.listen(() => (news += 1));
  edit.reading()(read("theirs"));
  assert.equal(edit.text, "theirs");
  assert.equal(news, 1);
  edit.reading()(read("theirs"));
  assert.equal(news, 1);
});

for (const which of ["mine", "theirs"] as const) {
  test(`of two changes, ${which} stays and the other one is sent along`, async () => {
    const { disk, edit } = file("a");
    edit.type("mine");
    disk.text = "theirs";
    assert.equal(await edit.flush(), false);
    assert.deepEqual(edit.standing, { is: "changed", theirs: { text: "theirs", version: "v theirs" } });
    assert.equal(disk.text, "theirs");
    // Whatever happens until then, nothing is sent.
    edit.type("mine");
    assert.equal(await edit.flush(), false);
    assert.equal(disk.sent.length, 1);

    // It changes once more, so the user is asked about that.
    disk.text = "newer";
    if (which === "mine") {
      await edit.keep(which);
      assert.deepEqual(edit.standing, { is: "changed", theirs: { text: "newer", version: "v newer" } });
      assert.equal(edit.text, "mine");
    } else edit.reading()(read("newer"));

    await edit.keep(which);
    const [kept, other] = which === "mine" ? ["mine", "newer"] : ["newer", "mine"];
    assert.deepEqual(disk.sent.at(-1), { text: kept, before: "v newer", other });
    assert.equal(disk.text, kept);
    assert.equal(edit.text, kept);
    assert.equal(edit.standing.is, "saved");

    // The user can still decide otherwise, and back, until somebody types.
    for (const [now, before] of [[other, kept], [kept, other]]) {
      assert.equal(edit.kept?.other, now);
      await edit.takeOther();
      assert.deepEqual([disk.text, edit.text, disk.sent.at(-1)!.other], [now, now, before]);
    }
    assert.equal(edit.kept?.which, which);
    edit.type("more");
    assert.equal(edit.kept, null);
  });
}

test("the same change in two places is none", async () => {
  const { disk, edit } = file("a");
  edit.type("both");
  disk.text = "both";
  edit.reading()(read("both"));
  assert.equal(edit.standing.is, "saved");
  assert(await edit.flush());
  assert.equal(disk.sent.length, 0);
});

test("what could not be saved stays, and is tried again", async () => {
  const { disk, edit } = file("a");
  disk.error = new Error("The disk is full");
  edit.type("ab");
  assert.equal(await edit.flush(), false);
  assert.deepEqual(edit.standing, { is: "trouble", why: "The disk is full" });
  assert(edit.isUnsaved);
  disk.error = null;
  assert(await edit.flush());
  assert.equal(disk.text, "ab");

  // The decision too.
  edit.type("mine");
  disk.text = "theirs";
  await edit.flush();
  disk.error = new Error("The disk is full");
  const theirs = { text: "theirs", version: "v theirs" };
  for (const which of ["mine", "theirs"] as const) {
    await edit.keep(which);
    assert.deepEqual(edit.standing, { is: "changed", theirs, why: "The disk is full" });
    assert.equal(edit.text, "mine");
  }
});

test("if the other version cannot be taken now, the one that is there is not lost", async () => {
  const { disk, edit } = file("a");
  edit.type("mine");
  disk.text = "theirs";
  await edit.flush();
  await edit.keep("mine");
  disk.error = new Error("gone");
  await edit.takeOther();
  assert.equal(edit.text, "mine");
  assert.deepEqual(edit.standing, { is: "trouble", why: "`cakrawala board` does not answer." });
  assert.deepEqual(edit.kept, { which: "mine", other: "theirs" });
  disk.error = null;
  await edit.takeOther();
  assert.deepEqual([disk.text, disk.sent.at(-1)!.other, edit.standing.is], ["theirs", "mine", "saved"]);

  // Somebody typed in the meantime. The next save has the version that goes with it.
  await edit.takeOther();
  let open = () => {};
  disk.gate = new Promise((done) => (open = done));
  disk.error = new Error("gone");
  const taking = edit.takeOther();
  edit.type("theirs and more");
  open();
  await taking;
  disk.error = disk.gate = null;
  assert(await edit.flush());
  assert.deepEqual([disk.text, disk.sent.at(-1)!.other], ["theirs and more", "mine"]);
  edit.type("later");
  await edit.flush();
  assert.equal(disk.sent.at(-1)!.other, null);
});

test("lines that only one of two texts has", () => {
  const lines = (one: string, two: string) => differing(one, two).map((lines) => [...lines]);
  assert.deepEqual(lines("a\nb\nc", "a\nb\nc"), [[], []]);
  assert.deepEqual(lines("a\nb\nc", "a\nx\nc"), [[1], [1]]);
  assert.deepEqual(lines("a\nb\nc\nd", "x\na\nb\nd\ny"), [[2], [0, 4]]);
  assert.deepEqual(lines("", "a"), [[0], [0]]);
  const long = Array.from({ length: 3000 }, (_, i) => `one ${i}`).join("\n");
  const other = long.replaceAll("one", "two");
  assert.deepEqual(differing(`same\n${long}`, `same\n${other}`).map(({ size }) => size), [3000, 3000]);
});
