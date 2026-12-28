// How the values of a table are shown.

import assert from "node:assert/strict";
import { test } from "node:test";
import { cellWords } from "../src/panel/kinds.ts";

test("numbers in a table have separators, unless they are names", () => {
  const all: [string, string, string, string][] = [
    ["visitors", "BIGINT", "2172126", "2,172,126"],
    ["revenue", "DECIMAL(9,2)", "-12345.10", "-12,345.10"],
    ["year", "INTEGER", "2026", "2026"],
    ["postcode", "VARCHAR", "10115", "10115"],
    ["id", "BIGINT", "10001", "10001"],
    ["customer_id", "BIGINT", "10001", "10001"],
    ["customerId", "BIGINT", "10001", "10001"],
    ["paid", "BIGINT", "10001", "10,001"],
    ["very small", "DOUBLE", "1e-20", "1e-20"],
  ];
  for (const [name, type, value, words] of all) assert.equal(cellWords(value, { name, type }), words, name);
});
