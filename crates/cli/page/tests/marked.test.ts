import assert from "node:assert/strict";
import { test } from "node:test";
import type { Image, Images, MarkedText } from "../src/parts/chart/figure.ts";
import { styled } from "../src/parts/chart/look.ts";
import { inOrder, keysOfImages, keysOfText, tagOf, tellImages, tellText } from "../src/parts/chart/marked.ts";
import { measuresOf } from "../src/parts/chart/measures.ts";
import { numbersOf } from "../src/parts/saving/numbers.ts";

const more = { about: "", left_out: [], now: [] };
const sure = (percent: number) => [{ name: "sure", value: { percent } }];
const series = [{ name: "Drink", colour: "blue" }, { name: "Place", colour: "orange" }];
const text: MarkedText = {
  series, kind: "kind",
  pieces: [{ text: "A " }, { text: "tea", mark: { series: 0, said: sure(97.5) } }, { text: " at the " }, { text: "h".repeat(80), mark: { series: 1, said: [] } }],
};
const alone: Image = {
  file: "more/a.png", name: "a.png", said: [],
  places: [{ left: 10, top: 10, right: 20, bottom: 15, series: 0, said: sure(90) }, { left: 0, top: 0, right: 100, bottom: 50, series: 1, said: [] }],
};
const images: Images = { series, kind: "label", of: "photos", unit: "pixels", images: [alone] };
const grid: Images = { series: [], kind: "", of: "photos", unit: "pixels", images: [{ file: "more/a.png", name: "cup", said: sure(90), places: [] }] };

test("each marked word says what it is", () => {
  assert.deepEqual(keysOfText(text), ["1", "3"]);
  assert.deepEqual(tellText(text, "1"), { head: "tea", rows: [{ name: "kind", words: "Drink", colour: "var(--colours-seriesBlue)" }, { name: "sure", words: "97.5%" }] });
  assert.equal(tellText(text, "3")!.head, `${"h".repeat(60)}…`);
  assert.equal(tellText(text, "0"), null);
});

test("a place in an image says how large it is, and an image without one what it is", () => {
  assert.deepEqual(keysOfImages(images), ["0-0", "0-1"]);
  assert.deepEqual(tellImages(images, "0-0"), { head: "Drink", rows: [{ name: "sure", words: "90%" }, { name: "Size", words: "10 × 5 pixels" }] });
  const shares: Images = { ...images, unit: "shares", images: [{ ...alone, places: [{ left: 0.25, top: 0, right: 0.5, bottom: 0.1, series: 0, said: [] }] }] };
  assert.deepEqual(tellImages(shares, "0-0")!.rows, [{ name: "Size", words: "25% × 10% of the image" }]);
  assert.deepEqual(keysOfImages(grid), ["0"]);
  assert.deepEqual(tellImages(grid, "0"), { head: "cup", rows: [{ name: "sure", words: "90%" }, { name: "File", words: "more/a.png" }] });
  assert.equal(tellImages(images, "7-0"), null);
  assert.equal(tagOf(alone.places[0]!, series), "Drink 90%");
});

test("a small place is drawn above the large one around it", () => {
  assert.deepEqual(inOrder(alone).map(({ at }) => at), [1, 0]);
});

test("names and colours of the marks can be other ones, and a wrong name is said", () => {
  const got = styled({ is: "text", ...text, ...more }, { names: { Drink: "To drink" }, colours: { Place: "#c58af9", Foood: "blue" }, legend: "none" }, false);
  assert(got.is === "text");
  assert.deepEqual(got.series, [{ name: "To drink", colour: "blue" }, { name: "Place", colour: "#c58af9" }]);
  assert.equal(got.legend, "none");
  assert(got.left_out.join().includes("Foood"), got.left_out.join());
  const named = styled({ is: "images", ...grid, ...more }, { names: { cup: "Cup" } }, false);
  assert(named.is === "images" && named.images[0]!.name === "Cup" && named.left_out.length === 0);
});

test("marks are saved as a table", () => {
  assert.equal(numbersOf({ is: "text", ...text, ...more }), `words,kind,sure\ntea,Drink,97.5\n${"h".repeat(80)},Place,\n`);
  assert.equal(numbersOf({ is: "images", ...images, ...more }),
    "file,name,label,left,top,right,bottom,sure\nmore/a.png,a.png,Drink,10,10,20,15,90\nmore/a.png,a.png,Place,0,0,100,50,\n");
  assert.equal(numbersOf({ is: "images", ...grid, ...more }), "file,name,sure\nmore/a.png,cup,90\n");
});

const lines = [{ x1: 0, y1: 50, x2: 200, y2: 50, value: 310, series: 0, said: [{ name: "Pixels", value: { rows: 200 } }] }, { x1: 140, y1: 40, x2: 140, y2: 70, value: 46.5, series: 1, said: [] }];
const measured: Images = { series: [{ name: "Longest", colour: "orange" }, { name: "Others", colour: "blue" }], kind: "line", of: "photo", unit: "pixels", measure: { each: 1.55, unit: "µm" }, images: [{ ...alone, file: null, places: [], lines }] };

test("lines over an image have their numbers where there is room, and a bar has a round length", () => {
  const { all, bar } = measuresOf(lines, measured.measure, 200, { wide: 400, high: 300 });
  assert.equal(all[0]!.path, "M0,25L100,25M0,19.5L0,30.5M100,19.5L100,30.5");
  assert.equal(all[0]!.tag!.words, "310");
  assert.equal(all[0]!.tag!.box.y, 15);
  // It is short, and the other number is on it, so its own one stands beside it.
  const { tag } = all[1]!;
  assert.equal(tag!.words, "46.5");
  assert(tag!.box.x > 70, String(tag!.box.x));
  assert.equal(bar!.words, "100 µm");
  assert(Math.abs(bar!.to - bar!.from - (100 / 1.55) * 0.5) < 0.01);
  assert(bar!.box.x + bar!.box.wide <= 200 && bar!.box.y + bar!.box.high <= 150);
  assert.equal(measuresOf(lines, { each: 1, unit: "w".repeat(3000) }, 200, { wide: 400, high: 300 }).bar!.words.length < 30, true);
  assert.equal(measuresOf(lines, measured.measure, 40, { wide: 400, high: 300 }).bar, null);
  const crowd = Array.from({ length: 200 }, () => lines[0]!);
  assert.equal(measuresOf(crowd, undefined, 200, { wide: 400, high: 300 }).all.filter(({ tag }) => tag).length, 1);
});

test("a line says how long it is, and is saved with its unit", () => {
  assert.deepEqual(keysOfImages(measured), ["0-0", "0-1"]);
  assert.deepEqual(tellImages(measured, "0-0"), { head: "Longest", rows: [{ name: "Length", words: "310 µm" }, { name: "Pixels", words: "200" }] });
  assert.equal(tellImages(measured, "0-7"), null);
  assert.equal(numbersOf({ is: "images", ...measured, ...more }), "name,line,x1,y1,x2,y2,length,unit,Pixels\na.png,Longest,0,50,200,50,310,µm,200\na.png,Others,140,40,140,70,46.5,µm,\n");
  const other = styled({ is: "images", ...measured, ...more }, { names: { Longest: "Crack" }, colours: { Crack: "teal" } }, false);
  assert(other.is === "images" && other.series[0]!.name === "Crack" && other.left_out.join().includes("Crack"));
});
