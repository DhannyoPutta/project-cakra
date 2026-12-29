// Which theme shows and what is behind the cards. Whatever somebody chooses, all can be read.

import assert from "node:assert/strict";
import { test } from "node:test";
import { contrast, read } from "../src/colour.ts";
import { amountOf, inkOn, softOf } from "../src/parts/chart/colours.ts";
import type { Colours } from "../src/theme.ts";
import { canvasIn, canvasOn, readLooks, themes, type Side } from "../src/wear.ts";

const sides = Object.keys(themes) as Side[];
const between = (one: string, other: string) => contrast(read(one.slice(0, 7)), read(other.slice(0, 7)));

test("what is missing or not known is as at first", () => {
  const first = { theme: "dark", canvas: { dark: "Charcoal", light: "Silver" } };
  assert.deepEqual(readLooks({}), first);
  assert.deepEqual(readLooks({ theme: "pink", dark: "Silver", light: "#12" }), first);
  assert.deepEqual(readLooks({ theme: "constructor", dark: "constructor", light: "toString" }), first);
  assert.deepEqual(readLooks({ theme: "computer", dark: "Navy", light: "#A0b1c2" }), { theme: "computer", canvas: { dark: "Navy", light: "#A0b1c2" } });
});

test("words can be read in every theme on all that they stand on", () => {
  const words: (keyof Colours)[] = ["text", "soft", "light", "medium", "heavy", "note", "wrong"];
  const unders: (keyof Colours)[] = ["page", "panel", "card", "well", "tip"];
  const some = [["extreme", "panel"], ["extreme", "card"], ["text", "tabHover"], ["soft", "tabHover"], ["medium", "tabHover"], ["note", "tabHover"], ["wrong", "tabHover"], ["onMain", "main"], ["onOff", "off"], ["codeWord", "panel"], ["codeText", "panel"], ["codeNumber", "panel"], ["hint", "well"], ["lineNumber", "panel"], ["text", "tag"], ["text", "story"], ["soft", "story"]] as const;
  for (const side of sides) {
    const { colours, terminal } = themes[side];
    for (const word of words) {
      for (const under of unders) {
        const is = between(colours[word], colours[under]);
        assert(is >= 4.5, `${side}: ${word} on ${under} has ${is.toFixed(2)}`);
      }
    }
    for (const [word, under] of some) {
      const is = between(colours[word], colours[under]);
      assert(is >= (word === "onOff" ? 3 : 4.5), `${side}: ${word} on ${under} has ${is.toFixed(2)}`);
    }
    assert(between(terminal.foreground, terminal.background) >= 4.5);
  }
});

test("the wires and the words on the canvas can be seen on every colour behind them", () => {
  const steps = [0, 51, 102, 119, 128, 153, 204, 255];
  const own = steps.flatMap((r) => steps.flatMap((g) => steps.map((b) => `#${[r, g, b].map((part) => part.toString(16).padStart(2, "0")).join("")}`)));
  for (const side of sides) {
    for (const name of [...Object.keys(themes[side].canvases), ...own]) {
      const { back, wire, soft, text, main, note, gridFine, gridStrong } = canvasIn(side, name);
      const said = `${side} on ${name}`;
      assert(between(wire, back) >= 2.99, `${said}: wire ${between(wire, back)}`);
      assert(between(main, back) >= 3, `${said}: main`);
      for (const word of [soft, text, note]) assert(between(word, back) >= 4.5, `${said}: ${word}`);
      assert(gridFine !== back && gridStrong !== gridFine, said);
    }
  }
});

test("the lines on an own colour go away from it, to where there is more room", () => {
  const bright = (hex: string) => read(hex).reduce((all, part) => all + part, 0);
  assert(bright(canvasOn("#101820").wire) > bright("#101820"));
  assert(bright(canvasOn("#f0e8d8").wire) < bright("#f0e8d8"));
});

test("words on what a chart draws can be read", () => {
  for (const paint of ["blue", "orange", "teal", "purple", "grey", "#ffff00", "#101010"] as const) {
    assert(between(inkOn(paint), paint.startsWith("#") ? paint : amountOf("main", 0.6, paint).fill) >= 4.5, paint);
    assert(/^#[0-9a-f]{6}$/.test(softOf(paint)));
  }
});
