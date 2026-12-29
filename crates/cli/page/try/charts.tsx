// Twenty charts on one page, and the first one has as many points as a card ever gets. It is for
// measuring how fast they answer the pointer. It is not part of Cakrawala.

import "../src/page.css";
import "./charts.css";
import type { Chart, Figure as Shown, Hue, Mark, Point } from "../src/parts/chart/figure.ts";
import { HUES } from "../src/parts/chart/figure.ts";
import { Figure } from "../src/parts/chart/Figure.tsx";
import { show } from "../src/react.ts";
import { begin, readLooks } from "../src/wear.ts";

/** The same numbers each time, between 0 and 1. */
let last = 7;
const chance = () => (last = (last * 48271) % 2147483647) / 2147483647;
const many = <T,>(count: number, one: (i: number) => T) => Array.from({ length: count }, (_, i) => one(i));

const number = (name: string | null) => ({ is: "number", name, from: null, to: null, is_whole: false }) as const;
const words = (names: string[]) => ({ is: "words", name: null, words: names }) as const;
const figure = (about: string, chart: Chart): Shown => ({ is: "chart", about, left_out: [], now: [], ...chart });
const series = (count: number) => many(count, (i) => ({ name: `Group ${i + 1}`, colour: HUES[i] as Hue }));
const near = (at: number) => at + (chance() + chance() + chance() - 1.5) * 30;

const points = (count: number) => figure(`${count} points`, {
  across: number("minutes"), up: number(null), answers: "nearest", series: series(2),
  marks: many(2, (group): Mark => ({
    is: "dots", series: group,
    // The engine sends them from left to right.
    points: many(count / 2, () => chance() * 100).sort((a, b) => a - b).map((at): Point => [at, near(at + group * 20)]),
  })),
});
const lines = () => figure("Five lines", {
  across: number("day"), up: number(null), series: series(5),
  marks: many(5, (group): Mark => ({ is: "line", series: group, points: many(1000, (i) => [i, near(group * 40)]) })),
});
const bars = () => figure("Bars", {
  across: words(many(12, (i) => `Month ${i + 1}`)), up: number(null), bars: "beside", series: series(3),
  marks: many(3, (group): Mark => ({ is: "bars", series: group, points: many(12, (i) => [i, 50 + chance() * 50]) })),
});
const cells = () => figure("Cells", {
  across: words(many(24, String)), up: words(many(7, (i) => `Day ${i + 1}`)), series: [],
  marks: [{ is: "cells", cells: many(168, (i) => ({
    across: i % 24, up: Math.floor(i / 24), tone: "main", strength: chance(), words: [], name: `Hour ${i % 24}`, said: [],
  })) }],
});

const OTHERS = [lines, bars, cells];
const all = [points(20_000), ...many(19, (i) => OTHERS[i % OTHERS.length]!())];

begin(readLooks(Object.fromEntries(new URLSearchParams(location.search))));
show(
  <main>{all.map((one, i) => <section key={i}><Figure figure={one} title={`Chart ${i + 1}`} hasNote={false} /></section>)}</main>,
  document.getElementById("charts")!,
);
