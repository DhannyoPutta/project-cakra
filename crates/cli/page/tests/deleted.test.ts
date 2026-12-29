import assert from "node:assert/strict";
import { test } from "node:test";
import type { Change } from "../src/change.ts";
import { backOf, goneOf } from "../src/deleted.ts";

const said = (words: ReturnType<typeof goneOf>) => words?.map((word) => (typeof word === "string" ? word : `[${word.name}]`)).join("") ?? null;

test("what was deleted is said with its name", () => {
  assert.equal(said(goneOf({ do: "delete", step: "daily" }, false)), "Deleted the step [daily].");
  assert.equal(said(goneOf({ do: "delete", step: "sales" }, true)), "Deleted the data [sales].");
  const from = { step: "daily", result: null };
  assert.equal(said(goneOf({ do: "disconnect", step: "shopping", input: "daily", from }, false)), "Removed the wire from [daily] to [shopping].");
});

test("what is not a delete has nothing to take back", () => {
  assert.equal(goneOf({ do: "rename", step: "daily", name: "day" }, false), null);
});

test("what came back is said too", () => {
  const change: Change = { do: "disconnect", step: "shopping", input: "daily", from: { step: "daily", result: null } };
  assert.equal(said(backOf(change)), "The wire from [daily] to [shopping] is back.");
  assert.equal(said(backOf({ do: "delete", step: "daily" })), "[daily] is back.");
});
