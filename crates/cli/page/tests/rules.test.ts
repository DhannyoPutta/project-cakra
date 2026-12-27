// Rules for the code of the page that no compiler checks.

import assert from "node:assert/strict";
import { readdirSync, readFileSync } from "node:fs";
import { join } from "node:path";
import { test } from "node:test";

const src = join(import.meta.dirname, "../src");
const files = readdirSync(src, { recursive: true })
  .filter((file) => /\.(css|tsx?)$/.test(file))
  .map((file) => ({ file, text: readFileSync(join(src, file), "utf8") }));

function find(pattern: RegExp, but: string) {
  return files
    .filter(({ file }) => file !== but)
    .flatMap(({ file, text }) =>
      text.split("\n").flatMap((line, i) => (pattern.test(line) ? [`${file}:${i + 1} ${line}`] : [])),
    );
}

/** What a skin has to be able to change. */
const LOOKS = [
  /#[0-9a-f]{3,8}\b(?!\()/i,
  /\b(rgb|hsl|hwb|lab|lch|oklab|oklch|color)a?\(/,
  /^\s*(color|background|background-color|fill|stroke|border-color|outline-color):(?!\s*(var|none|inherit|transparent|currentColor))/,
  /^\s*(font-family|font-size|font-weight|border-radius|stroke-width|stroke-dasharray):(?!\s*(var|inherit))/,
  /^\s*(border|outline)(-\w+)?:\s*[1-9]/,
  /\sd="[Mm]/,
];

test("colours, fonts, shapes and icons are only in the theme", () => {
  assert(files.length > 5);
  for (const pattern of LOOKS) assert.deepEqual(find(pattern, "theme.ts"), []);
});

test("no effect gives back what scrolling returns, because React would call it", () => {
  assert.deepEqual(find(/Effect\(\(\) => [^{]*\.scroll\w*\(/, "react.ts"), []);
});

test("every name from the theme exists", async () => {
  const { theme } = await import("../src/theme.ts");
  const used = files.flatMap(({ text }) => [...text.matchAll(/var\(--(colours|fonts|shapes)-(\w+)/g)]);
  assert(used.length > 20);
  for (const [all, group, name] of used) {
    const names: object = theme[group as "colours" | "fonts" | "shapes"];
    assert(name! in names, `${all}) is not in the theme`);
  }
});

test("each package is used in one place only", () => {
  const found = find(/(from|import) "(?!\.{1,2}\/)/, "react.ts");
  const isAllowed = (line: string) =>
    /^terminal\/xterm\.ts:\d+ .*"@xterm\//.test(line) ||
    /^story\/equations\.ts:\d+ .*"katex/.test(line) ||
    /^code\/codemirror\.ts:\d+ .*"@(codemirror|lezer)\//.test(line);
  assert.deepEqual(found.filter((line) => !isAllowed(line)), []);
});

test("nothing from a project is ever read as HTML", () => {
  assert.deepEqual(find(/dangerouslySetInnerHTML|innerHTML|insertAdjacentHTML|document\.write/, ""), []);
  // A page that is a result is taken apart here, in a document that shows and loads nothing.
  assert.deepEqual(find(/outerHTML|DOMParser/, "clean.ts"), []);
});
