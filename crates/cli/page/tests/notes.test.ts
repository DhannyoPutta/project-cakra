// Where the beginnings of the stories stand on the board.

import assert from "node:assert/strict";
import { test } from "node:test";
import { notesOf, sizeOfNote } from "../src/canvas/notes.ts";
import { beginningsOf } from "../src/story/onBoard.ts";
import type { Step } from "../src/state.ts";

const card = (x: number, y: number) => ({ x, y, width: 160, height: 100 });

test("a story stands below its card, or where nothing is over it", () => {
  const { width, height } = sizeOfNote("Short.", { width: 160, height: 100 });
  const place = (cards: [string, ReturnType<typeof card>][], words = ["a"]) =>
    notesOf(new Map(words.map((name) => [name, "Short."])), new Map(cards));
  assert.deepEqual(place([["a", card(0, 0)]]).get("a"), { x: 0, y: 108, width, height });
  assert.deepEqual(place([["a", card(0, 0)], ["b", card(0, 120)]]).get("a"), { x: 0, y: -8 - height, width, height });
  const between: [string, ReturnType<typeof card>][] = [["a", card(0, 0)], ["b", card(0, 120)], ["c", card(0, -120)]];
  assert.deepEqual(place(between).get("a"), { x: 168, y: 0, width, height });
  // With no room anywhere it stands below, and a card without a story has none.
  const all: typeof between = [...between, ["d", card(170, 0)], ["e", card(-170, 0)]];
  assert.deepEqual([...place(all)], [["a", { x: 0, y: 108, width, height }]]);
  // Two of them are not over each other.
  const two = place([["a", card(0, 0)], ["b", card(0, 220)]], ["a", "b"]);
  assert.equal(two.get("a")!.y, 108);
  assert.equal(two.get("b")!.y, 328);
});

test("a longer story gets another line, and a wide card no wider one", () => {
  const [short, long] = ["Short.", "This one needs a second line because it says more."];
  assert(sizeOfNote(short, { width: 160, height: 100 }).height < sizeOfNote(long, { width: 160, height: 100 }).height);
  assert.equal(sizeOfNote(short, { width: 400, height: 100 }).width, 200);
  assert.equal(sizeOfNote(short, { width: 90, height: 100 }).width, 140);
});

test("a story begins with plain words and with the values of now", () => {
  const total = {
    name: "total", kind: "sql", results: [{ name: "output", type: "parquet", shows: "rows" }], rows: 1,
    looks: [{ result: "output", value: "406" }], standing: { is: "up_to_date" },
  } as unknown as Step;
  const none = { ...total, name: "none", looks: [{ result: "output", value: "\u20661" }] } as unknown as Step;
  const odd = { ...total, name: "odd" };
  const stories = {
    total: { text: "# Sum\n\nIt is **{total}** or {other}.\n", version: "1", trouble: null },
    none: { text: "```card\nvalue = \"total\"\n```\n", version: "2", trouble: null },
    odd: { text: "\u202eback {none}", version: "4", trouble: null },
    gone: { text: "Its step is gone.", version: "3", trouble: null },
  };
  // One without words has nothing to say here, and one without a step has no place.
  assert.deepEqual([...beginningsOf(stories, [total, none, odd])], [["total", "Sum. It is 406 or {other}."], ["odd", "back 1"]]);
});
