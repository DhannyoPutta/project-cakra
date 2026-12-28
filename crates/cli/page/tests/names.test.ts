import assert from "node:assert/strict";
import { test } from "node:test";
import { onBoard } from "../src/names.ts";

test("a mistake in the project file is told in the words of the board, and names stay", () => {
  assert.equal(
    onBoard("node `forecast` needs `dayly`, but no node has that name"),
    "Step `forecast` needs `dayly`, but no step has that name",
  );
  assert.equal(onBoard("`node` cannot be a node name"), "`node` cannot be a step name");
  assert.equal(onBoard("these nodes wait for each other: a → b"), "These steps wait for each other: a → b");
});
