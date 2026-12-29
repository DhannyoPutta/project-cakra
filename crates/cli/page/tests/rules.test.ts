// Rules for the code of the page that no compiler checks.

import assert from "node:assert/strict";
import { readdirSync, readFileSync } from "node:fs";
import { join } from "node:path";
import { test } from "node:test";

const src = join(import.meta.dirname, "../src");
const files = readdirSync(src, { recursive: true })
  .filter((file) => /\.(css|tsx?)$/.test(file))
  .map((file) => ({ file, text: readFileSync(join(src, file), "utf8") }));

/** Everywhere but in this file or folder. */
function find(pattern: RegExp, but: string) {
  return files
    .filter(({ file }) => but === "" || !file.startsWith(but))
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
  /^\s*color-scheme:(?!\s*var)/,
  // The corners of what a chart draws, if it has any.
  /\bblock\(.*, (?!0\))[\d.]+\)/,
  /\sd="[Mm]/,
];

test("colours, fonts, shapes and icons are only in the theme", () => {
  assert(files.length > 5);
  // `theme.ts` and `themes/`.
  for (const pattern of LOOKS) assert.deepEqual(find(pattern, "theme"), []);
});

const isPart = (file: string) => file.startsWith("parts/");

test("buttons, fields and lists are only made in `parts/`", () => {
  const own = files.filter(({ file, text }) => !isPart(file) && /<(button|input|select|textarea)\b/.test(text));
  assert.deepEqual(own.map(({ file }) => file), []);
});

/** What is drawn on the board, such as a card, is measured by the squares of its grid. */
const isWorld = (file: string) => file === "canvas/world.css";

/** In lines of a style: a gap that is not from the theme, or a height of something in a row. What is
 * higher than a row with tabs is an area, and what is lower than a line of text is a drawing. */
const isOwnSize = (line: string) => {
  const said = /^\s*((?:row-|column-)?gap|(?:padding|margin)[\w-]*|(?:min-|max-)?height):(.*)/.exec(line);
  const sizes = [...(said?.[2] ?? "").matchAll(/(?<![\w-])-?([\d.]+)(px|r?em)/g)];
  return sizes.some(([, size, unit]) => !said![1]!.includes("height") || unit !== "px" || (Number(size) >= 20 && Number(size) <= 40));
};

test("a part has names of its own, and no screen changes how it looks", () => {
  const names = (text: string) => [...text.matchAll(/\.([a-z][\w-]*)(?=[^{}]*{)/g)].map(([, name]) => name!);
  for (const { file, text } of files.filter(({ file }) => file.endsWith(".css"))) {
    // `code` and `soft` mean the same on the whole page.
    const wrong = names(text).filter((name) => isPart(file) !== name.startsWith("part-") && !(isPart(file) && ["code", "soft"].includes(name)));
    assert.deepEqual(wrong, [], file);
  }
});

test("gaps and heights come from the theme", () => {
  assert(isOwnSize("  gap: 7px 12px;") && isOwnSize("  min-height: 30px;") && isOwnSize("  margin: 0 -14px;") && !isOwnSize("  margin: 0 auto;"));
  assert(!isOwnSize("  max-height: 420px;") && !isOwnSize("  padding: var(--gaps-s) 0;"));
  const own = files.filter(({ file }) => file.endsWith(".css") && !isPart(file) && !isWorld(file));
  assert.deepEqual(own.flatMap(({ file, text }) => text.split("\n").filter(isOwnSize).map((line) => `${file}: ${line.trim()}`)), []);
});

test("no effect gives back what scrolling returns, because React would call it", () => {
  assert.deepEqual(find(/Effect\(\(\) => [^{]*\.scroll\w*\(/, "react.ts"), []);
});

test("every name from the theme exists", async () => {
  const { theme } = await import("../src/theme.ts");
  const { canvasIn } = await import("../src/wear.ts");
  const groups = { ...theme, canvas: canvasIn("dark", "Charcoal") };
  const used = files.flatMap(({ text }) => [...text.matchAll(/var\(--(colours|canvas|fonts|gaps|heights|shapes)-(\w+)/g)]);
  assert(used.length > 20);
  for (const [all, group, name] of used) {
    const names: object = groups[group as "colours" | "canvas" | "fonts" | "gaps" | "heights" | "shapes"];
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
